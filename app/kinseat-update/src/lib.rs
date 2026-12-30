//! Mises à jour de Kinseat depuis les versions publiées sur GitHub, et lancement avec Windows.
//!
//! Le module n'affiche rien : l'Hôte et le Client lisent [`Updater::state`] et appellent
//! [`Updater::check`] / [`Updater::install`]. Rien n'est téléchargé sans clic de l'utilisateur.
pub mod autostart;
mod http;
mod signing;

use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const LATEST: &str = "https://api.github.com/repos/HatiFlash/kinseat/releases/latest";
const DOWNLOADS: &str = "https://github.com/HatiFlash/kinseat/releases/download/";
pub const RELEASES_PAGE: &str = "https://github.com/HatiFlash/kinseat/releases/latest";
const MAX_SETUP: u64 = 400 * 1024 * 1024;
/// Une application laissée ouverte revérifie une fois par jour.
const RECHECK: Duration = Duration::from_secs(24 * 3600);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Product {
    Host,
    Client,
}
impl Product {
    /// Nom exact de l'installateur publié ; `None` quand la plateforme n'en a pas.
    fn setup_name(self, version: &str) -> Option<String> {
        if !cfg!(windows) {
            return None;
        }
        Some(self.windows_setup_name(version, cfg!(target_arch = "aarch64")))
    }
    fn windows_setup_name(self, version: &str, arm64: bool) -> String {
        match self {
            Self::Host => format!("Kinseat-Host-Setup-{version}.exe"),
            Self::Client if arm64 => format!("Kinseat-Client-Setup-{version}-arm64.exe"),
            Self::Client => format!("Kinseat-Client-Setup-{version}.exe"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    /// Installateur à lancer ; absent sur Linux/macOS (on ouvre alors la page de la version).
    setup: Option<Setup>,
}
impl Release {
    pub fn installable(&self) -> bool {
        self.setup.is_some()
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Setup {
    name: String,
    url: String,
    size: u64,
    sums_url: String,
    sig_url: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Downloading {
        version: String,
        percent: u8,
    },
    /// L'installateur est lancé : l'application doit se fermer pour être remplacée.
    Launched,
    Failed(String),
}

fn version(text: &str) -> Option<[u64; 3]> {
    let mut parts = text.strip_prefix('v').unwrap_or(text).split('.');
    let mut next = || {
        parts
            .next()
            .filter(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))?
            .parse()
            .ok()
    };
    let value = [next()?, next()?, next()?];
    parts.next().is_none().then_some(value)
}

/// Lit la réponse de GitHub ; `None` quand la version installée est à jour (ou plus récente).
fn newer(
    bytes: &[u8],
    current: &str,
    setup_name: impl Fn(&str) -> Option<String>,
) -> Result<Option<Release>, String> {
    let invalid = || "Réponse de GitHub incompréhensible.".to_owned();
    let json: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| invalid())?;
    if json["draft"] == true || json["prerelease"] == true {
        return Ok(None);
    }
    let tag = json["tag_name"].as_str().ok_or_else(invalid)?;
    let remote = version(tag).ok_or_else(invalid)?;
    if remote <= version(current).ok_or_else(invalid)? {
        return Ok(None);
    }
    let version = format!("{}.{}.{}", remote[0], remote[1], remote[2]);
    let asset = |name: &str| {
        json["assets"].as_array()?.iter().find_map(|a| {
            let url = a["browser_download_url"].as_str()?;
            (a["name"] == name && url.starts_with(DOWNLOADS))
                .then(|| (url.to_owned(), a["size"].as_u64().unwrap_or(0)))
        })
    };
    let setup = match setup_name(&version) {
        None => None,
        // Version en cours de mise en ligne : ne rien proposer tant que les fichiers manquent.
        Some(name) => {
            let (Some((url, size)), Some((sums_url, _)), Some((sig_url, _))) =
                (asset(&name), asset("SHA256SUMS"), asset("SHA256SUMS.sig"))
            else {
                return Ok(None);
            };
            if size == 0 || size > MAX_SETUP {
                return Err("Taille de l'installateur inattendue.".into());
            }
            Some(Setup {
                name,
                url,
                size,
                sums_url,
                sig_url,
            })
        }
    };
    Ok(Some(Release { version, setup }))
}

/// Empreinte attendue d'un fichier dans `SHA256SUMS` (« empreinte  nom »).
fn expected_hash(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hash, file) = line.trim().split_once(char::is_whitespace)?;
        (file.trim().trim_start_matches('*') == name
            && hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| hash.to_ascii_lowercase())
    })
}

fn download(
    version: &str,
    setup: &Setup,
    progress: &mut dyn FnMut(u8),
) -> Result<(PathBuf, String), String> {
    let sums = http::get(&setup.sums_url, 64 * 1024, &mut |_| {})?;
    let signature = http::get(&setup.sig_url, 1024, &mut |_| {})?;
    if !signing::valid(version, &sums, &signature) {
        return Err(
            "La signature de cette mise à jour n'est pas valable : rien n'a été installé.".into(),
        );
    }
    let expected = expected_hash(&String::from_utf8_lossy(&sums), &setup.name)
        .ok_or("Empreinte de l'installateur absente : rien n'a été téléchargé.")?;
    let mut last = 0;
    let bytes = http::get(&setup.url, setup.size as usize, &mut |done| {
        let percent = (done as u64 * 100 / setup.size).min(100) as u8;
        if percent != last {
            last = percent;
            progress(percent);
        }
    })?;
    if bytes.len() as u64 != setup.size || format!("{:x}", Sha256::digest(&bytes)) != expected {
        return Err("Le fichier reçu ne correspond pas à la version publiée : rien n'a été installé. Réessayez.".into());
    }
    let root = std::env::temp_dir().join("Kinseat-update");
    // Les installateurs des mises à jour précédentes ne servent plus.
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join(format!("{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| format!("Dossier temporaire : {e}"))?;
    let path = dir.join(&setup.name);
    std::fs::write(&path, bytes).map_err(|e| format!("Écriture de l'installateur : {e}"))?;
    Ok((path, expected))
}

/// Relit le fichier en interdisant sa modification, puis lance l'installateur en mode mise à jour.
fn launch(setup: &Path, expected: &str) -> Result<(), String> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 1 /* FILE_SHARE_READ */);
    let mut guard = options
        .open(setup)
        .map_err(|e| format!("Installateur illisible : {e}"))?;
    let mut hash = Sha256::new();
    std::io::copy(&mut guard, &mut hash).map_err(|e| format!("Installateur illisible : {e}"))?;
    if format!("{:x}", hash.finalize()) != expected {
        return Err("Installateur modifié après vérification : rien n'a été lancé.".into());
    }
    std::process::Command::new(setup)
        .arg("--update")
        .spawn()
        .map_err(|e| format!("Lancement de l'installateur impossible : {e}"))?;
    Ok(())
}

/// Ouvre la page des versions dans le navigateur.
pub fn open_releases_page() {
    let program = if cfg!(windows) {
        "explorer.exe"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(program)
        .arg(RELEASES_PAGE)
        .spawn();
}

type Wake = Arc<dyn Fn() + Send + Sync>;

pub struct Updater {
    product: Product,
    current: &'static str,
    state: Arc<Mutex<State>>,
    wake: Wake,
    checked: Option<Instant>,
}
impl Updater {
    /// `wake` redessine l'interface quand l'état change depuis un autre fil.
    pub fn new(
        product: Product,
        current: &'static str,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        Self {
            product,
            current,
            state: Arc::new(Mutex::new(State::Idle)),
            wake: Arc::new(wake),
            checked: None,
        }
    }
    pub fn state(&self) -> State {
        self.state.lock().map_or(State::Idle, |s| s.clone())
    }
    /// Force un état (captures de démonstration).
    pub fn preview(&mut self, version: &str) {
        self.set(State::Available(Release {
            version: version.into(),
            setup: Some(Setup {
                name: String::new(),
                url: String::new(),
                size: 1,
                sums_url: String::new(),
                sig_url: String::new(),
            }),
        }));
    }
    fn set(&self, state: State) {
        if let Ok(mut current) = self.state.lock() {
            *current = state;
        }
    }
    fn busy(&self) -> bool {
        matches!(
            self.state(),
            State::Checking | State::Downloading { .. } | State::Launched
        )
    }
    /// À appeler à chaque image quand la recherche automatique est active : une recherche au
    /// lancement, puis une par jour.
    pub fn auto_check(&mut self) {
        if self.checked.is_none_or(|at| at.elapsed() >= RECHECK) {
            self.check();
        }
    }
    pub fn check(&mut self) {
        if self.busy() {
            return;
        }
        self.checked = Some(Instant::now());
        self.set(State::Checking);
        let (state, wake) = (self.state.clone(), self.wake.clone());
        let (product, current) = (self.product, self.current);
        std::thread::spawn(move || {
            let result = http::get(LATEST, 1024 * 1024, &mut |_| {})
                .and_then(|bytes| newer(&bytes, current, |v| product.setup_name(v)));
            publish(
                &state,
                &wake,
                match result {
                    Ok(Some(release)) => State::Available(release),
                    Ok(None) => State::UpToDate,
                    Err(e) => State::Failed(e),
                },
            );
        });
    }
    /// Télécharge, vérifie et lance l'installateur de la version proposée.
    pub fn install(&mut self) {
        let State::Available(release) = self.state() else {
            return;
        };
        let Some(setup) = release.setup else {
            return;
        };
        let version = release.version;
        self.set(State::Downloading {
            version: version.clone(),
            percent: 0,
        });
        let (state, wake) = (self.state.clone(), self.wake.clone());
        std::thread::spawn(move || {
            let result = download(&version, &setup, &mut |percent| {
                publish(
                    &state,
                    &wake,
                    State::Downloading {
                        version: version.clone(),
                        percent,
                    },
                );
            })
            .and_then(|(path, hash)| launch(&path, &hash));
            let launched = result.is_ok();
            publish(
                &state,
                &wake,
                match result {
                    Ok(()) => State::Launched,
                    Err(e) => State::Failed(e),
                },
            );
            if launched {
                // L'application se ferme d'elle-même ; une fenêtre réduite n'est plus redessinée
                // et bloquerait l'installateur.
                std::thread::sleep(Duration::from_secs(4));
                std::process::exit(0);
            }
        });
    }
}
fn publish(state: &Mutex<State>, wake: &Wake, value: State) {
    if let Ok(mut current) = state.lock() {
        *current = value;
    }
    wake();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, names: &[&str]) -> Vec<u8> {
        let assets: Vec<_> = names
            .iter()
            .map(|n| serde_json::json!({"name": n, "size": 10, "browser_download_url": format!("{DOWNLOADS}{tag}/{n}")}))
            .collect();
        serde_json::to_vec(&serde_json::json!({"tag_name": tag, "draft": false, "prerelease": false, "assets": assets})).unwrap()
    }
    fn host(v: &str) -> Option<String> {
        Some(Product::Host.windows_setup_name(v, false))
    }

    #[test]
    fn only_a_newer_complete_release_is_offered() {
        let names = [
            "Kinseat-Host-Setup-0.3.26.exe",
            "SHA256SUMS",
            "SHA256SUMS.sig",
        ];
        let found = newer(&release("v0.3.26", &names), "0.3.25", host)
            .unwrap()
            .unwrap();
        assert_eq!(found.version, "0.3.26");
        assert!(found.installable());
        // 0.3.9 est plus ancien que 0.3.25 : comparaison par nombre, pas par texte.
        assert!(newer(&release("v0.3.9", &[]), "0.3.25", host)
            .unwrap()
            .is_none());
        assert!(newer(&release("v0.3.25", &names), "0.3.25", host)
            .unwrap()
            .is_none());
        // Fichiers pas encore tous en ligne, ou version pas encore signée.
        for missing in [&names[..1], &names[..2]] {
            assert!(newer(&release("v0.3.26", missing), "0.3.25", host)
                .unwrap()
                .is_none());
        }
        // Sans installateur pour la plateforme, la version est signalée quand même.
        assert!(!newer(&release("v0.3.26", &[]), "0.3.25", |_| None)
            .unwrap()
            .unwrap()
            .installable());
        assert!(newer(b"<html>", "0.3.25", host).is_err());
        assert!(newer(&release("v0.3", &[]), "0.3.25", host).is_err());
    }

    #[test]
    fn files_hosted_elsewhere_are_refused() {
        let json = serde_json::json!({"tag_name": "v0.3.26", "assets": [
            {"name": "Kinseat-Host-Setup-0.3.26.exe", "size": 10, "browser_download_url": "https://example.com/a.exe"},
            {"name": "SHA256SUMS", "size": 10, "browser_download_url": "https://example.com/s"},
            {"name": "SHA256SUMS.sig", "size": 10, "browser_download_url": "https://example.com/g"}]});
        assert!(newer(&serde_json::to_vec(&json).unwrap(), "0.3.25", host)
            .unwrap()
            .is_none());
    }

    #[test]
    fn hash_is_read_for_the_exact_file() {
        let (a, b) = ("a".repeat(64), "B".repeat(64));
        let sums = format!("{a}  Kinseat-Client-Setup-0.3.26-arm64.exe\n{b}  Kinseat-Client-Setup-0.3.26.exe\nabc  court.exe\n");
        let name = Product::Client.windows_setup_name("0.3.26", false);
        assert_eq!(expected_hash(&sums, &name), Some("b".repeat(64)));
        assert_eq!(expected_hash(&sums, "court.exe"), None);
        assert_eq!(expected_hash(&sums, "absent.exe"), None);
    }

    #[test]
    fn a_modified_installer_is_never_launched() {
        let path = std::env::temp_dir().join(format!("kinseat-update-{}.exe", std::process::id()));
        std::fs::write(&path, b"autre chose").unwrap();
        let error = launch(&path, &"0".repeat(64)).unwrap_err();
        assert!(error.contains("modifié"));
        let _ = std::fs::remove_file(path);
    }

    /// Réseau réel : vraie version publiée, téléchargement, signature et empreinte, sans lancement.
    #[test]
    #[ignore]
    fn live_download_of_the_published_release() {
        let bytes = http::get(LATEST, 1024 * 1024, &mut |_| {}).unwrap();
        let found = newer(&bytes, "0.0.1", host).unwrap().unwrap();
        let mut seen = 0;
        let (path, hash) = download(&found.version, found.setup.as_ref().unwrap(), &mut |p| {
            seen = p
        })
        .unwrap();
        println!("LIVE {} {hash} {}", found.version, path.display());
        assert_eq!(seen, 100);
    }
}
