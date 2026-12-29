//! Lancement avec Windows pour l'utilisateur courant (clé `Run`), sans droits administrateur.

/// Commande enregistrée : chemin entre guillemets, puis arguments.
#[cfg_attr(not(windows), allow(dead_code))]
fn command(exe: &std::path::Path, args: &str) -> String {
    format!("\"{}\" {args}", exe.display())
        .trim_end()
        .to_owned()
}

#[cfg(windows)]
mod windows {
    use std::ptr::null_mut;
    use windows_sys::Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
        System::Registry::*,
    };
    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    /// Choix fait dans le Gestionnaire des tâches : premier octet impair = désactivé.
    const APPROVED: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }
    fn read(key: &str, name: &str) -> Option<Vec<u8>> {
        let (key, name) = (wide(key), wide(name));
        let mut size = 0u32;
        let call = |data: *mut core::ffi::c_void, size: &mut u32| unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_ANY,
                null_mut(),
                data,
                size,
            )
        };
        if call(null_mut(), &mut size) != ERROR_SUCCESS {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        (call(data.as_mut_ptr().cast(), &mut size) == ERROR_SUCCESS).then(|| {
            data.truncate(size as usize);
            data
        })
    }
    fn delete(key: &str, name: &str) -> Result<(), String> {
        let (key, name) = (wide(key), wide(name));
        match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) } {
            ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
            code => Err(std::io::Error::from_raw_os_error(code as i32).to_string()),
        }
    }
    pub fn enabled(name: &str) -> bool {
        read(RUN, name).is_some()
            && !read(APPROVED, name).is_some_and(|v| v.first().is_some_and(|b| b & 1 == 1))
    }
    pub fn enable(name: &str, command: &str) -> Result<(), String> {
        // Un ancien refus dans le Gestionnaire des tâches annulerait la demande faite ici.
        delete(APPROVED, name)?;
        let (key, name, data) = (wide(RUN), wide(name), wide(command));
        match unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * 2) as u32,
            )
        } {
            ERROR_SUCCESS => Ok(()),
            code => Err(std::io::Error::from_raw_os_error(code as i32).to_string()),
        }
    }
    pub fn disable(name: &str) -> Result<(), String> {
        delete(RUN, name)?;
        delete(APPROVED, name)
    }
}

pub const AVAILABLE: bool = cfg!(windows);

/// Vrai si l'application se lancera à la prochaine ouverture de session.
pub fn enabled(name: &str) -> bool {
    #[cfg(windows)]
    return windows::enabled(name);
    #[cfg(not(windows))]
    {
        let _ = name;
        false
    }
}

/// Active ou retire le lancement de l'exécutable en cours avec `args`.
pub fn set(name: &str, args: &str, enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        if !enabled {
            return windows::disable(name);
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        windows::enable(name, &command(&exe, args))
    }
    #[cfg(not(windows))]
    {
        let _ = (name, args, enabled);
        Err("Disponible sous Windows uniquement.".into())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_path_is_quoted() {
        let exe = std::path::Path::new("C:/Program Files/Kinseat/kinseat.exe");
        assert_eq!(
            super::command(exe, "--minimized"),
            "\"C:/Program Files/Kinseat/kinseat.exe\" --minimized"
        );
        assert_eq!(
            super::command(exe, ""),
            "\"C:/Program Files/Kinseat/kinseat.exe\""
        );
    }
    #[cfg(windows)]
    #[test]
    fn registry_round_trip() {
        let name = format!("Kinseat-test-{}", std::process::id());
        assert!(!super::enabled(&name));
        super::set(&name, "--minimized", true).unwrap();
        assert!(super::enabled(&name));
        super::set(&name, "", false).unwrap();
        assert!(!super::enabled(&name));
        super::set(&name, "", false).unwrap();
    }
}
