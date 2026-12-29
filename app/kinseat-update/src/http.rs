//! GET HTTPS borné en taille. Windows : WinHTTP (proxy et certificats du système), sinon `curl`.

#[cfg(windows)]
pub fn get(url: &str, max: usize, progress: &mut dyn FnMut(usize)) -> Result<Vec<u8>, String> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Networking::WinHttp::*;

    struct Handle(*mut core::ffi::c_void);
    impl Handle {
        fn new(raw: *mut core::ffi::c_void) -> Result<Self, String> {
            if raw.is_null() {
                Err(offline())
            } else {
                Ok(Self(raw))
            }
        }
    }
    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe { WinHttpCloseHandle(self.0) };
        }
    }
    fn offline() -> String {
        let code = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
        format!("GitHub est injoignable : vérifiez la connexion Internet (code {code}).")
    }
    fn ok(value: i32) -> Result<(), String> {
        if value == 0 {
            Err(offline())
        } else {
            Ok(())
        }
    }
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain([0]).collect() };

    let (host, path) = url
        .strip_prefix("https://")
        .and_then(|rest| rest.find('/').map(|i| rest.split_at(i)))
        .ok_or("Adresse de mise à jour invalide.")?;
    let agent = wide(concat!("Kinseat/", env!("CARGO_PKG_VERSION")));
    let session = Handle::new(unsafe {
        WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        )
    })?;
    ok(unsafe { WinHttpSetTimeouts(session.0, 15_000, 15_000, 15_000, 30_000) })?;
    let host = wide(host);
    let connect = Handle::new(unsafe { WinHttpConnect(session.0, host.as_ptr(), 443, 0) })?;
    let (verb, path) = (wide("GET"), wide(path));
    let request = Handle::new(unsafe {
        WinHttpOpenRequest(
            connect.0,
            verb.as_ptr(),
            path.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        )
    })?;
    // GitHub redirige vers son serveur de fichiers : suivre, mais jamais vers du HTTP en clair.
    let policy = WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP;
    ok(unsafe {
        WinHttpSetOption(
            request.0,
            WINHTTP_OPTION_REDIRECT_POLICY,
            (&policy as *const u32).cast(),
            4,
        )
    })?;
    ok(unsafe { WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0) })?;
    ok(unsafe { WinHttpReceiveResponse(request.0, null_mut()) })?;
    let (mut status, mut len) = (0u32, 4u32);
    ok(unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut status as *mut u32).cast(),
            &mut len,
            null_mut(),
        )
    })?;
    if status != 200 {
        return Err(refused(status));
    }
    let mut body = Vec::new();
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        let mut read = 0u32;
        ok(unsafe {
            WinHttpReadData(
                request.0,
                chunk.as_mut_ptr().cast(),
                chunk.len() as u32,
                &mut read,
            )
        })?;
        if read == 0 {
            return Ok(body);
        }
        if body.len() + read as usize > max {
            return Err("Fichier plus gros que prévu : téléchargement arrêté.".into());
        }
        body.extend_from_slice(&chunk[..read as usize]);
        progress(body.len());
    }
}

#[cfg(windows)]
fn refused(status: u32) -> String {
    match status {
        // GitHub limite le nombre de requêtes anonymes par adresse.
        403 | 429 => {
            "GitHub limite momentanément les recherches : réessayez dans une heure.".into()
        }
        _ => format!("GitHub a refusé la demande (HTTP {status})."),
    }
}

#[cfg(not(windows))]
pub fn get(url: &str, max: usize, progress: &mut dyn FnMut(usize)) -> Result<Vec<u8>, String> {
    let output = std::process::Command::new("curl")
        .args(["-fsSL", "--proto", "=https", "--max-time", "30"])
        .args(["-A", concat!("Kinseat/", env!("CARGO_PKG_VERSION"))])
        .arg("--max-filesize")
        .arg(max.to_string())
        .arg(url)
        .output()
        .map_err(|_| "Recherche impossible : la commande curl est absente.".to_owned())?;
    if !output.status.success() || output.stdout.len() > max {
        return Err("GitHub est injoignable : vérifiez la connexion Internet.".into());
    }
    progress(output.stdout.len());
    Ok(output.stdout)
}
