use kinseat_ipc::{GpuBudget, Health, Library, LighteningReport, LogonTask, Notice, Seat};

pub fn logon_tasks() -> Vec<LogonTask> {
    serde_json::from_value(serde_json::json!([
        {"path":"\\HWiNFO\\", "name":"HWiNFO", "execute":"C:\\Program Files\\HWiNFO64\\HWiNFO64.EXE", "exeName":"HWiNFO64.EXE", "displayName":"HWiNFO", "runAs":"CAMILLE", "kind":"overlay", "restricted":false},
        {"path":"\\", "name":"MSIAfterburner", "execute":"C:\\Program Files (x86)\\MSI Afterburner\\MSIAfterburner.exe", "exeName":"MSIAfterburner.exe", "displayName":"MSI Afterburner", "runAs":"CAMILLE", "kind":"overlay", "restricted":false},
        {"path":"\\", "name":"RTSS", "execute":"C:\\Program Files (x86)\\RivaTuner Statistics Server\\RTSS.exe", "exeName":"RTSS.exe", "displayName":"RivaTuner Statistics Server", "runAs":"CAMILLE", "kind":"overlay", "restricted":false},
        {"path":"\\HWiNFO\\", "name":"Start HWiNFO SharedMemory", "execute":"C:\\Program Files\\HWiNFO64\\HWiNFO64.EXE", "exeName":"HWiNFO64.EXE", "displayName":"HWiNFO SharedMemory", "runAs":"CAMILLE", "kind":"overlay", "restricted":false},
        {"path":"\\IObit\\", "name":"IObit SUM2026Sale", "execute":"C:\\Program Files (x86)\\IObit\\Software Updater\\IObitSoftwareUpdater.exe", "exeName":"IObitSoftwareUpdater.exe", "displayName":"IObit Software Updater", "runAs":"CAMILLE", "kind":"oneTime", "restricted":false},
        {"path":"\\", "name":"Jungle_Leopard_Display", "execute":"C:\\Program Files\\Jungle Leopard\\Display.exe", "exeName":"Display.exe", "displayName":"Jungle Leopard Display", "runAs":"CAMILLE", "kind":"other", "restricted":false}
    ])).expect("tâches fictives")
}

pub fn budget() -> GpuBudget {
    budget_with_reserve(2048)
}
pub fn budget_with_reserve(reserve: u64) -> GpuBudget {
    serde_json::from_value(serde_json::json!({"gpuName":"RTX 3080 · démonstration","totalMb":10240,"hostReserveMb":reserve,"usableMb":10240_u64.saturating_sub(reserve),"allocatedMb":6144,"freeMb":10240_u64.saturating_sub(reserve).saturating_sub(6144),"seats":[]})).expect("budget fictif")
}
pub fn lightening_report() -> LighteningReport {
    serde_json::from_value(serde_json::json!({"settings":{"emptyDesktop":true,"blockStartupApps":true,"blockVendorUtilities":true,"closeWindhawkTray":true},"stoppedProcesses":[{"name":"iCUE.exe","category":"utilitaire constructeur","at":"2026-11-18T18:05:00Z"}],"blockedStartupEntries":["Utilitaire constructeur"]})).expect("rapport fictif")
}
/// Catalogue de démonstration ; `KINSEAT_DEMO_LIBRARY` : « vide » ou « plein ».
pub fn library() -> Library {
    let mode = std::env::var("KINSEAT_DEMO_LIBRARY").unwrap_or_default();
    let full = mode == "plein";
    let games: Vec<serde_json::Value> = [
        ("252950", "Rocket League", vec!["Camille", "Yanis", "Léa"]),
        ("1426210", "It Takes Two", vec!["Camille", "Léa"]),
        ("413150", "Stardew Valley", vec!["Camille", "Léa"]),
        ("620", "Portal 2", vec!["Camille", "Yanis"]),
        ("367520", "Hollow Knight", vec!["Camille"]),
        ("1145360", "Hades", vec!["Camille", "Yanis"]),
        ("105600", "Terraria", vec!["Yanis"]),
        ("268910", "Cuphead", vec![]),
        ("322330", "Don't Starve Together", vec!["Camille"]),
        ("1172470", "Apex Legends", vec![]),
        ("588650", "Dead Cells", vec!["Camille"]),
        ("646570", "Slay the Spire", vec![]),
        ("504230", "Celeste", vec!["Camille"]),
        ("814380", "Sekiro: Shadows Die Twice", vec![]),
        ("1091500", "Cyberpunk 2077", vec!["Camille"]),
        ("294100", "RimWorld", vec![]),
        ("427520", "Factorio", vec!["Camille"]),
        ("1794680", "Vampire Survivors", vec!["Camille"]),
        ("739630", "Phasmophobia", vec![]),
        ("945360", "Among Us", vec!["Camille"]),
        ("381210", "Dead by Daylight", vec![]),
        ("548430", "Deep Rock Galactic", vec!["Camille"]),
        ("892970", "Valheim", vec![]),
        ("526870", "Satisfactory", vec!["Camille"]),
    ]
    .into_iter()
    .take(match mode.as_str() {
        "vide" => 0,
        "plein" => 24,
        _ => 8,
    })
    .map(|(id, name, players)| {
        serde_json::json!({
            "id": format!("steam:{id}"), "name": name, "source": "steam",
            "installPath": format!("C:\\Jeux\\Steam\\{name}"),
            "launchUri": format!("steam://rungameid/{id}"),
            "assignedTo": players,
            "access": if full && id == "945360" { serde_json::json!({"Camille":"denied"}) } else { serde_json::json!({}) }
        })
    })
    .collect();
    serde_json::from_value(serde_json::json!({"scannedAt":"2026-11-18T18:00:00Z","games":games}))
        .expect("bibliothèque fictive")
}

/// `KINSEAT_DEMO_APPS=reel` : les vraies applications de ce PC, pour juger l'affichage.
pub fn real_apps() -> bool {
    std::env::var("KINSEAT_DEMO_APPS").is_ok_and(|v| v == "reel")
}

pub fn apps() -> Vec<crate::apps::App> {
    if std::env::var("KINSEAT_DEMO_LIBRARY").is_ok_and(|v| v == "vide") {
        return Vec::new();
    }
    [
        r"C:\Emulateurs\Ryujinx\Ryujinx.exe",
        r"C:\Emulateurs\Cemu\Cemu.exe",
        r"C:\Emulateurs\Dolphin\Dolphin.exe",
        r"C:\Emulateurs\PCSX2\pcsx2-qt.exe",
        r"C:\Program Files\Mozilla Firefox\firefox.exe",
        r"C:\Program Files\LibreOffice\program\swriter.exe",
        r"C:\Program Files\VideoLAN\VLC\vlc.exe",
    ]
    .into_iter()
    .filter_map(|exe| {
        let (name, kind, about) = crate::apps::known(exe)?;
        Some(crate::apps::App {
            name: name.into(),
            exe: exe.into(),
            kind,
            about,
        })
    })
    .collect()
}

pub fn notices() -> Vec<Notice> {
    serde_json::from_value(serde_json::json!([
        {"id":"demo-active","seatId":"2","accountName":"Yanis","message":"La session va se terminer. Pense à sauvegarder ta partie.","minutes":10,"createdAtUtc":"2026-11-13T18:10:00Z","deadlineUtc":"2026-11-13T18:20:00Z","remainingSeconds":252,"phase":"Displayed"},
        {"id":"demo-closed","seatId":"3","accountName":"Léa","message":"La session va se terminer.","minutes":5,"createdAtUtc":"2026-11-13T17:00:00Z","deadlineUtc":"2026-11-13T17:05:00Z","remainingSeconds":0,"phase":"Closed"}
    ])).expect("fixture préavis")
}

pub fn data() -> (Health, Vec<Seat>) {
    let health = serde_json::from_value(serde_json::json!({
        "activeSeats":3,"maxSeats":4,
        "health":{"status":"Warning","score":85,"issues":["CPU high: 78%"]},
        "windowsBuild":"Windows 11 · 26100","rdpWrapperActive":true,
        "gpu":{"name":"NVIDIA GeForce RTX 3080","utilizationPercent":62,"vramTotalMb":10240,"vramUsedMb":6300,"encoderUtilizationPercent":38,"activeEncoderSessions":2},
        "cpu":{"name":"AMD Ryzen 7 5800X","utilizationPercent":78,"logicalCores":16},
        "network":{"primaryAdapter":"Ethernet","bytesReceivedPerSec":3200000,"bytesSentPerSec":14800000},
        "disks":[{"name":"C:","label":"Système","totalMb":1024000,"freeMb":348000,"usedPercent":66}],
        "systemMemoryMb":32768,"availableMemoryMb":14336,
        "topProcesses":[{"pid":42,"name":"Jeu","cpuPercent":25.0,"memoryMb":2600,"networkConnections":3}]
    })).expect("fixture santé");
    let seats = serde_json::from_value(serde_json::json!([
        {"id":"1","accountName":"Camille","sessionId":3,"status":"Streaming","width":1920,"height":1080,"fps":60,"portBase":48100,"launchApp":"Rocket League","createdAt":"2026-11-13T18:00:00Z","playerCanStart":true,"autoStart":true,"viGEmControllerIndex":0,"graphicsProfile":"Balanced","vramBudgetMb":3072,"vramUsedMb":2048,"lightening":{"emptyDesktop":true,"blockStartupApps":true,"blockVendorUtilities":true,"closeWindhawkTray":true}},
        {"id":"2","accountName":"Yanis","sessionId":4,"status":"Streaming","width":2560,"height":1440,"fps":60,"portBase":48130,"launchApp":"Minecraft","createdAt":"2026-11-13T18:10:00Z","playerCanStart":true,"autoStart":true,"viGEmControllerIndex":1,"graphicsProfile":"Quality","vramBudgetMb":4096,"vramUsedMb":3200},
        {"id":"3","accountName":"Léa","sessionId":5,"status":"Ready","width":1920,"height":1080,"fps":60,"portBase":48160,"createdAt":"2026-11-13T18:15:00Z","playerCanStart":true,"autoStart":false,"graphicsProfile":"Economy","vramBudgetMb":2048}
    ])).expect("fixture sièges");
    (health, seats)
}

pub fn load_history() -> ([f32; 30], [f32; 30], [f32; 30]) {
    let cpu = [
        61.0, 63.0, 64.0, 66.0, 65.0, 68.0, 70.0, 69.0, 71.0, 73.0, 72.0, 70.0, 74.0, 76.0, 75.0,
        73.0, 74.0, 77.0, 79.0, 78.0, 76.0, 75.0, 77.0, 80.0, 81.0, 79.0, 77.0, 76.0, 77.0, 78.0,
    ];
    let gpu = [
        48.0, 50.0, 51.0, 53.0, 52.0, 54.0, 56.0, 55.0, 57.0, 59.0, 58.0, 60.0, 61.0, 59.0, 58.0,
        60.0, 62.0, 63.0, 61.0, 60.0, 62.0, 64.0, 65.0, 63.0, 62.0, 61.0, 63.0, 64.0, 63.0, 62.0,
    ];
    let encoder = [
        28.0, 29.0, 30.0, 31.0, 30.0, 32.0, 33.0, 34.0, 33.0, 35.0, 36.0, 35.0, 34.0, 36.0, 37.0,
        38.0, 37.0, 36.0, 38.0, 39.0, 40.0, 39.0, 38.0, 37.0, 39.0, 40.0, 39.0, 38.0, 37.0, 38.0,
    ];
    (cpu, gpu, encoder)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_load_history_has_30_points_in_range() {
        let (cpu, gpu, encoder) = load_history();
        for series in [&cpu, &gpu, &encoder] {
            assert_eq!(series.len(), 30);
            assert!(series.iter().all(|v| (0.0..=100.0).contains(v)));
        }
    }

    #[test]
    fn capture_logon_tasks_are_six_distinct_entries() {
        let tasks = logon_tasks();
        assert_eq!(
            tasks.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
            [
                "HWiNFO",
                "MSIAfterburner",
                "RTSS",
                "Start HWiNFO SharedMemory",
                "IObit SUM2026Sale",
                "Jungle_Leopard_Display"
            ]
        );
        assert!(tasks
            .iter()
            .all(|t| !t.restricted && t.display_name.is_some()));
    }
}
