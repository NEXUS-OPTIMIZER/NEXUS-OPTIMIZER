//! Administrator rights for single jobs.
//!
//! NEXUS itself runs without them. For a change that needs them it starts its own EXE through UAC with the whole
//! job on the command line, waits, and reads the exit code. The helper accepts only locations that belong to a
//! compiled-in tweak, plus validated DNS addresses, so it can't be used to write anything else. Nothing is passed
//! through files, which another program could swap before the helper reads them.
use super::{
    defs,
    engine::{self, Admin, DnsSystem, Failure, Job},
    system::{System, Windows},
};
use std::net::IpAddr;

const ARG: &str = "--nexus-elevated";
const OK: i32 = 0;
const FAILED_CLEAN: i32 = 21;
const FAILED_DIRTY: i32 = 22;

pub fn to_hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }
pub fn from_hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) || !s.is_ascii() { return None; }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

fn valid_sid(s: &str) -> bool { s.starts_with("S-1-") && s.len() < 190 && s[4..].chars().all(|c| c.is_ascii_digit() || c == '-') }

/// Checks a job against the built-in definitions and carries it out.
pub fn perform(job: &Job, sys: &dyn System, dns: &dyn DnsSystem) -> Result<(), Failure> {
    match job {
        Job::Registry { sid, writes, each } => {
            if !valid_sid(sid) || !writes.iter().all(|w| defs::find(&w.id).is_some_and(|t| t.owns(&w.at))) {
                return Err(Failure::clean("Odrzucono nieznaną zmianę."));
            }
            if !each { return engine::write_all(sys, writes); }
            // a refusal is fine here: NEXUS reads afterwards what is really set
            let mut dirty = Ok(());
            for one in writes.chunk_by(|a, b| a.id == b.id) { if let Err(f) = engine::write_all(sys, one) { if !f.clean { dirty = Err(f); } } }
            dirty
        }
        Job::Dns { guid, from, to } => {
            let usable = |a: IpAddr| !a.is_unspecified() && !a.is_multicast();
            if to.ipv4.len() > 4 || to.ipv6.len() > 4 || !to.ipv4.iter().all(|a| usable((*a).into())) || !to.ipv6.iter().all(|a| usable((*a).into())) {
                return Err(Failure::clean("Nieprawidłowy adres DNS."));
            }
            engine::write_dns(dns, guid, from, to)
        }
    }
}

/// Entry point of the helper process: `Some(exit code)` when this process was started as one.
pub fn run_if_helper() -> Option<i32> {
    let mut args = std::env::args().skip(1);
    if args.next()? != ARG { return None; }
    let job: Option<Job> = args.next().and_then(|h| from_hex(&h)).and_then(|b| serde_json::from_slice(&b).ok());
    let Some(job) = job else { return Some(FAILED_CLEAN) };
    let sys = Windows { user_sid: match &job { Job::Registry { sid, .. } => Some(sid.clone()), Job::Dns { .. } => None } };
    Some(match perform(&job, &sys, &crate::dns::WindowsDns) { Ok(()) => OK, Err(f) if f.clean => FAILED_CLEAN, Err(_) => FAILED_DIRTY })
}

/// Starts the helper through UAC.
pub struct Uac;
impl Admin for Uac {
    fn run(&self, job: &Job) -> Result<(), Failure> {
        let json = serde_json::to_vec(job).map_err(|e| Failure::clean(e.to_string()))?;
        runas(&format!("{ARG} {}", to_hex(&json)))
    }
}

/// The program that does the administrator's part: NEXUS itself. Tests are another EXE, so there (and only there, this
/// isn't compiled into the program) the real one is named by `NEXUS_TEST_EXE`.
fn own_exe() -> std::io::Result<std::path::PathBuf> {
    #[cfg(test)]
    if let Some(p) = std::env::var_os("NEXUS_TEST_EXE") { return Ok(p.into()); }
    std::env::current_exe()
}

/// Starts NEXUS' own EXE as administrator with the given arguments and waits for it.
pub fn runas(params: &str) -> Result<(), Failure> {
    {
        use windows_sys::Win32::{
            Foundation::{CloseHandle, GetLastError, ERROR_CANCELLED},
            System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE},
            UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW},
        };
        let wide = |s: &std::ffi::OsStr| { use std::os::windows::ffi::OsStrExt; s.encode_wide().chain(Some(0)).collect::<Vec<u16>>() };
        let exe = own_exe().map_err(|e| Failure::clean(e.to_string()))?;
        if params.len() > 30_000 { return Err(Failure::clean("Za dużo zmian naraz. Zastosuj je w mniejszych grupach.")); }
        let (exe, params, verb) = (wide(exe.as_os_str()), wide(params.as_ref()), wide("runas".as_ref()));
        let mut code = 0u32;
        // SAFETY: the strings outlive the call, the struct is zero-initialised with its size set, and the process
        // handle returned by SEE_MASK_NOCLOSEPROCESS is checked and closed exactly once.
        unsafe {
            let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
            info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
            info.lpVerb = verb.as_ptr();
            info.lpFile = exe.as_ptr();
            info.lpParameters = params.as_ptr();
            if ShellExecuteExW(&mut info) == 0 {
                return Err(Failure::clean(if GetLastError() == ERROR_CANCELLED { "Nie udzielono zgody administratora." } else { "Nie można uruchomić pomocnika z uprawnieniami administratora." }));
            }
            if info.hProcess.is_null() { return Err(Failure { msg: "Brak odpowiedzi pomocnika.".into(), clean: false }); }
            WaitForSingleObject(info.hProcess, INFINITE);
            let got = GetExitCodeProcess(info.hProcess, &mut code);
            CloseHandle(info.hProcess);
            if got == 0 { return Err(Failure { msg: "Brak odpowiedzi pomocnika.".into(), clean: false }); }
        }
        match code as i32 {
            OK => Ok(()),
            FAILED_CLEAN => Err(Failure::clean("Windows nie przyjął zmiany.")),
            _ => Err(Failure { msg: "Zmiana została przerwana.".into(), clean: false }),
        }
    }
}

/// SID of the account NEXUS runs as, e.g. `S-1-5-21-…`.
pub fn current_sid() -> Option<String> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, LocalFree, HANDLE},
        Security::{Authorization::ConvertSidToStringSidW, GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER},
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };
    // SAFETY: the buffer is u64-aligned and as large as the API is told; the returned string is NUL-terminated and
    // freed once with LocalFree; the token handle is closed once.
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 { return None; }
        let mut buf = [0u64; 32];
        let mut len = 0u32;
        let ok = GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), std::mem::size_of_val(&buf) as u32, &mut len);
        CloseHandle(token);
        if ok == 0 { return None; }
        let user = &*(buf.as_ptr() as *const TOKEN_USER);
        let mut text: *mut u16 = std::ptr::null_mut();
        if ConvertSidToStringSidW(user.User.Sid, &mut text) == 0 { return None; }
        let n = (0..).take_while(|i| *text.add(*i) != 0).count();
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(text, n));
        LocalFree(text.cast());
        Some(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hex_and_sid() {
        assert_eq!(from_hex(&to_hex("zażółć".as_bytes())).unwrap(), "zażółć".as_bytes());
        assert!(from_hex("0").is_none() && from_hex("zz").is_none());
        assert!(valid_sid(&current_sid().unwrap()));
        assert!(!valid_sid("S-1-5-21\\..\\x"));
    }
}
