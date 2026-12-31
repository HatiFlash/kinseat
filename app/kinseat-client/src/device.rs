use crate::recommend::ScreenSpec;
#[derive(Clone)]
pub struct Device {
    pub screen: ScreenSpec,
    /// Fréquence lue auprès du système ; sinon 60 Hz par défaut.
    pub hz_measured: bool,
    /// Vides quand le système ne les donne pas.
    pub cpu: String,
    pub ram: String,
    pub gpu: String,
}

/// « AMD Ryzen 7 5800X 8-Core Processor » → « AMD Ryzen 7 5800X ».
fn short_cpu(name: &str) -> String {
    let name = name.replace("(R)", "").replace("(TM)", "");
    name.split_whitespace()
        .take_while(|word| !word.ends_with("-Core") && *word != "CPU" && *word != "@")
        .filter(|word| *word != "Processor")
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(windows)]
fn text(wide: &[u16]) -> String {
    let end = wide.iter().position(|c| *c == 0).unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..end]).trim().to_owned()
}

/// Processeur, mémoire et carte graphique, lus auprès de Windows.
#[cfg(windows)]
fn hardware() -> (String, String, String) {
    use windows_sys::{
        w,
        Win32::{
            Graphics::Gdi::{EnumDisplayDevicesW, DISPLAY_DEVICEW, DISPLAY_DEVICE_PRIMARY_DEVICE},
            System::{
                Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ},
                SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
            },
        },
    };
    let mut cpu = [0_u16; 128];
    let mut bytes = std::mem::size_of_val(&cpu) as u32;
    // SAFETY: le tampon et sa taille en octets vont ensemble ; les chaînes sont terminées par zéro.
    let read = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0"),
            w!("ProcessorNameString"),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            cpu.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    let cpu = if read == 0 {
        short_cpu(&text(&cpu))
    } else {
        String::new()
    };
    // SAFETY: structure à zéro, taille renseignée comme l'exige l'API.
    let ram = unsafe {
        let mut memory: MEMORYSTATUSEX = std::mem::zeroed();
        memory.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        (GlobalMemoryStatusEx(&mut memory) != 0).then_some(memory.ullTotalPhys)
    };
    let ram = ram.map_or_else(String::new, |bytes| {
        format!("{:.0} Go", bytes as f64 / f64::from(1 << 30))
    });
    let mut gpu = String::new();
    for index in 0..16 {
        // SAFETY: structure à zéro, taille renseignée comme l'exige l'API.
        let mut card: DISPLAY_DEVICEW = unsafe { std::mem::zeroed() };
        card.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
        if unsafe { EnumDisplayDevicesW(std::ptr::null(), index, &mut card, 0) } == 0 {
            break;
        }
        if card.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE != 0 {
            gpu = text(&card.DeviceString);
        }
    }
    (cpu, ram, gpu)
}

#[cfg(not(windows))]
fn hardware() -> (String, String, String) {
    let field = |file: &str, name: &str| {
        let content = std::fs::read_to_string(file).ok()?;
        let line = content.lines().find(|line| line.starts_with(name))?;
        Some(line.split_once(':')?.1.trim().to_owned())
    };
    let cpu = field("/proc/cpuinfo", "model name").unwrap_or_default();
    let ram = field("/proc/meminfo", "MemTotal")
        .and_then(|v| v.split_whitespace().next()?.parse::<f64>().ok())
        .map_or_else(String::new, |kb| format!("{:.0} Go", kb / 1_048_576.0));
    (short_cpu(&cpu), ram, String::new())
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
        let (cpu, ram, gpu) = hardware();
        Self {
            screen,
            hz_measured,
            cpu,
            ram,
            gpu,
        }
    }
    pub fn screen_label(&self) -> String {
        let doubt = if self.hz_measured { "" } else { " environ" };
        format!(
            "{} × {}, {} Hz{doubt}",
            self.screen.width, self.screen.height, self.screen.hz
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn processor_names_are_shortened() {
        for (raw, short) in [
            ("AMD Ryzen 7 5800X 8-Core Processor", "AMD Ryzen 7 5800X"),
            (
                "Intel(R) Core(TM) i9-9900K CPU @ 3.60GHz",
                "Intel Core i9-9900K",
            ),
            (
                "13th Gen Intel(R) Core(TM) i7-13700K",
                "13th Gen Intel Core i7-13700K",
            ),
        ] {
            assert_eq!(short_cpu(raw), short);
        }
    }
}
