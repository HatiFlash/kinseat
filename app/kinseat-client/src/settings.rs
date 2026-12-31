use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub resolution: String,
    pub custom_width: u32,
    pub custom_height: u32,
    pub fps: String,
    pub automatic_bitrate: bool,
    pub bitrate: u32,
    pub codec: String,
    pub decoder: String,
    pub hdr: bool,
    pub yuv444: bool,
    pub vsync: bool,
    pub frame_pacing: bool,
    pub display_mode: String,
    pub stream_menu_shortcut: String,
    pub target_display: String,
    pub audio: String,
    pub mute_host: bool,
    pub play_on_host: bool,
    pub keyboard_capture: String,
    pub remote_mouse: bool,
    pub invert_mouse: bool,
    pub invert_scroll: bool,
    pub swap_gamepad: bool,
    pub multiple_gamepads: bool,
    pub gamepad_mouse: bool,
    pub background_gamepad: bool,
    pub shortcuts: Vec<String>,
    pub osd: bool,
    pub osd_position: String,
    pub immersive: bool,
    pub dashboard: bool,
    /// Empêche la mise en veille de l'écran pendant le flux (Moonlight `--keep-awake`).
    pub keep_awake: bool,
    /// Laisse l'hôte adapter les réglages du jeu au flux (`--game-optimization`).
    pub game_optimization: bool,
    /// Ferme le programme de la place quand on quitte le flux (`--quit-after`).
    pub quit_after: bool,
    pub connection_warnings: bool,
    pub mute_focus: bool,
    pub engine_path: String,
    pub device_name: String,
    pub linked_place: Option<crate::discovery::Place>,
    /// Identifiant de la place liée : la reconnaît si le PC hôte change d'adresse.
    pub linked_uuid: String,
    /// Carte réseau du PC lié, pour l'allumer à distance.
    pub linked_wake: Option<crate::power::Target>,
    pub app_name: String,
    /// Profil du joueur (0.3.8) : pseudo, PIN en hash salé, identifiant d'appareil stable.
    pub pseudo: String,
    pub pin_salt: String,
    pub pin_hash: String,
    pub device_id: String,
    #[serde(default)]
    pub reduced_motion: bool,
    /// Thème sombre, choisi dans la barre du haut.
    #[serde(default)]
    pub dark: bool,
    /// Chercher une nouvelle version à chaque ouverture.
    pub check_updates: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            resolution: "Automatique".into(),
            custom_width: 1920,
            custom_height: 1080,
            fps: "Automatique".into(),
            automatic_bitrate: true,
            bitrate: 40,
            codec: "Automatique".into(),
            decoder: "Automatique".into(),
            hdr: false,
            yuv444: false,
            vsync: true,
            frame_pacing: true,
            display_mode: "Plein écran".into(),
            stream_menu_shortcut: "Alt+K".into(),
            target_display: "Automatique".into(),
            audio: "Stéréo".into(),
            mute_host: false,
            play_on_host: false,
            keyboard_capture: "En plein écran seulement".into(),
            remote_mouse: false,
            invert_mouse: false,
            invert_scroll: false,
            swap_gamepad: false,
            multiple_gamepads: true,
            gamepad_mouse: false,
            background_gamepad: false,
            shortcuts: ["M", "Q", "S", "Z", "X", "D", "V"]
                .map(|k| format!("Ctrl+Alt+Maj+{k}"))
                .to_vec(),
            osd: false,
            osd_position: "Haut droit".into(),
            immersive: false,
            dashboard: false,
            keep_awake: true,
            game_optimization: true,
            quit_after: false,
            connection_warnings: true,
            mute_focus: false,
            engine_path: String::new(),
            device_name: String::new(),
            linked_place: None,
            linked_uuid: String::new(),
            linked_wake: None,
            app_name: "Desktop".into(),
            pseudo: String::new(),
            pin_salt: String::new(),
            pin_hash: String::new(),
            device_id: String::new(),
            reduced_motion: false,
            dark: false,
            check_updates: true,
        }
    }
}
pub fn config_path() -> Option<PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|v| PathBuf::from(v).join(".config")));
    base.map(|v| v.join("kinseat").join("client.json"))
}
impl Settings {
    /// Résumé « résolution · fréquence » : une seule fois « Automatique » quand tout l'est.
    pub fn quality_label(&self) -> String {
        match (self.resolution.as_str(), self.fps.as_str()) {
            ("Automatique", "Automatique") => "Automatique".into(),
            (resolution, "Automatique") => format!("{resolution} · i/s automatiques"),
            (resolution, fps) => format!("{resolution} · {fps} i/s"),
        }
    }

    /// Réglages enregistrés, et un message si le fichier était illisible.
    pub fn load() -> (Self, Option<String>) {
        config_path().map_or_else(Default::default, |path| Self::load_from(&path))
    }
    fn load_from(path: &std::path::Path) -> (Self, Option<String>) {
        let Ok(bytes) = fs::read(path) else {
            return Default::default();
        };
        let mut warning = None;
        let mut settings: Self = serde_json::from_slice(&bytes).unwrap_or_else(|_| {
            // Mis de côté : sinon le prochain enregistrement l'écraserait.
            let kept = path.with_extension("json.illisible");
            warning = Some(match fs::rename(path, &kept) {
                Ok(()) => format!(
                    "Les réglages étaient illisibles et ont été réinitialisés. Copie gardée : {}",
                    kept.display()
                ),
                Err(e) => format!("Les réglages sont illisibles et ont été réinitialisés ({e})."),
            });
            Self::default()
        });
        if settings.stream_menu_shortcut == "Alt+Z" {
            settings.stream_menu_shortcut = "Alt+K".into();
        }
        (settings, warning)
    }
    pub fn save(&self) -> std::io::Result<()> {
        let path = config_path()
            .ok_or_else(|| std::io::Error::other("Dossier de configuration absent"))?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let bytes = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        let tmp = path.with_extension("json.tmp");
        {
            use std::io::Write;
            let mut file = fs::File::create(&tmp)?;
            file.write_all(&bytes)?;
            // Sans cela, une coupure de courant peut laisser un fichier vide.
            file.sync_all()?;
        }
        fs::rename(tmp, path)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn linked_place_retains_session_access() {
        let settings = Settings {
            linked_place: Some(crate::discovery::Place {
                name: "Salon".into(),
                address: "192.0.2.10".into(),
                port: 48100,
                session_access: Some(crate::discovery::SessionAccess {
                    request_id: "request-123".into(),
                    token: "token-0123456789abcdef".into(),
                    address: "192.0.2.11".into(),
                    port: 47960,
                }),
            }),
            ..Settings::default()
        };
        let encoded = serde_json::to_string(&settings).unwrap();
        let restored: Settings = serde_json::from_str(&encoded).unwrap();
        assert_eq!(restored.linked_place, settings.linked_place);
        assert!(!format!("{:?}", restored.linked_place).contains("token-0123456789abcdef"));
        let old = serde_json::json!({"linked_place": {"name": "Salon", "address": "192.0.2.10", "port": 48100}});
        assert!(serde_json::from_value::<Settings>(old)
            .unwrap()
            .linked_place
            .unwrap()
            .session_access
            .is_none());
    }

    #[test]
    fn roundtrip_defaults_and_conflict() {
        let original = Settings::default();
        let encoded = serde_json::to_string(&original).unwrap();
        assert_eq!(
            serde_json::from_str::<Settings>(&encoded).unwrap(),
            original
        );
        assert_eq!(original.resolution, "Automatique");
        assert_eq!(original.quality_label(), "Automatique");
        let mut changed = original;
        changed.shortcuts[1] = changed.shortcuts[0].clone();
    }

    #[test]
    fn unreadable_settings_are_set_aside_not_lost() {
        let dir = std::env::temp_dir().join(format!("kinseat-settings-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("client.json");
        assert!(Settings::load_from(&path).1.is_none(), "premier lancement");
        fs::write(&path, b"{\"pseudo\": \"Ali").unwrap();
        let (settings, warning) = Settings::load_from(&path);
        assert_eq!(settings, Settings::default());
        assert!(warning.is_some());
        assert!(!path.exists());
        assert!(dir.join("client.json.illisible").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn deserializes_without_reduced_motion() {
        let legacy = serde_json::json!({
            "resolution": "1920x1080",
            "pseudo": "Alice"
        });
        let restored: Settings = serde_json::from_value(legacy).unwrap();
        assert!(!restored.reduced_motion);
        assert_eq!(restored.resolution, "1920x1080");
        assert_eq!(restored.pseudo, "Alice");

        let enabled: Settings =
            serde_json::from_value(serde_json::json!({"reduced_motion": true})).unwrap();
        assert!(enabled.reduced_motion);
    }
}
