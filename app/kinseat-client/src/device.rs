use crate::recommend::{ratio, ScreenSpec};
#[derive(Clone)]
pub struct Device {
    pub screen: ScreenSpec,
    pub scale: f32,
    /// Fréquence lue auprès du système ; sinon 60 Hz par défaut.
    pub hz_measured: bool,
    pub cpu: String,
    pub ram: String,
    pub gpu: String,
    pub network: String,
}
/// Mode courant de l'écran qui contient ce point (pixels physiques).
#[cfg(windows)]
fn current_mode(point: egui::Pos2) -> Option<ScreenSpec> {
    use windows_sys::Win32::{
        Foundation::POINT,
        Graphics::Gdi::{
            EnumDisplaySettingsW, GetMonitorInfoW, MonitorFromPoint, DEVMODEW,
            ENUM_CURRENT_SETTINGS, MONITORINFO, MONITORINFOEXW, MONITOR_DEFAULTTONEAREST,
        },
    };
    let point = POINT {
        x: point.x as i32,
        y: point.y as i32,
    };
    // SAFETY: les structures sont à zéro, leur taille est renseignée comme l'exige l'API, et le nom
    // d'écran renvoyé par GetMonitorInfoW est terminé par un zéro.
    let mode = unsafe {
        let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFOEXW = std::mem::zeroed();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(monitor, (&raw mut info).cast::<MONITORINFO>()) == 0 {
            return None;
        }
        let mut mode: DEVMODEW = std::mem::zeroed();
        mode.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
        if EnumDisplaySettingsW(info.szDevice.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode) == 0 {
            return None;
        }
        mode
    };
    // 0 et 1 signifient « fréquence par défaut du matériel ».
    (mode.dmDisplayFrequency > 1 && mode.dmPelsWidth > 0 && mode.dmPelsHeight > 0).then_some(
        ScreenSpec {
            width: mode.dmPelsWidth,
            height: mode.dmPelsHeight,
            hz: mode.dmDisplayFrequency,
        },
    )
}
impl Device {
    pub fn detect(ctx: &egui::Context) -> Self {
        let (mut screen, scale) = ctx.input(|i| {
            let info = i.viewport();
            let scale = info.native_pixels_per_point.unwrap_or(i.pixels_per_point());
            let size = info
                .monitor_size
                .filter(|size| size.x > 0.0 && size.y > 0.0 && size.x < 8192.0 && size.y < 8192.0)
                .unwrap_or_else(|| i.screen_rect.size());
            (
                ScreenSpec {
                    width: (size.x * scale).round() as u32,
                    height: (size.y * scale).round() as u32,
                    hz: 60,
                },
                scale,
            )
        });
        #[cfg(windows)]
        let measured = ctx
            .input(|i| i.viewport().outer_rect)
            .and_then(|rect| current_mode(rect.center() * scale));
        #[cfg(not(windows))]
        let measured: Option<ScreenSpec> = None;
        let hz_measured = measured.is_some();
        if let Some(mode) = measured {
            screen = mode;
        }
        #[cfg(target_os = "linux")]
        let (cpu, ram) = {
            let cpu = std::fs::read_to_string("/proc/cpuinfo")
                .ok()
                .and_then(|s| {
                    s.lines().find_map(|l| {
                        l.strip_prefix("model name")
                            .and_then(|v| v.split_once(':'))
                            .map(|(_, v)| v.trim().to_owned())
                    })
                })
                .unwrap_or_else(|| "À détecter".into());
            let ram = std::fs::read_to_string("/proc/meminfo")
                .ok()
                .and_then(|s| {
                    s.lines().find_map(|l| {
                        l.strip_prefix("MemTotal:")
                            .and_then(|v| v.split_whitespace().next())
                            .and_then(|v| v.parse::<u64>().ok())
                    })
                })
                .map(|kb| format!("{} Gio", kb / 1024 / 1024))
                .unwrap_or_else(|| "À détecter".into());
            (cpu, ram)
        };
        #[cfg(not(target_os = "linux"))]
        let (cpu, ram) = (
            std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_else(|_| "À détecter".into()),
            "À détecter".into(),
        );
        Self {
            screen,
            scale,
            hz_measured,
            cpu,
            ram,
            gpu: "Bientôt détecté".into(),
            network: "Bientôt détecté".into(),
        }
    }
    pub fn screen_label(&self) -> String {
        format!(
            "{} × {} · {} · {} Hz{} · échelle {:.0}%",
            self.screen.width,
            self.screen.height,
            ratio(self.screen),
            self.screen.hz,
            if self.hz_measured { "" } else { " estimés" },
            self.scale * 100.0
        )
    }
}
