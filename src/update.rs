//! Replacing NEXUS' own EXE with a downloaded one, and opening web pages.
//!
//! Windows lets a running program be renamed, so no script and no second program are needed: the old file steps aside
//! as `nexus-optimizer.previous-*.exe` and the new one takes its name. If anything fails, the old one goes back.
use std::{io::Write, path::{Path, PathBuf}};

/// SHA-256 as lower-case hex, calculated by Windows.
pub fn sha256(data: &[u8]) -> String {
    use windows_sys::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};
    let mut out = [0u8; 32];
    // SAFETY: the pseudo handle needs no closing; both lengths are exact. Files here are far below 4 GB.
    let r = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, std::ptr::null(), 0, data.as_ptr(), data.len() as u32, out.as_mut_ptr(), 32) };
    assert_eq!(r, 0, "BCryptHash");
    crate::tweaks::elevate::to_hex(&out)
}

const PREVIOUS: &str = "nexus-optimizer.previous-";

/// Puts `new` in place of `target` and returns where the old file is now.
pub fn replace(target: &Path, new: &Path, stamp: u128) -> Result<PathBuf, String> {
    let data = std::fs::read(new).map_err(|e| format!("Nie można odczytać pobranego pliku: {e}"))?;
    if data.len() < 1024 || &data[..2] != b"MZ" { return Err("Pobrany plik aktualizacji jest uszkodzony.".into()); }
    let staged = target.with_extension("new");
    let write = || -> std::io::Result<Vec<u8>> {
        let mut f = std::fs::File::create(&staged)?;
        f.write_all(&data)?;
        f.sync_all()?;
        std::fs::read(&staged)
    };
    let clean = |e: String| { let _ = std::fs::remove_file(&staged); e };
    if sha256(&write().map_err(|e| clean(e.to_string()))?) != sha256(&data) { return Err(clean("Suma SHA256 pliku po zapisie się nie zgadza.".into())); }
    let backup = target.with_file_name(format!("{PREVIOUS}{stamp}.exe"));
    std::fs::rename(target, &backup).map_err(|e| clean(format!("Nie można odłożyć poprzedniej wersji: {e}")))?;
    if let Err(e) = std::fs::rename(&staged, target) {
        let back = std::fs::rename(&backup, target);
        return Err(clean(format!("Nie można zapisać nowej wersji: {e}{}", if back.is_ok() { "" } else { ". Poprzednia wersja jest w tym samym folderze." })));
    }
    // one previous version is enough to go back to
    if let Some(dir) = target.parent().and_then(|d| std::fs::read_dir(d).ok()) {
        for f in dir.flatten() { if f.file_name().to_string_lossy().starts_with(PREVIOUS) && f.path() != backup && f.path() != new { let _ = std::fs::remove_file(f.path()); } }
    }
    Ok(backup)
}

const AFTER: &str = "--after";
/// Starts the new version; it waits until this one is gone.
pub fn restart(target: &Path, args: &str) -> Result<(), String> {
    std::process::Command::new(target).args(args.split_whitespace()).args([AFTER, &std::process::id().to_string()]).spawn().map(|_| ()).map_err(|e| e.to_string())
}
/// Waits for the version that started this one, at most half a minute.
pub fn wait_for_previous() {
    use windows_sys::Win32::{Foundation::CloseHandle, System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE}};
    let Some(pid) = std::env::args().skip_while(|a| a != AFTER).nth(1).and_then(|p| p.parse::<u32>().ok()) else { return };
    // SAFETY: the handle is checked and closed once.
    unsafe {
        let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !h.is_null() { WaitForSingleObject(h, 30_000); CloseHandle(h); }
    }
}

/// Opens a web page in the user's browser.
pub fn open_url(url: &str) -> Result<(), std::io::Error> {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    if !url.starts_with("https://") && !url.starts_with("ms-settings:") && !url.starts_with("windowsdefender:") { return Err(std::io::ErrorKind::InvalidInput.into()); }
    let w = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (verb, url) = (w("open"), w(url));
    // SAFETY: NUL-terminated strings that outlive the call. Values above 32 mean success.
    let r = unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), url.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) };
    if r as isize > 32 { Ok(()) } else { Err(std::io::Error::last_os_error()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_checksum() { assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"); }

    #[test]
    fn versions_change_places_and_back() {
        let dir = std::env::temp_dir().join(format!("nexus-update-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = |n: u8| { let mut v = b"MZ".to_vec(); v.resize(4096, n); v };
        let (target, new) = (dir.join("nexus-optimizer.exe"), dir.join("download.exe"));
        std::fs::write(&target, exe(1)).unwrap();
        std::fs::write(&new, exe(2)).unwrap();
        let first = replace(&target, &new, 1).unwrap();
        assert_eq!((std::fs::read(&target).unwrap(), std::fs::read(&first).unwrap()), (exe(2), exe(1)));
        // going back takes the kept file; afterwards only the newest previous version and the source stay
        let second = replace(&target, &first, 2).unwrap();
        assert_eq!((std::fs::read(&target).unwrap(), std::fs::read(&second).unwrap()), (exe(1), exe(2)));
        replace(&target, &new, 3).unwrap();
        assert!(!first.exists() && !second.exists() && !target.with_extension("new").exists());
        // a damaged download changes nothing
        std::fs::write(&new, b"not a program").unwrap();
        assert!(replace(&target, &new, 4).is_err());
        assert_eq!(std::fs::read(&target).unwrap(), exe(2));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The test program itself is running, exactly like NEXUS during an update.
    #[test]
    fn a_running_program_can_step_aside() {
        let dir = std::env::temp_dir().join(format!("nexus-update-run-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (target, new) = (dir.join("nexus-optimizer.exe"), dir.join("new.exe"));
        let system = crate::tweaks::system::system32("ping.exe");
        std::fs::copy(&system, &target).unwrap();
        std::fs::copy(&system, &new).unwrap();
        let mut running = std::process::Command::new(&target).args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        let r = replace(&target, &new, 1);
        running.kill().unwrap();
        running.wait().unwrap();
        assert!(r.is_ok_and(|b| b.exists()) && target.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
