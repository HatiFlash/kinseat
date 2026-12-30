use crate::{discovery::Place, settings::Settings};
use std::{
    fs::{self, OpenOptions},
    io::{self, BufRead, BufReader, Write},
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
        Arc, Mutex,
    },
    thread,
    time::Duration,
};

#[derive(Clone, Debug)]
pub struct Engine {
    pub program: PathBuf,
    pub prefix: Vec<String>,
}

fn on_path(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|p| p.join(name))
        .find(|p| p.is_file())
}

#[cfg(not(windows))]
fn is_appimage_file(p: &std::path::Path) -> bool {
    p.is_file()
        && p.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("appimage"))
}

/// Extracts a Moonlight `.AppImage` file once into `base` (one directory per name+size+mtime,
/// older extractions removed) and returns the extracted `AppRun`. Extraction happens in a
/// temporary directory renamed afterwards, so an interrupted run never leaves a half tree.
#[cfg(not(windows))]
fn extract_appimage(file: &std::path::Path, base: &std::path::Path) -> io::Result<PathBuf> {
    let meta = fs::metadata(file)?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    let name: String = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let key = format!("{name}-{}-{mtime}", meta.len());
    let final_dir = base.join(&key);
    let app_run = final_dir.join("squashfs-root").join("AppRun");
    if app_run.is_file() {
        return Ok(app_run);
    }
    fs::create_dir_all(base)?;
    // Drop older extractions and leftovers of interrupted ones.
    for entry in fs::read_dir(base)?.flatten() {
        if entry.file_name().to_string_lossy() != key {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
    let _ = fs::remove_dir_all(&final_dir);
    let tmp = base.join(format!(".tmp-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp)?;
    let result = (|| {
        let out = Command::new(fs::canonicalize(file)?)
            .arg("--appimage-extract")
            .current_dir(&tmp)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()?;
        if !out.status.success() || !tmp.join("squashfs-root").join("AppRun").is_file() {
            return Err(io::Error::other(format!(
                "extraction AppImage échouée ({}) : {}",
                out.status,
                String::from_utf8_lossy(&out.stderr).trim()
            )));
        }
        fs::rename(&tmp, &final_dir)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&tmp);
    }
    result?;
    Ok(app_run)
}

/// Uses the extracted copy of an `.AppImage` file (so the bundled OpenSSL can be forced first),
/// or the file itself, with a log line, if the extraction fails.
#[cfg(not(windows))]
fn prefer_extracted(program: PathBuf) -> PathBuf {
    if !is_appimage_file(&program) {
        return program;
    }
    let Some(base) = crate::settings::config_path()
        .and_then(|p| p.parent().map(|p| p.join("moonlight-appimage")))
    else {
        return program;
    };
    match extract_appimage(&program, &base) {
        Ok(app_run) => app_run,
        Err(e) => {
            if let Ok(mut f) = log() {
                let _ = writeln!(
                    f,
                    "AppImage {} non extrait, lancement direct : {e}",
                    program.display()
                );
            }
            program
        }
    }
}

impl Engine {
    pub fn locate(custom: &str) -> Option<Self> {
        if !custom.trim().is_empty() {
            let p = PathBuf::from(custom.trim());
            #[cfg(not(windows))]
            let p = prefer_extracted(p);
            return p.is_file().then_some(Self {
                program: p,
                prefix: vec![],
            });
        }
        #[cfg(windows)]
        {
            if let Some(path) = std::env::current_exe()
                .ok()
                .and_then(|p| {
                    p.parent()
                        .map(|p| p.join("moonlight").join("Moonlight.exe"))
                })
                .filter(|p| p.is_file())
            {
                return Some(Self {
                    program: path,
                    prefix: vec![],
                });
            }
            on_path("Moonlight.exe").map(|program| Self {
                program,
                prefix: vec![],
            })
        }
        #[cfg(not(windows))]
        {
            on_path("moonlight")
                .or_else(|| on_path("Moonlight"))
                .map(|program| Self {
                    program: prefer_extracted(program),
                    prefix: vec![],
                })
                .or_else(|| {
                    on_path("flatpak").map(|program| Self {
                        program,
                        prefix: vec!["run".into(), "com.moonlight_stream.Moonlight".into()],
                    })
                })
        }
    }
    /// Whether this engine is the Flatpak launcher (`flatpak run <app>`).
    fn is_flatpak(&self) -> bool {
        self.prefix.first().map(String::as_str) == Some("run")
            && self
                .prefix
                .iter()
                .any(|a| a.starts_with("com.moonlight_stream"))
    }

    /// Argument vector (before the Moonlight arguments) and environment giving Moonlight a
    /// profile private to Kinseat on Linux/macOS. Without it Moonlight uses the user's global
    /// profile, where its mDNS discovery adds every other place of the same PC (same IP, other
    /// port, other certificate) and mixes their pairing state ("Out of order call to
    /// getservercert", "Server certificate mismatch"). Windows isolates through its portable
    /// working directory instead and gets nothing here.
    fn profile_isolation(&self, dir: &std::path::Path) -> (Vec<String>, Vec<(String, String)>) {
        if cfg!(windows) {
            return (vec![], vec![]);
        }
        let cfg = dir.join("xdg-config").to_string_lossy().into_owned();
        let cache = dir.join("xdg-cache").to_string_lossy().into_owned();
        let data = dir.join("xdg-data").to_string_lossy().into_owned();
        if self.is_flatpak() {
            // `flatpak run` options must come right after `run`, before the application id.
            let opts = vec![
                format!("--filesystem={}", dir.to_string_lossy()),
                format!("--env=XDG_CONFIG_HOME={cfg}"),
                format!("--env=XDG_CACHE_HOME={cache}"),
                format!("--env=XDG_DATA_HOME={data}"),
            ];
            return (opts, vec![]);
        }
        (
            vec![],
            vec![
                ("XDG_CONFIG_HOME".into(), cfg),
                ("XDG_CACHE_HOME".into(), cache),
                ("XDG_DATA_HOME".into(), data),
            ],
        )
    }

    /// Root of an extracted AppImage (`AppRun` next to `usr/lib`) this engine runs from, if any.
    fn appimage_root(&self) -> Option<PathBuf> {
        if cfg!(windows) || self.is_flatpak() {
            return None;
        }
        let real = fs::canonicalize(&self.program).unwrap_or_else(|_| self.program.clone());
        real.ancestors()
            .skip(1)
            .take(4)
            .find(|d| d.join("AppRun").is_file() && d.join("usr").join("lib").is_dir())
            .map(PathBuf::from)
    }

    /// `LD_LIBRARY_PATH` for an extracted AppImage: its bundled `usr/lib` must come first, else
    /// Moonlight mixes its own OpenSSL with the system libssl/libcrypto and the HTTPS pairing
    /// step fails (SslHandshakeFailedError, then "Server certificate mismatch").
    fn library_path(&self, existing: Option<&str>) -> Option<String> {
        let lib = self.appimage_root()?.join("usr").join("lib");
        let lib = lib.to_string_lossy().into_owned();
        Some(match existing.filter(|v| !v.is_empty()) {
            Some(old) => format!("{lib}:{old}"),
            None => lib,
        })
    }

    pub fn command(&self, args: &[String]) -> Command {
        let mut cmd = Command::new(&self.program);
        let isolation = data_dir().map(|dir| self.profile_isolation(&dir));
        let (opts, env) = isolation.unwrap_or_default();
        match self.prefix.split_first() {
            Some((run, rest)) if !opts.is_empty() => {
                cmd.arg(run).args(&opts).args(rest);
            }
            _ => {
                cmd.args(&self.prefix);
            }
        }
        cmd.args(args);
        if !opts.is_empty() || !env.is_empty() {
            if let Some(dir) = data_dir() {
                for sub in ["xdg-config", "xdg-cache", "xdg-data"] {
                    let _ = fs::create_dir_all(dir.join(sub));
                }
            }
        }
        for (key, value) in &env {
            cmd.env(key, value);
        }
        if let Some(path) = self.library_path(std::env::var("LD_LIBRARY_PATH").ok().as_deref()) {
            cmd.env("LD_LIBRARY_PATH", path);
        }
        // The bundled Windows build is portable (`portable.dat`): it keeps its settings, including
        // the pairing certificates, in its *working directory*. Pin that to a per-user writable
        // folder, never Program Files or wherever the client happened to be started from.
        // Moonlight only turns portable mode on when `portable.dat` sits in that directory, so
        // carry the marker over from the bundled copy.
        if let Some(dir) = data_dir() {
            if fs::create_dir_all(&dir).is_ok() {
                let bundled_marker = self.program.parent().map(|p| p.join("portable.dat"));
                if let Some(marker) = bundled_marker.filter(|m| m.is_file()) {
                    let target = dir.join("portable.dat");
                    if !target.exists() {
                        let _ = fs::copy(marker, target);
                    }
                }
                cmd.current_dir(dir);
            }
        }
        cmd
    }
}

/// Journal minimal du raccourci de flux ; une erreur d'E/S ne doit jamais bloquer le crochet.
#[cfg(windows)]
pub fn diagnostic(msg: &str) {
    use std::time::{SystemTime, UNIX_EPOCH};

    let Some(path) = crate::settings::config_path()
        .and_then(|p| p.parent().map(|dir| dir.join("logs").join("client.log")))
    else {
        return;
    };
    let Some(dir) = path.parent() else {
        return;
    };
    if fs::create_dir_all(dir).is_err() {
        return;
    }
    rotate(&path, MAX_LOG);
    let Ok(mut log) = OpenOptions::new().create(true).append(true).open(path) else {
        return;
    };
    if let Ok(now) = SystemTime::now().duration_since(UNIX_EPOCH) {
        let _ = writeln!(log, "{}.{:03} {msg}", now.as_secs(), now.subsec_millis());
    }
}

/// Per-user working directory of the streaming engine.
pub fn data_dir() -> Option<PathBuf> {
    crate::settings::config_path().and_then(|p| p.parent().map(|p| p.join("moonlight")))
}

const MOONLIGHT_ORG: &str = "Moonlight Game Streaming Project";

/// Moonlight settings files that may hold its paired hosts.
fn settings_files() -> Vec<PathBuf> {
    let mut files = Vec::new();
    if let Some(dir) = data_dir() {
        files.push(dir.join(MOONLIGHT_ORG).join("Moonlight.ini"));
        // Isolated Linux/macOS profile (see `Engine::profile_isolation`).
        #[cfg(not(windows))]
        {
            files.clear();
            files.push(
                dir.join("xdg-config")
                    .join(MOONLIGHT_ORG)
                    .join("Moonlight.conf"),
            );
        }
    }
    // The user's global Moonlight profile is no longer the one Kinseat drives: reading it would
    // report a pairing the isolated profile does not have.
    files
}

fn is_real_pem_cert(value: &str) -> bool {
    let decoded = value.replace("\\n", "\n");
    let Some((_, rest)) = decoded.split_once("-----BEGIN CERTIFICATE-----") else {
        return false;
    };
    let Some((body, _)) = rest.split_once("-----END CERTIFICATE-----") else {
        return false;
    };
    !body.chars().all(char::is_whitespace)
}

/// Registry values may be `REG_SZ` text or `REG_BINARY` hex: reject only what is clearly empty,
/// i.e. `@ByteArray()` or a PEM header/footer with no body (Moonlight's mid-pairing placeholder).
#[cfg_attr(not(windows), allow(dead_code))]
fn registry_cert_is_usable(value: &str) -> bool {
    let value = value.trim();
    if value.is_empty() || value == "@ByteArray()" {
        return false;
    }
    let text = if value.chars().all(|c| c.is_ascii_hexdigit()) && value.len() % 2 == 0 {
        (0..value.len())
            .step_by(2)
            .filter_map(|i| u8::from_str_radix(&value[i..i + 2], 16).ok())
            .map(char::from)
            .collect::<String>()
    } else {
        value.to_owned()
    };
    if text.contains("-----BEGIN CERTIFICATE-----") {
        return is_real_pem_cert(&text);
    }
    true
}

/// Server certificate Moonlight stored for the host with this `uuid`, from QSettings INI text.
pub fn srvcert_in_ini(text: &str, uuid: &str) -> Option<String> {
    let mut in_hosts = false;
    let mut uuids = std::collections::HashMap::new();
    let mut certs = std::collections::HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_hosts = line == "[hosts]";
            continue;
        }
        if !in_hosts {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let Some((index, name)) = key.split_once('\\') else {
            continue;
        };
        match name {
            "uuid" => {
                uuids.insert(index.to_owned(), value.trim().to_owned());
            }
            "srvcert" if is_real_pem_cert(value.trim()) => {
                certs.insert(index.to_owned(), value.trim().to_owned());
            }
            _ => {}
        }
    }
    uuids
        .into_iter()
        .find(|(_, u)| u.eq_ignore_ascii_case(uuid))
        .and_then(|(index, _)| certs.remove(&index))
}

/// The PEM block of a stored value, whether its line breaks are escaped (INI) or real (registry).
fn pem_in(value: &str) -> Option<String> {
    let pem = value.replace("\\n", "\n").replace('\r', "");
    let start = pem.find("-----BEGIN ")?;
    let last = pem.rfind("-----END ")?;
    let end = last + 9 + pem[last + 9..].find("-----")? + 5;
    (start < last).then(|| pem[start..end].to_owned())
}

/// Private key of this device, from QSettings INI text: the one Moonlight streams with.
pub fn client_key_in_ini(text: &str) -> Option<String> {
    let mut general = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            general = line == "[General]";
        } else if let Some(value) = line.strip_prefix("key=").filter(|_| general) {
            return pem_in(value);
        }
    }
    None
}

/// Same order as [`paired_cert`]: Kinseat's own profile, then an installed Windows Moonlight.
pub fn client_key() -> Option<String> {
    let own = settings_files()
        .iter()
        .filter_map(|file| fs::read_to_string(file).ok())
        .find_map(|text| client_key_in_ini(&text));
    #[cfg(windows)]
    let own = own.or_else(|| {
        let key = format!("HKCU\\Software\\{MOONLIGHT_ORG}\\Moonlight");
        client_key_in_registry_text(&registry_dump(&[&key, "/v", "key"])?)
    });
    own
}

/// Removes the stored server certificate of host `uuid` from QSettings INI text, so that a new
/// pairing with the same host (same certificate) can be told apart from a stale one.
pub fn without_srvcert(text: &str, uuid: &str) -> Option<String> {
    let mut index = None;
    let mut in_hosts = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            in_hosts = t == "[hosts]";
        } else if in_hosts {
            if let Some((key, value)) = t.split_once('=') {
                if let Some((i, "uuid")) = key.split_once('\\') {
                    if value.trim().eq_ignore_ascii_case(uuid) {
                        index = Some(i.to_owned());
                    }
                }
            }
        }
    }
    let target = format!("{}\\srvcert=", index?);
    let mut in_hosts = false;
    let mut removed = false;
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let t = line.trim();
        if t.starts_with('[') {
            in_hosts = t == "[hosts]";
        } else if in_hosts && t.starts_with(&target) {
            removed = true;
            continue;
        }
        out.push_str(line);
    }
    removed.then_some(out)
}

/// `reg query` output of an installed (non-portable) Moonlight.
#[cfg(windows)]
fn registry_dump(args: &[&str]) -> Option<String> {
    use std::os::windows::process::CommandExt;
    let out = Command::new("reg.exe")
        .arg("query")
        .args(args)
        .creation_flags(0x0800_0000)
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Entries of a `reg query` output: one list of (name, data) per key. A PEM text holds line
/// breaks, which `reg` prints as they are: such lines belong to the value above them.
#[cfg_attr(not(windows), allow(dead_code))]
fn registry_entries(text: &str) -> Vec<Vec<(String, String)>> {
    let mut keys: Vec<Vec<(String, String)>> = Vec::new();
    for line in text.lines() {
        if line.starts_with("HKEY_") {
            keys.push(Vec::new());
            continue;
        }
        let Some(values) = keys.last_mut() else {
            continue;
        };
        let mut parts = line.trim_start().splitn(3, "    ");
        match (parts.next(), parts.next(), parts.next()) {
            (Some(name), Some(kind), data)
                if line.starts_with("    ") && kind.starts_with("REG_") =>
            {
                values.push((name.to_owned(), data.unwrap_or_default().to_owned()));
            }
            _ => {
                if let Some((_, data)) = values.last_mut() {
                    data.push('\n');
                    data.push_str(line);
                }
            }
        }
    }
    keys
}

#[cfg_attr(not(windows), allow(dead_code))]
fn srvcert_in_registry_text(text: &str, uuid: &str) -> Option<String> {
    let value = |key: &[(String, String)], name: &str| {
        key.iter()
            .find(|(n, _)| n == name)
            .map(|(_, data)| data.trim().to_owned())
    };
    registry_entries(text)
        .iter()
        .find(|key| value(key, "uuid").is_some_and(|u| u.eq_ignore_ascii_case(uuid)))
        .and_then(|key| value(key, "srvcert"))
        .filter(|cert| registry_cert_is_usable(cert))
}

#[cfg_attr(not(windows), allow(dead_code))]
fn client_key_in_registry_text(text: &str) -> Option<String> {
    registry_entries(text)
        .iter()
        .flatten()
        .find(|(name, _)| name == "key")
        .and_then(|(_, data)| pem_in(data))
}

/// Server certificate stored in the registry by an installed (non-portable) Moonlight.
#[cfg(windows)]
fn srvcert_in_registry(uuid: &str) -> Option<String> {
    let key = format!("HKCU\\Software\\{MOONLIGHT_ORG}\\Moonlight\\hosts");
    srvcert_in_registry_text(&registry_dump(&[&key, "/s"])?, uuid)
}

/// The certificate Moonlight holds for a host, if it is paired with it.
pub fn paired_cert(uuid: &str) -> Option<String> {
    for file in settings_files() {
        if let Ok(text) = fs::read_to_string(&file) {
            if let Some(cert) = srvcert_in_ini(&text, uuid) {
                return Some(cert);
            }
        }
    }
    #[cfg(windows)]
    {
        srvcert_in_registry(uuid)
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Unique identifier a place announces on its plain-HTTP `/serverinfo` endpoint.
pub fn server_uuid(place: &Place) -> Option<String> {
    use std::io::{Read, Write};
    use std::net::{TcpStream, ToSocketAddrs};
    let addr = (place.address.as_str(), place.port)
        .to_socket_addrs()
        .ok()?
        .next()?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3)).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
    write!(
        stream,
        "GET /serverinfo HTTP/1.0\r\nHost: {}\r\nConnection: close\r\n\r\n",
        place.address
    )
    .ok()?;
    let mut body = String::new();
    stream.take(64 * 1024).read_to_string(&mut body).ok()?;
    let start = body.find("<uniqueid>")? + "<uniqueid>".len();
    let end = body[start..].find("</uniqueid>")? + start;
    Some(body[start..end].trim().to_owned()).filter(|u| !u.is_empty())
}

pub fn stream_args(
    host: &str,
    app: &str,
    s: &Settings,
    native: (u32, u32),
    hz: u32,
) -> Vec<String> {
    let mut args = vec!["stream".into(), host.into(), app.into()];
    let resolution = if s.resolution == "Automatique" {
        Some(native)
    } else if s.resolution == "Personnalisée" {
        Some((s.custom_width, s.custom_height))
    } else {
        s.resolution
            .split_once('×')
            .and_then(|(w, h)| Some((w.trim().parse().ok()?, h.trim().parse().ok()?)))
    };
    if let Some((w, h)) = resolution.filter(|(w, h)| *w >= 640 && *h >= 360) {
        args.extend(["--resolution".into(), format!("{w}x{h}")]);
    }
    let fps = if s.fps == "Fréquence écran" {
        hz
    } else if s.fps == "Automatique" {
        0
    } else {
        s.fps.parse().unwrap_or(0)
    };
    if fps > 0 {
        args.extend(["--fps".into(), fps.to_string()]);
    }
    if !s.automatic_bitrate {
        args.extend(["--bitrate".into(), (s.bitrate * 1000).to_string()]);
    }
    let choice =
        |name: &str, value: &str, args: &mut Vec<String>| args.extend([name.into(), value.into()]);
    choice(
        "--display-mode",
        crate::stream_menu::display_mode(s),
        &mut args,
    );
    choice(
        "--video-codec",
        match s.codec.as_str() {
            "H.264" => "H.264",
            "HEVC" => "HEVC",
            "AV1" => "AV1",
            _ => "auto",
        },
        &mut args,
    );
    choice(
        "--video-decoder",
        match s.decoder.as_str() {
            "Matériel" => "hardware",
            "Logiciel" => "software",
            _ => "auto",
        },
        &mut args,
    );
    choice(
        "--audio-config",
        match s.audio.as_str() {
            "5.1" => "5.1-surround",
            "7.1" => "7.1-surround",
            _ => "stereo",
        },
        &mut args,
    );
    choice(
        "--capture-system-keys",
        match s.keyboard_capture.as_str() {
            "Toujours" => "always",
            "Jamais" => "never",
            _ => "fullscreen",
        },
        &mut args,
    );
    for (key, value) in [
        ("vsync", s.vsync),
        ("frame-pacing", s.frame_pacing),
        ("hdr", s.hdr),
        ("yuv444", s.yuv444),
        ("mute-on-focus-loss", s.mute_focus),
        ("background-gamepad", s.background_gamepad),
        ("absolute-mouse", s.remote_mouse),
        ("performance-overlay", s.osd),
        ("audio-on-host", s.play_on_host),
        ("mouse-buttons-swap", s.invert_mouse),
        ("reverse-scroll-direction", s.invert_scroll),
        ("swap-gamepad-buttons", s.swap_gamepad),
        ("multi-controller", s.multiple_gamepads),
        ("keep-awake", s.keep_awake),
        ("game-optimization", s.game_optimization),
    ] {
        args.push(format!("--{}{key}", if value { "" } else { "no-" }));
    }
    if s.quit_after {
        args.push("--quit-after".into());
    }
    args
}

pub fn log_dir() -> io::Result<PathBuf> {
    let base = crate::settings::config_path()
        .and_then(|p| p.parent().map(PathBuf::from))
        .ok_or_else(|| io::Error::other("Dossier de données absent"))?;
    let dir = base.join("logs");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}
fn log() -> io::Result<std::fs::File> {
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_dir()?.join("moonlight.log"))
}
/// Au-delà, le journal devient `<nom>.1` et un nouveau commence.
const MAX_LOG: u64 = 4 * 1024 * 1024;

fn rotate(path: &std::path::Path, max: u64) {
    if fs::metadata(path).is_ok_and(|m| m.len() > max) {
        let mut old = path.as_os_str().to_owned();
        old.push(".1");
        let _ = fs::rename(path, old);
    }
}
fn rotate_moonlight_log() {
    if let Ok(dir) = log_dir() {
        rotate(&dir.join("moonlight.log"), MAX_LOG);
    }
}
/// Fin d'un journal à partir de `start`.
fn read_from(path: &std::path::Path, start: u64) -> io::Result<String> {
    use io::Seek;
    let mut file = fs::File::open(path)?;
    file.seek(io::SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    io::Read::read_to_end(&mut io::Read::take(file, MAX_LOG), &mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}
fn ended_message(status: std::process::ExitStatus) -> String {
    if status.success() {
        "Flux terminé.".into()
    } else {
        format!("Moonlight s'est arrêté de façon inattendue ({status}). Détails dans Paramètres › Ouvrir les journaux.")
    }
}
fn execute(engine: &Engine, args: &[String]) -> io::Result<std::process::Child> {
    let stdout = log()?;
    let stderr = stdout.try_clone()?;
    engine
        .command(args)
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr))
        .spawn()
}

// SDL may prefix the line with a timestamp; only the numeric token after this marker matters.
fn termination_code(line: &str) -> Option<i128> {
    let marker = "Connection terminated:";
    let rest = line.split_once(marker)?.1.trim_start();
    let token = rest.split_whitespace().next()?;
    if let Some(hex) = token
        .strip_prefix("0x")
        .or_else(|| token.strip_prefix("0X"))
    {
        i128::from_str_radix(hex, 16).ok()
    } else {
        token.parse().ok()
    }
}

fn termination_message(place: &str, code: i128, closed_by_host: Option<bool>) -> String {
    if code == 0 || closed_by_host == Some(true) {
        format!("La session sur {place} a été fermée par le PC hôte.")
    } else {
        format!("La connexion à {place} a été perdue.")
    }
}

fn report_termination(place: &Place, code: i128, tx: &Sender<Event>) {
    // Le moteur a déjà arrêté Moonlight. La requête est bornée ici, même si la résolution
    // DNS ou un pair distant dépasse le délai des sockets. L'UI ne bloque jamais.
    let closed = if code != 0 {
        place.session_access.clone().and_then(|access| {
            let (reply_tx, reply_rx) = mpsc::channel();
            thread::spawn(move || {
                let _ = reply_tx.send(crate::join::session_closed_by_host(&access));
            });
            reply_rx.recv_timeout(Duration::from_secs(2)).ok().flatten()
        })
    } else {
        None
    };
    let _ = tx.send(Event::Terminated(termination_message(
        &place.name,
        code,
        closed,
    )));
}

fn capture_output<R: io::Read + Send + 'static>(
    source: R,
    tx: Sender<i128>,
    observed: Arc<Observed>,
) -> io::Result<()> {
    let mut journal = log()?;
    thread::spawn(move || {
        let mut reader = BufReader::new(source);
        let mut line = Vec::new();
        loop {
            line.clear();
            match reader.read_until(b'\n', &mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let _ = journal.write_all(&line);
                    let text = String::from_utf8_lossy(&line);
                    observed.feed(&text);
                    if let Some(code) = termination_code(&text) {
                        let _ = tx.send(code);
                    }
                }
            }
        }
    });
    Ok(())
}

#[derive(Debug)]
pub enum Event {
    Pair(Result<(), String>),
    Started(u32),
    Retrying(String),
    Stopped(String),
    Terminated(String),
}

/// How long a pairing may wait for the code to be confirmed on the host.
const PAIR_TIMEOUT: Duration = Duration::from_secs(300);

/// Error text of a pairing the user abandoned; the interface ignores it.
pub const PAIR_CANCELLED: &str = "Association annulée.";
const ALREADY_PAIRED_UNCONFIRMED: &str = "Association non confirmée : la place signale cet appareil comme déjà associé sans valider ce code. Sur le PC hôte, retirez l'appareil dans Appareils, puis relancez l'association.";

pub fn pair(engine: Engine, place: Place, pin: String, tx: Sender<Event>, cancel: Arc<AtomicBool>) {
    thread::spawn(move || {
        let _ = tx.send(Event::Pair(pair_blocking(&engine, &place, &pin, &cancel)));
    });
}

/// Moonlight's `pair` command exits with 0 whether pairing succeeded or failed, and only after its
/// dialog is dismissed. Success is therefore read from what Moonlight stores: a (new) server
/// certificate for the place's unique id.
fn pair_blocking(
    engine: &Engine,
    place: &Place,
    pin: &str,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let uuid =
        server_uuid(place).ok_or_else(|| format!("La place {} ne répond pas.", place.host()))?;
    // A certificate left from an earlier pairing would look the same after a new one: drop it from
    // Kinseat's own engine settings. Moonlight re-reads the pairing state from the place anyway.
    if let Some(ini) = data_dir().map(|d| d.join(MOONLIGHT_ORG).join("Moonlight.ini")) {
        if let Some(text) = fs::read_to_string(&ini)
            .ok()
            .and_then(|t| without_srvcert(&t, &uuid))
        {
            let _ = fs::write(&ini, text);
        }
    }
    let before = paired_cert(&uuid);
    rotate_moonlight_log();
    let log_start = log_dir()
        .ok()
        .and_then(|d| fs::metadata(d.join("moonlight.log")).ok())
        .map_or(0, |m| m.len());
    let new_log = || {
        log_dir()
            .ok()
            .and_then(|d| read_from(&d.join("moonlight.log"), log_start).ok())
            .unwrap_or_default()
    };
    let already_paired = || new_log().contains("is already paired");
    // Moonlight reports a failure in a dialog and waits: read it from its log instead.
    let failure = || {
        let log = new_log();
        if log.contains("Incorrect PIN") {
            Some("Code incorrect : la place a refusé le code. Relancez l'association et saisissez le nouveau code sur le PC hôte.".to_owned())
        } else if log.contains("Failed to connect to") {
            Some(format!("Connexion impossible à la place {}.", place.host()))
        } else {
            None
        }
    };
    let args = vec!["pair".into(), place.host(), "--pin".into(), pin.to_owned()];
    let mut child = execute(engine, &args).map_err(|e| format!("Lancement impossible : {e}"))?;
    let started = std::time::Instant::now();
    loop {
        let now = paired_cert(&uuid);
        if now.is_some() && now != before {
            // Paired: close Moonlight's "pairing completed" dialog ourselves.
            thread::sleep(Duration::from_millis(500));
            let _ = child.kill();
            let _ = child.wait();
            return Ok(());
        }
        // "Already paired" is not a success: it proves nothing about this code. Success is only
        // ever a new certificate for this place, confirmed by the host.
        if already_paired() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(ALREADY_PAIRED_UNCONFIRMED.into());
        }
        if let Some(message) = failure() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(message);
        }
        // After a wrong code the place drops this request, so a cancel (or a new code) is the
        // only way forward: do not leave Moonlight waiting in the background.
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(PAIR_CANCELLED.into());
        }
        match child.try_wait() {
            Ok(Some(_)) => {
                return if paired_cert(&uuid).is_some_and(|c| Some(&c) != before.as_ref()) {
                    Ok(())
                } else {
                    Err("Association non confirmée par la place. Vérifiez le code saisi sur le PC hôte puis réessayez.".into())
                };
            }
            Ok(None) => {}
            Err(e) => return Err(format!("Suivi du processus impossible : {e}")),
        }
        if started.elapsed() > PAIR_TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Délai dépassé : le code n'a pas été confirmé sur le PC hôte.".into());
        }
        thread::sleep(Duration::from_millis(500));
    }
}

/// Observations on one Moonlight attempt, shared with the output readers.
#[derive(Default)]
struct Observed {
    saw_video: AtomicBool,
    tail: Mutex<String>,
}

impl Observed {
    fn feed(&self, line: &str) {
        if line.contains("Received first video packet") {
            self.saw_video.store(true, Ordering::Relaxed);
        }
        if let Ok(mut tail) = self.tail.lock() {
            tail.push_str(line);
            if tail.len() > 4000 {
                let mut cut = tail.len() - 4000;
                while !tail.is_char_boundary(cut) {
                    cut += 1;
                }
                tail.drain(..cut);
            }
        }
    }
}

const RETRY_DELAY: Duration = Duration::from_secs(2);

/// Retry the very first connection once when Moonlight failed before any video and the
/// host did not refuse us (known ENet/ping-timeout race after boot, moonlight-qt#1625).
fn should_retry(
    attempt: u32,
    saw_video: bool,
    user_quit: bool,
    exit_ok: bool,
    log_tail: &str,
) -> bool {
    if attempt >= 2 || saw_video || user_quit || exit_ok {
        return false;
    }
    let tail = log_tail.to_lowercase();
    ![
        "not paired",
        "pairing",
        "unauthorized",
        "access denied",
        "forbidden",
        "refus",
    ]
    .iter()
    .any(|m| tail.contains(m))
}

enum Attempt {
    Done,
    Retry,
}

fn run_attempt(
    engine: &Engine,
    place: &Place,
    args: &[String],
    tx: &Sender<Event>,
    stop_rx: &Receiver<()>,
    attempt: u32,
) -> Attempt {
    // A pipe lets us react before Moonlight presents its error page. Pairing still uses
    // execute() and its direct journal redirection.
    let mut child = match engine
        .command(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(e) => {
            let _ = tx.send(Event::Stopped(format!("Lancement impossible : {e}")));
            return Attempt::Done;
        }
    };
    let observed = Arc::new(Observed::default());
    let (term_tx, term_rx) = mpsc::channel();
    let capture = child
        .stdout
        .take()
        .and_then(|out| capture_output(out, term_tx.clone(), observed.clone()).ok())
        .is_some()
        && child
            .stderr
            .take()
            .and_then(|err| capture_output(err, term_tx, observed.clone()).ok())
            .is_some();
    if !capture {
        let _ = child.kill();
        let _ = child.wait();
        let _ = tx.send(Event::Stopped("Journal Moonlight indisponible".into()));
        return Attempt::Done;
    }
    let _ = tx.send(Event::Started(child.id()));
    let retry = |exit_ok: bool| {
        // Let the readers flush the last lines before judging the journal.
        thread::sleep(Duration::from_millis(200));
        let tail = observed.tail.lock().map(|t| t.clone()).unwrap_or_default();
        should_retry(
            attempt,
            observed.saw_video.load(Ordering::Relaxed),
            false,
            exit_ok,
            &tail,
        )
    };
    loop {
        // A deliberate exit takes precedence over any termination line emitted during quit.
        if stop_rx.try_recv().is_ok() {
            // L'UI envoie Ctrl+Alt+Maj+Q à Moonlight. Laisser 5 s pour sa fermeture,
            // puis arrêter uniquement le processus lancé par ce Client.
            let started = std::time::Instant::now();
            loop {
                match child.try_wait() {
                    Ok(Some(status)) => {
                        let _ = tx.send(Event::Stopped(ended_message(status)));
                        return Attempt::Done;
                    }
                    Err(e) => {
                        let _ = tx.send(Event::Stopped(format!(
                            "Suivi du processus impossible : {e}"
                        )));
                        return Attempt::Done;
                    }
                    Ok(None) => {}
                }
                if crate::stream_menu::quit_deadline_reached(started.elapsed()) {
                    break;
                }
                thread::sleep(Duration::from_millis(100));
            }
            let _ = child.kill();
            let _ = child.wait();
            let _ = tx.send(Event::Stopped("Flux arrêté".into()));
            return Attempt::Done;
        }
        if let Ok(code) = term_rx.try_recv() {
            let _ = child.kill();
            let _ = child.wait();
            if code != 0 && retry(false) {
                return Attempt::Retry;
            }
            report_termination(place, code, tx);
            return Attempt::Done;
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                // The reader may still be copying the last buffered line after process exit.
                if let Ok(code) = term_rx.recv_timeout(Duration::from_millis(200)) {
                    if code != 0 && retry(false) {
                        return Attempt::Retry;
                    }
                    report_termination(place, code, tx);
                } else if retry(status.success()) {
                    return Attempt::Retry;
                } else {
                    let _ = tx.send(Event::Stopped(ended_message(status)));
                }
                return Attempt::Done;
            }
            Err(e) => {
                let _ = tx.send(Event::Stopped(format!(
                    "Suivi du processus impossible : {e}"
                )));
                return Attempt::Done;
            }
            Ok(None) => {}
        }
        thread::sleep(Duration::from_millis(20));
    }
}

pub fn stream(engine: Engine, place: Place, args: Vec<String>, tx: Sender<Event>) -> Sender<()> {
    let (stop_tx, stop_rx): (Sender<()>, Receiver<()>) = mpsc::channel();
    thread::spawn(move || {
        rotate_moonlight_log();
        let mut attempt = 1;
        loop {
            match run_attempt(&engine, &place, &args, &tx, &stop_rx, attempt) {
                Attempt::Done => return,
                Attempt::Retry => {
                    let msg = "Première connexion échouée, nouvel essai…";
                    let _ = tx.send(Event::Retrying(msg.into()));
                    attempt += 1;
                    if let Ok(mut journal) = log() {
                        let _ = writeln!(journal, "\n=== tentative {attempt} ({msg}) ===");
                    }
                    // Wait, but honour a quit requested meanwhile.
                    let waited = std::time::Instant::now();
                    while waited.elapsed() < RETRY_DELAY {
                        if stop_rx.try_recv().is_ok() {
                            let _ = tx.send(Event::Stopped("Flux arrêté".into()));
                            return;
                        }
                        thread::sleep(Duration::from_millis(50));
                    }
                }
            }
        }
    });
    stop_tx
}
#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(windows))]
    fn fake_appimage(dir: &std::path::Path, name: &str, ok: bool) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let f = dir.join(name);
        let body = if ok {
            "#!/bin/sh\n[ \"$1\" = --appimage-extract ] || exit 2\nmkdir -p squashfs-root/usr/lib && : > squashfs-root/AppRun\n"
        } else {
            "#!/bin/sh\necho boom >&2\nexit 1\n"
        };
        fs::write(&f, body).unwrap();
        fs::set_permissions(&f, fs::Permissions::from_mode(0o755)).unwrap();
        f
    }

    #[cfg(not(windows))]
    #[test]
    fn appimage_file_is_extracted_once_and_old_ones_removed() {
        let root = std::env::temp_dir().join(format!("kinseat-extract-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let base = root.join("store");
        let img = fake_appimage(&root, "Moonlight-1.AppImage", true);
        let run = extract_appimage(&img, &base).unwrap();
        assert!(run.ends_with("squashfs-root/AppRun") && run.is_file());
        assert!(run.parent().unwrap().join("usr/lib").is_dir());
        assert_eq!(extract_appimage(&img, &base).unwrap(), run);
        let img2 = fake_appimage(&root, "Moonlight-2.AppImage", true);
        let run2 = extract_appimage(&img2, &base).unwrap();
        assert!(!run.exists() && run2.is_file());
        assert_eq!(fs::read_dir(&base).unwrap().count(), 1);
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(not(windows))]
    #[test]
    fn failed_appimage_extraction_leaves_nothing() {
        let root = std::env::temp_dir().join(format!("kinseat-extractko-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let base = root.join("store");
        let img = fake_appimage(&root, "Moonlight-bad.AppImage", false);
        assert!(extract_appimage(&img, &base).is_err());
        assert_eq!(fs::read_dir(&base).unwrap().count(), 0);
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(not(windows))]
    #[test]
    #[ignore = "needs the real AppImage of the lab"]
    fn real_appimage_extracts() {
        let img = PathBuf::from("/root/projects/kinseat/lab/moonlight-linux/ml.AppImage");
        let base = std::env::temp_dir().join(format!("kinseat-real-{}", std::process::id()));
        let run = extract_appimage(&img, &base).unwrap();
        assert!(run.is_file() && run.parent().unwrap().join("usr/lib").is_dir());
        let _ = fs::remove_dir_all(&base);
    }

    #[cfg(not(windows))]
    #[test]
    fn extracted_appimage_gets_its_own_libs_first() {
        let root = std::env::temp_dir().join(format!("kinseat-appimg-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("usr/lib")).unwrap();
        fs::create_dir_all(root.join("usr/bin")).unwrap();
        fs::write(root.join("AppRun"), "").unwrap();
        fs::write(root.join("usr/bin/moonlight"), "").unwrap();
        let real = fs::canonicalize(&root).unwrap();
        let lib = real.join("usr/lib").to_string_lossy().into_owned();
        for program in [root.join("AppRun"), root.join("usr/bin/moonlight")] {
            let e = Engine {
                program,
                prefix: vec![],
            };
            assert_eq!(e.library_path(None), Some(lib.clone()));
            assert_eq!(
                e.library_path(Some("/opt/x")),
                Some(format!("{lib}:/opt/x"))
            );
        }
        let plain = Engine {
            program: "/usr/bin/moonlight".into(),
            prefix: vec![],
        };
        assert_eq!(plain.library_path(Some("/opt/x")), None);
        let flatpak = Engine {
            program: root.join("AppRun"),
            prefix: vec!["run".into(), "com.moonlight_stream.Moonlight".into()],
        };
        assert_eq!(flatpak.library_path(None), None);
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(not(windows))]
    #[test]
    fn linux_profile_is_isolated_per_kinseat() {
        let dir = std::path::Path::new("/data/moonlight");
        let native = Engine {
            program: "/usr/bin/moonlight".into(),
            prefix: vec![],
        };
        let (opts, env) = native.profile_isolation(dir);
        assert!(opts.is_empty());
        assert!(env.contains(&(
            "XDG_CONFIG_HOME".into(),
            "/data/moonlight/xdg-config".into()
        )));
        assert!(env.iter().any(|(k, _)| k == "XDG_CACHE_HOME"));

        let flatpak = Engine {
            program: "/usr/bin/flatpak".into(),
            prefix: vec!["run".into(), "com.moonlight_stream.Moonlight".into()],
        };
        let (opts, env) = flatpak.profile_isolation(dir);
        assert!(env.is_empty());
        assert!(opts.contains(&"--filesystem=/data/moonlight".to_string()));
        assert!(opts.contains(&"--env=XDG_CONFIG_HOME=/data/moonlight/xdg-config".to_string()));
    }

    #[cfg(not(windows))]
    #[test]
    fn flatpak_options_precede_app_id() {
        let e = Engine {
            program: "/usr/bin/flatpak".into(),
            prefix: vec!["run".into(), "com.moonlight_stream.Moonlight".into()],
        };
        let args: Vec<String> = e
            .command(&["stream".into(), "h:1".into()])
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        if args.iter().any(|a| a.starts_with("--filesystem=")) {
            let app = args
                .iter()
                .position(|a| a.starts_with("com.moonlight"))
                .unwrap();
            assert_eq!(args[0], "run");
            assert!(args[1..app].iter().all(|a| a.starts_with("--")));
            assert_eq!(&args[app + 1..], ["stream", "h:1"]);
        }
    }
    #[test]
    fn log_is_rotated_and_read_from_its_end() {
        let dir = std::env::temp_dir().join(format!("kinseat-log-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("m.log");
        fs::write(&path, b"ancien\nnouveau").unwrap();
        rotate(&path, 100);
        assert_eq!(read_from(&path, 7).unwrap(), "nouveau");
        assert_eq!(read_from(&path, 999).unwrap(), "");
        rotate(&path, 5);
        assert!(!path.exists() && dir.join("m.log.1").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn retry_only_on_early_failure() {
        assert!(should_retry(1, false, false, false, "error 10055"));
        assert!(!should_retry(2, false, false, false, "error 10055"));
        assert!(!should_retry(1, true, false, false, "error 10055"));
        assert!(!should_retry(1, false, true, false, "error 10055"));
        assert!(!should_retry(1, false, false, true, ""));
        assert!(!should_retry(1, false, false, false, "Host: Not paired"));
        assert!(!should_retry(1, false, false, false, "401 Unauthorized"));
    }

    #[test]
    fn detects_termination_line() {
        assert_eq!(termination_code("Connection terminated: 0"), Some(0));
        assert_eq!(termination_code("Connection terminated: 42"), Some(42));
        assert_eq!(termination_code("Connection terminated: -101"), Some(-101));
        assert_eq!(
            termination_code("[SDL 17:44:01] Error: Connection terminated: 0x8000FFFF"),
            Some(0x8000FFFF)
        );
        assert_eq!(
            termination_code("Connection terminated: 0xFFFFFFFFFFFFFFFF"),
            Some(0xFFFFFFFFFFFFFFFF)
        );
        assert_eq!(termination_code("Connection started: 0"), None);
        assert_eq!(termination_code("Connection terminated: unknown"), None);
    }

    #[test]
    fn explains_termination_without_exposing_code() {
        let host = "La session sur Place salon a été fermée par le PC hôte.";
        let lost = "La connexion à Place salon a été perdue.";
        assert_eq!(termination_message("Place salon", 0, None), host);
        assert_eq!(termination_message("Place salon", 0, Some(false)), host);
        assert_eq!(termination_message("Place salon", -1, Some(true)), host);
        assert_eq!(termination_message("Place salon", -1, Some(false)), lost);
        assert_eq!(termination_message("Place salon", -101, None), lost);
    }
    /// Real pairing against a running place: `KINSEAT_LIVE_PLACE=host:port KINSEAT_LIVE_PIN=1234
    /// cargo test -p kinseat-client -- --ignored live_pair` while the PIN is submitted on the host.
    #[test]
    #[ignore]
    fn live_pair() {
        let place =
            crate::discovery::parse_address(&std::env::var("KINSEAT_LIVE_PLACE").unwrap()).unwrap();
        let pin = std::env::var("KINSEAT_LIVE_PIN").unwrap();
        let engine = Engine::locate("").expect("moonlight on PATH");
        // KINSEAT_LIVE_CANCEL_AFTER=n: the user presses "Annuler" after n seconds.
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_after = std::env::var("KINSEAT_LIVE_CANCEL_AFTER").ok();
        if let Some(secs) = cancel_after.as_deref().and_then(|s| s.parse().ok()) {
            let flag = cancel.clone();
            thread::spawn(move || {
                thread::sleep(Duration::from_secs(secs));
                flag.store(true, Ordering::Relaxed);
            });
        }
        let started = std::time::Instant::now();
        let result = pair_blocking(&engine, &place, &pin, &cancel);
        eprintln!("live_pair result: {result:?} after {:?}", started.elapsed());
        if cancel_after.is_some() {
            assert_eq!(result, Err(PAIR_CANCELLED.to_owned()));
        } else {
            assert!(result.is_ok(), "{result:?}");
        }
    }
    #[test]
    fn reads_the_certificate_of_the_matching_host() {
        let ini = "[General]\nuniqueid=ab\n[hosts]\n1\\uuid=AAA\n1\\srvcert=@ByteArray(-----BEGIN CERTIFICATE-----\\none\\n-----END CERTIFICATE-----)\n2\\uuid=1df69d1e-b8a9\n2\\srvcert=@ByteArray(-----BEGIN CERTIFICATE-----\\ntwo\\n-----END CERTIFICATE-----)\nsize=2\n";
        assert_eq!(
            srvcert_in_ini(ini, "1DF69D1E-B8A9").as_deref(),
            Some("@ByteArray(-----BEGIN CERTIFICATE-----\\ntwo\\n-----END CERTIFICATE-----)")
        );
        assert_eq!(srvcert_in_ini(ini, "zzz"), None);
        let unpaired = "[hosts]\n1\\uuid=AAA\n1\\srvcert=\n";
        assert_eq!(srvcert_in_ini(unpaired, "AAA"), None);
        let discovered = "[hosts]\n1\\srvcert=@ByteArray()\n1\\uuid=AAA\n";
        assert_eq!(srvcert_in_ini(discovered, "AAA"), None);
        let stripped = without_srvcert(ini, "1DF69D1E-B8A9").unwrap();
        assert_eq!(srvcert_in_ini(&stripped, "1DF69D1E-B8A9"), None);
        assert_eq!(
            srvcert_in_ini(&stripped, "AAA").as_deref(),
            Some("@ByteArray(-----BEGIN CERTIFICATE-----\\none\\n-----END CERTIFICATE-----)")
        );
        assert!(stripped.contains("[General]\nuniqueid=ab\n"));
        assert_eq!(without_srvcert(ini, "zzz"), None);
    }
    #[test]
    fn reads_multi_line_values_of_an_installed_moonlight() {
        let text = "\r\nHKEY_CURRENT_USER\\Software\\M\\Moonlight\r\n    key    REG_SZ    @ByteArray(-----BEGIN PRIVATE KEY-----\nYWJj\n-----END PRIVATE KEY-----\n)\r\n\r\nHKEY_CURRENT_USER\\Software\\M\\Moonlight\\hosts\\1\r\n    hostname    REG_SZ    \r\n    srvcert    REG_SZ    @ByteArray(-----BEGIN CERTIFICATE-----\nb25l\n-----END CERTIFICATE-----\n)\r\n    uuid    REG_SZ    AAA\r\n\r\nHKEY_CURRENT_USER\\Software\\M\\Moonlight\\hosts\\2\r\n    uuid    REG_SZ    BBB\r\n    srvcert    REG_SZ    @ByteArray()\r\n";
        assert_eq!(
            client_key_in_registry_text(text).as_deref(),
            Some("-----BEGIN PRIVATE KEY-----\nYWJj\n-----END PRIVATE KEY-----")
        );
        assert!(srvcert_in_registry_text(text, "aaa").is_some_and(|c| c.contains("b25l")));
        assert_eq!(srvcert_in_registry_text(text, "BBB"), None);
        assert_eq!(srvcert_in_registry_text(text, "CCC"), None);
    }
    /// Lit le vrai registre : valeurs posées par le script du labo.
    #[cfg(windows)]
    #[test]
    #[ignore = "needs values in the registry"]
    fn live_registry() {
        println!(
            "LIVE cle={:?} certificat={}",
            client_key().map(|k| k.lines().count()),
            paired_cert("LIVE-1").is_some()
        );
    }
    #[test]
    fn registry_rejects_only_clearly_empty_certificates() {
        assert!(!registry_cert_is_usable("@ByteArray()"));
        assert!(!registry_cert_is_usable(
            "@ByteArray(-----BEGIN CERTIFICATE-----\\n-----END CERTIFICATE-----\\n)"
        ));
        let empty_hex = "-----BEGIN CERTIFICATE-----\n-----END CERTIFICATE-----\n"
            .bytes()
            .fold(String::new(), |mut acc, b| {
                use std::fmt::Write;
                let _ = write!(acc, "{b:02X}");
                acc
            });
        assert!(!registry_cert_is_usable(&empty_hex));
        assert!(registry_cert_is_usable("2D2D2D2D2D424547494E"));
        assert!(registry_cert_is_usable(
            "@ByteArray(-----BEGIN CERTIFICATE-----\\nYWJjZA==\\n-----END CERTIFICATE-----)"
        ));
    }
    #[test]
    fn accepts_only_nonempty_pem_certificates() {
        let empty = "-----BEGIN CERTIFICATE-----\\n-----END CERTIFICATE-----";
        let valid = "-----BEGIN CERTIFICATE-----\\nYWJjZA==\\n-----END CERTIFICATE-----";
        assert!(!is_real_pem_cert(empty));
        assert!(is_real_pem_cert(valid));
        assert!(!is_real_pem_cert("@ByteArray()"));

        // Exact QSettings placeholder emitted by Moonlight while pairing is incomplete.
        let ini = "[hosts]\n1\\uuid=AAA\n1\\srvcert=@ByteArray(-----BEGIN CERTIFICATE-----\\n-----END CERTIFICATE-----\\n)\n";
        assert_eq!(srvcert_in_ini(ini, "AAA"), None);
        let ini = format!("[hosts]\n1\\uuid=AAA\n1\\srvcert=@ByteArray({valid}\\n)\n");
        assert!(srvcert_in_ini(&ini, "AAA").is_some());
        let empty_ini = "[hosts]\n1\\uuid=AAA\n1\\srvcert=@ByteArray()\n";
        assert_eq!(srvcert_in_ini(empty_ini, "AAA"), None);
    }

    #[test]
    fn stream_options() {
        let s = Settings {
            automatic_bitrate: false,
            bitrate: 25,
            display_mode: "Fenêtré sans bordure".into(),
            ..Default::default()
        };
        let a = stream_args("host:48100", "Desktop", &s, (2560, 1600), 60);
        assert_eq!(&a[..3], ["stream", "host:48100", "Desktop"]);
        assert!(a.windows(2).any(|w| w == ["--resolution", "2560x1600"]));
        assert!(a.windows(2).any(|w| w == ["--bitrate", "25000"]));
        assert!(a.windows(2).any(|w| w == ["--display-mode", "borderless"]));
        assert!(a.contains(&"--no-hdr".to_owned()));
        assert!(a.contains(&"--keep-awake".to_owned()));
        assert!(a.contains(&"--no-audio-on-host".to_owned()));
        assert!(!a.contains(&"--quit-after".to_owned()));
    }
}
