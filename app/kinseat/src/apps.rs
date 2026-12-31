//! Applications installées sur ce PC, trouvées sans rien télécharger : menu Démarrer,
//! registre, et dossiers où l'on range d'habitude les émulateurs.
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Game,
    Emulator,
    Browser,
    Office,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    pub name: String,
    pub exe: String,
    pub kind: Kind,
    /// Consoles d'un émulateur, famille d'une application ; vide si inconnue.
    pub about: &'static str,
}

/// (début du nom de l'exécutable, nom affiché, sorte, précision)
const KNOWN: &[(&str, &str, Kind, &str)] = &[
    ("ryujinx", "Ryujinx", Kind::Emulator, "Switch"),
    ("yuzu", "yuzu", Kind::Emulator, "Switch"),
    ("suyu", "suyu", Kind::Emulator, "Switch"),
    ("sudachi", "Sudachi", Kind::Emulator, "Switch"),
    ("citron", "Citron", Kind::Emulator, "Switch"),
    ("eden", "Eden", Kind::Emulator, "Switch"),
    ("cemu", "Cemu", Kind::Emulator, "Wii U"),
    ("dolphin", "Dolphin", Kind::Emulator, "GameCube et Wii"),
    ("azahar", "Azahar", Kind::Emulator, "Nintendo 3DS"),
    ("lime3ds", "Lime3DS", Kind::Emulator, "Nintendo 3DS"),
    ("citra", "Citra", Kind::Emulator, "Nintendo 3DS"),
    ("melonds", "melonDS", Kind::Emulator, "Nintendo DS"),
    ("desmume", "DeSmuME", Kind::Emulator, "Nintendo DS"),
    ("mgba", "mGBA", Kind::Emulator, "Game Boy Advance"),
    (
        "visualboyadvance",
        "VisualBoyAdvance",
        Kind::Emulator,
        "Game Boy Advance",
    ),
    ("project64", "Project64", Kind::Emulator, "Nintendo 64"),
    ("simple64", "simple64", Kind::Emulator, "Nintendo 64"),
    ("snes9x", "Snes9x", Kind::Emulator, "Super Nintendo"),
    ("mesen", "Mesen", Kind::Emulator, "NES et Super Nintendo"),
    ("pcsx2", "PCSX2", Kind::Emulator, "PlayStation 2"),
    ("rpcs3", "RPCS3", Kind::Emulator, "PlayStation 3"),
    ("shadps4", "shadPS4", Kind::Emulator, "PlayStation 4"),
    ("duckstation", "DuckStation", Kind::Emulator, "PlayStation"),
    ("epsxe", "ePSXe", Kind::Emulator, "PlayStation"),
    ("ppsspp", "PPSSPP", Kind::Emulator, "PSP"),
    ("vita3k", "Vita3K", Kind::Emulator, "PS Vita"),
    ("xemu", "xemu", Kind::Emulator, "Xbox"),
    ("xenia", "Xenia", Kind::Emulator, "Xbox 360"),
    ("flycast", "Flycast", Kind::Emulator, "Dreamcast"),
    ("redream", "redream", Kind::Emulator, "Dreamcast"),
    ("mame", "MAME", Kind::Emulator, "Bornes d'arcade"),
    (
        "retroarch",
        "RetroArch",
        Kind::Emulator,
        "Plusieurs consoles",
    ),
    ("bizhawk", "BizHawk", Kind::Emulator, "Plusieurs consoles"),
    ("emuhawk", "BizHawk", Kind::Emulator, "Plusieurs consoles"),
    (
        "emulationstation",
        "EmulationStation",
        Kind::Emulator,
        "Plusieurs consoles",
    ),
    ("es-de", "ES-DE", Kind::Emulator, "Plusieurs consoles"),
    ("retrobat", "RetroBat", Kind::Emulator, "Plusieurs consoles"),
    (
        "launchbox",
        "LaunchBox",
        Kind::Emulator,
        "Plusieurs consoles",
    ),
    ("scummvm", "ScummVM", Kind::Emulator, "Jeux d'aventure"),
    ("dosbox", "DOSBox", Kind::Emulator, "Jeux DOS"),
    ("chrome", "Google Chrome", Kind::Browser, "Navigateur"),
    ("firefox", "Firefox", Kind::Browser, "Navigateur"),
    ("msedge", "Microsoft Edge", Kind::Browser, "Navigateur"),
    ("brave", "Brave", Kind::Browser, "Navigateur"),
    ("opera", "Opera", Kind::Browser, "Navigateur"),
    ("vivaldi", "Vivaldi", Kind::Browser, "Navigateur"),
    ("librewolf", "LibreWolf", Kind::Browser, "Navigateur"),
    ("winword", "Word", Kind::Office, "Bureautique"),
    ("excel", "Excel", Kind::Office, "Bureautique"),
    ("powerpnt", "PowerPoint", Kind::Office, "Bureautique"),
    ("onenote", "OneNote", Kind::Office, "Bureautique"),
    ("outlook", "Outlook", Kind::Office, "Bureautique"),
    ("soffice", "LibreOffice", Kind::Office, "Bureautique"),
    ("swriter", "LibreOffice Writer", Kind::Office, "Bureautique"),
    ("scalc", "LibreOffice Calc", Kind::Office, "Bureautique"),
    (
        "simpress",
        "LibreOffice Impress",
        Kind::Office,
        "Bureautique",
    ),
    ("onlyoffice", "ONLYOFFICE", Kind::Office, "Bureautique"),
    ("acrobat", "Adobe Acrobat", Kind::Office, "Bureautique"),
    ("acrord32", "Adobe Reader", Kind::Office, "Bureautique"),
    ("sumatrapdf", "SumatraPDF", Kind::Office, "Bureautique"),
    ("vlc", "VLC", Kind::Other, "Vidéo et musique"),
    ("spotify", "Spotify", Kind::Other, "Vidéo et musique"),
    ("obs64", "OBS Studio", Kind::Other, "Vidéo et musique"),
];

/// Extrait le nom d'un fichier Windows, quel que soit le système qui l'exécute.
pub fn stem(exe: &str) -> &str {
    let file = exe.rsplit(['\\', '/']).next().unwrap_or(exe);
    match file.rsplit_once('.') {
        Some((stem, ext)) if ext.eq_ignore_ascii_case("exe") => stem,
        _ => file,
    }
}

/// Application reconnue à son exécutable (« pcsx2-qt », « PPSSPPWindows64 »…).
pub fn known(exe: &str) -> Option<(&'static str, Kind, &'static str)> {
    let stem = stem(exe).to_lowercase();
    KNOWN
        .iter()
        .find(|(prefix, _, kind, _)| {
            stem.strip_prefix(prefix).is_some_and(|rest| {
                // « edenred », « chrome_proxy », « cemuhook » : un autre programme.
                rest.is_empty()
                    || (*kind == Kind::Emulator
                        && (rest.starts_with(['-', '_', ' ', '.', 'w', 'x'])
                            || rest.starts_with(|c: char| c.is_ascii_digit()))
                        && !unwanted(rest))
            })
        })
        .map(|(_, name, kind, about)| (*name, *kind, *about))
}

/// Désinstalleurs, aides, mises à jour : jamais utiles à un joueur.
fn unwanted(name: &str) -> bool {
    const WORDS: [&str; 19] = [
        "uninst",
        "désinst",
        "desinst",
        "unins0",
        "setup",
        "install",
        "update",
        "readme",
        "lisez",
        "manual",
        "manuel",
        "aide",
        "help",
        "crash",
        "report",
        "documentation",
        "website",
        "repair",
        "config",
    ];
    let name = name.to_lowercase();
    WORDS.iter().any(|word| name.contains(word))
}

/// Une entrée retenue du menu Démarrer.
fn from_shortcut(name: &str, exe: &str, windows: &str, home: &str) -> Option<App> {
    let lower = exe.to_lowercase();
    if !lower.ends_with(".exe") || unwanted(name) || unwanted(stem(exe)) {
        return None;
    }
    let inside = |folder: &str| {
        !folder.is_empty() && lower.starts_with(&format!("{}\\", folder.to_lowercase()))
    };
    if inside(windows) {
        return None;
    }
    let known = known(exe);
    // Installée dans le profil de l'hôte : le compte du joueur n'y a pas accès.
    if inside(home) && known.is_none_or(|(_, kind, _)| kind != Kind::Emulator) {
        return None;
    }
    let (kind, about) = known.map_or((Kind::Other, ""), |(_, kind, about)| (kind, about));
    Some(App {
        name: name.trim().to_owned(),
        exe: exe.to_owned(),
        kind,
        about,
    })
}

/// Cible d'un raccourci `.lnk` sans arguments (format MS-SHLLINK).
fn shortcut_target(data: &[u8]) -> Option<String> {
    let u32_at = |at: usize| -> Option<usize> {
        Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize)
    };
    if u32_at(0)? != 0x4C {
        return None;
    }
    let flags = u32_at(0x14)?;
    let (has_list, has_info, has_arguments) = (flags & 1 != 0, flags & 2 != 0, flags & 0x20 != 0);
    if !has_info || has_arguments {
        return None;
    }
    let mut info = 0x4C;
    if has_list {
        info += 2 + usize::from(u16::from_le_bytes(
            data.get(info..info + 2)?.try_into().ok()?,
        ));
    }
    let header = u32_at(info + 4)?;
    if u32_at(info + 8)? & 1 == 0 {
        return None; // cible réseau
    }
    if header >= 0x24 {
        let base = info + u32_at(info + 28)?;
        let text: Vec<u16> = data
            .get(base..)?
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .take_while(|unit| *unit != 0)
            .collect();
        return Some(String::from_utf16_lossy(&text));
    }
    let base = info + u32_at(info + 16)?;
    let text: String = data
        .get(base..)?
        .iter()
        .take_while(|byte| **byte != 0)
        .map(|byte| char::from(*byte))
        .collect();
    Some(text)
}

/// Parcourt `folder` ; `seen` borne le travail total sur les gros disques.
fn walk(folder: &Path, depth: usize, seen: &mut usize, found: &mut dyn FnMut(PathBuf)) {
    if *seen > 20_000 {
        return;
    }
    *seen += 1;
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            if depth > 0 {
                walk(&entry.path(), depth - 1, seen, found);
            }
        } else {
            found(entry.path());
        }
    }
}

/// Garde une seule entrée par exécutable, et la version la plus récente d'un émulateur dont
/// les anciennes traînent encore ; émulateurs d'abord, puis par nom.
fn tidy(mut apps: Vec<App>, age: impl Fn(&str) -> u64) -> Vec<App> {
    let mut paths = HashSet::new();
    apps.retain(|app| paths.insert(app.exe.to_lowercase()));
    apps.sort_by_cached_key(|app| std::cmp::Reverse(age(&app.exe)));
    let mut emulators = HashSet::new();
    apps.retain(|app| {
        app.kind != Kind::Emulator || emulators.insert(known(&app.exe).map(|(name, _, _)| name))
    });
    apps.sort_by_key(|app| (app.kind, app.name.to_lowercase()));
    apps
}

/// Recherche complète ; quelques secondes, à lancer hors du fil de l'interface.
#[cfg(windows)]
pub fn scan() -> Vec<App> {
    let var = |name: &str| std::env::var(name).unwrap_or_default();
    let (windows, home) = (var("SystemRoot"), var("USERPROFILE"));
    let mut apps = Vec::new();
    let mut seen = 0;

    for base in [var("ProgramData"), var("APPDATA")] {
        if base.is_empty() {
            continue;
        }
        let menu = Path::new(&base).join(r"Microsoft\Windows\Start Menu\Programs");
        walk(&menu, 4, &mut seen, &mut |path| {
            if !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
            {
                return;
            }
            let name = path
                .file_stem()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let target = std::fs::read(&path)
                .ok()
                .and_then(|data| shortcut_target(&data));
            if let Some(exe) = target.filter(|exe| Path::new(exe).is_file()) {
                apps.extend(from_shortcut(&name, &exe, &windows, &home));
            }
        });
    }

    // Office n'écrit pas toujours sa cible dans ses raccourcis : le registre la donne.
    for (prefix, name, kind, about) in KNOWN {
        if *kind == Kind::Emulator {
            continue;
        }
        if let Some(exe) = registered(&format!("{prefix}.exe")).filter(|e| Path::new(e).is_file()) {
            apps.push(App {
                name: (*name).into(),
                exe,
                kind: *kind,
                about,
            });
        }
    }

    // Les émulateurs s'installent rarement : on les cherche là où on les pose.
    let mut emulator = |path: PathBuf| {
        let exe = path.to_string_lossy().into_owned();
        if !exe.to_lowercase().ends_with(".exe") {
            return;
        }
        if let Some((name, Kind::Emulator, about)) = known(&exe) {
            apps.push(App {
                name: name.into(),
                exe,
                kind: Kind::Emulator,
                about,
            });
        }
    };
    for folder in ["Desktop", "Documents", "Downloads"] {
        walk(&Path::new(&home).join(folder), 3, &mut seen, &mut emulator);
    }
    for folder in [
        var("LOCALAPPDATA"),
        var("APPDATA"),
        var("ProgramFiles"),
        var("ProgramFiles(x86)"),
    ] {
        if !folder.is_empty() {
            walk(Path::new(&folder), 2, &mut seen, &mut emulator);
        }
    }
    for root in local_drives() {
        let Ok(entries) = std::fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            let likely = [
                "emu",
                "émul",
                "jeu",
                "game",
                "rom",
                "retro",
                "launchbox",
                "nintendo",
                "switch",
                "console",
            ]
            .iter()
            .any(|word| name.contains(word))
                || known(&name).is_some();
            if likely && entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                walk(&entry.path(), 4, &mut seen, &mut emulator);
            }
        }
    }
    tidy(apps, |exe| {
        std::fs::metadata(exe)
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |time| time.as_secs())
    })
}

#[cfg(not(windows))]
pub fn scan() -> Vec<App> {
    let _ = (from_shortcut, shortcut_target, walk);
    tidy(Vec::new(), |_| 0)
}

/// Disques internes seulement : ni réseau, ni clé, ni lecteur vide.
#[cfg(windows)]
fn local_drives() -> Vec<PathBuf> {
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
    const FIXED: u32 = 3;
    (b'A'..=b'Z')
        .map(|letter| format!("{}:\\", char::from(letter)))
        .filter(|root| {
            let wide: Vec<u16> = root.encode_utf16().chain([0]).collect();
            // SAFETY : chaîne UTF-16 terminée par un zéro, vivante pendant l'appel.
            unsafe { GetDriveTypeW(wide.as_ptr()) == FIXED }
        })
        .map(PathBuf::from)
        .collect()
}

/// Valeur par défaut d'une clé de HKLM, sans guillemets.
#[cfg(windows)]
pub fn registry_text(key: &str, value: Option<&str>) -> Option<String> {
    use windows_sys::Win32::System::Registry::{
        RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ,
    };
    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
    let (key, value) = (wide(key), value.map(wide));
    let mut buffer = [0_u16; 1024];
    let mut size = std::mem::size_of_val(&buffer) as u32;
    // SAFETY : tampons valides pendant l'appel, taille donnée en octets.
    let code = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            value.as_ref().map_or(std::ptr::null(), |v| v.as_ptr()),
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if code != 0 {
        return None;
    }
    let length = buffer.iter().position(|unit| *unit == 0)?;
    let text = String::from_utf16_lossy(&buffer[..length]);
    let text = text.trim().trim_matches('"').to_owned();
    (!text.is_empty()).then_some(text)
}

#[cfg(windows)]
fn registered(exe: &str) -> Option<String> {
    registry_text(
        &format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{exe}"),
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emulators_are_recognised_by_their_executable() {
        let about = |exe: &str| known(exe).map(|(_, _, about)| about);
        assert_eq!(about(r"D:\Emu\Ryujinx.exe"), Some("Switch"));
        assert_eq!(about(r"D:\Emu\Cemu.exe"), Some("Wii U"));
        assert_eq!(about(r"D:\Emu\Dolphin.exe"), Some("GameCube et Wii"));
        assert_eq!(about(r"D:\Emu\pcsx2-qt.exe"), Some("PlayStation 2"));
        assert_eq!(about(r"D:\Emu\PPSSPPWindows64.exe"), Some("PSP"));
        assert_eq!(about(r"C:\Edenred\edenred.exe"), None);
        assert_eq!(about(r"C:\Chrome\chrome_proxy.exe"), None);
        assert_eq!(about(r"D:\Jeux\dolphinfish.exe"), None);
    }

    #[test]
    fn start_menu_noise_is_dropped() {
        let keep =
            |name: &str, exe: &str| from_shortcut(name, exe, r"C:\Windows", r"C:\Users\Hote");
        assert!(keep("Désinstaller VLC", r"C:\VLC\uninstall.exe").is_none());
        assert!(keep("Bloc-notes", r"C:\Windows\notepad.exe").is_none());
        assert!(keep(
            "Discord",
            r"C:\Users\Hote\AppData\Local\Discord\Discord.exe"
        )
        .is_none());
        assert!(keep("Ryujinx", r"C:\Users\Hote\Ryujinx\Ryujinx.exe").is_some());
        let app = keep("Firefox", r"C:\Program Files\Mozilla Firefox\firefox.exe").unwrap();
        assert_eq!((app.kind, app.about), (Kind::Browser, "Navigateur"));
    }

    #[test]
    fn shortcut_target_is_read_from_the_file() {
        let path = b"C:\\Jeux\\jeu.exe\0";
        let mut data = vec![0_u8; 0x4C];
        data[0] = 0x4C;
        data[0x14] = 2; // LinkInfo, sans arguments
        let mut info = vec![0_u8; 0x1C];
        info[4] = 0x1C;
        info[8] = 1;
        info[16] = 0x1C;
        info.extend_from_slice(path);
        data.extend_from_slice(&info);
        assert_eq!(shortcut_target(&data).as_deref(), Some(r"C:\Jeux\jeu.exe"));
        data[0x14] = 2 | 0x20;
        assert_eq!(shortcut_target(&data), None);
        assert_eq!(shortcut_target(b"rien"), None);
    }

    #[test]
    fn duplicates_are_merged_and_emulators_come_first() {
        let app = |name: &str, exe: &str, kind| App {
            name: name.into(),
            exe: exe.into(),
            kind,
            about: "",
        };
        let apps = tidy(
            vec![
                app("VLC", r"C:\VLC\vlc.exe", Kind::Other),
                app("VLC media player", r"c:\vlc\VLC.EXE", Kind::Other),
                app("Cemu", r"D:\Vieux\Cemu.exe", Kind::Emulator),
                app("Cemu", r"D:\Cemu\Cemu.exe", Kind::Emulator),
            ],
            |exe| u64::from(!exe.contains("Vieux")),
        );
        assert_eq!(apps.len(), 2);
        assert_eq!(apps[0].exe, r"D:\Cemu\Cemu.exe");
    }
}
