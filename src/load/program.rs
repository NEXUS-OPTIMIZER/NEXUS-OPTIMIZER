//! Whose program it is: signed by a known maker, a part of Windows, or something nobody signed.
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Who { Windows, Signed(String), Unsigned, /** The file is gone, or Windows doesn't say where it is. */ Unknown }

/// Why a program deserves a second look even before its load does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Odd { /** Named like a part of Windows, but lies elsewhere. */ Name, /** A part of Windows that normally has nothing to do for long. */ Job, /** Nobody signed it, and it lies where any program may write. */ Place }

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Program { pub path: String, pub who: Who }

const WINDOWS_ONLY: [&str; 20] = ["svchost.exe", "explorer.exe", "conhost.exe", "dwm.exe", "csrss.exe", "lsass.exe", "services.exe", "winlogon.exe", "wininit.exe", "smss.exe", "taskhostw.exe", "runtimebroker.exe", "searchindexer.exe", "spoolsv.exe", "sihost.exe", "ctfmon.exe", "dllhost.exe", "rundll32.exe", "fontdrvhost.exe", "audiodg.exe"];
const LITTLE_TO_DO: [&str; 15] = ["wscript.exe", "cscript.exe", "mshta.exe", "regsvr32.exe", "explorer.exe", "conhost.exe", "notepad.exe", "cmd.exe", "dialer.exe", "attrib.exe", "addinprocess.exe", "regasm.exe", "regsvcs.exe", "installutil.exe", "vbc.exe"];

pub fn name_of(path: &str) -> &str { path.rsplit('\\').next().unwrap_or(path) }

/// The Windows folder, lower case, with a backslash at the end.
fn windows_dir() -> String { crate::tweaks::system::system32("").parent().map_or_else(String::new, |p| p.to_string_lossy().trim_end_matches('\\').to_lowercase() + "\\") }

impl Program {
    /// Reads the signature, which takes a while for big files.
    pub fn look(path: &str) -> Program {
        let p = Path::new(path);
        let who = if !p.is_absolute() || !p.is_file() { if path.contains('\\') { Who::Unknown } else { Who::Windows } }
            else {
                let signer = embedded(path);
                let home = path.to_lowercase().starts_with(&windows_dir());
                match signer {
                    Some(s) if home && s.starts_with("Microsoft") => Who::Windows,
                    Some(s) => Who::Signed(s),
                    // most of Windows is signed in catalogs and not in the files themselves
                    None if in_catalog(p) => Who::Windows,
                    None => Who::Unsigned,
                }
            };
        Program { path: path.into(), who }
    }
    pub fn name(&self) -> &str { name_of(&self.path) }
    pub fn odd(&self) -> Option<Odd> { odd(&self.path, &self.who, &windows_dir()) }
    /// What a part of Windows does when it works for long, in Polish and English.
    pub fn job(&self) -> Option<(&'static str, &'static str)> {
        if matches!(self.who, Who::Unsigned) { return None; }
        Some(match self.name().to_lowercase().as_str() {
            "msmpeng.exe" | "mpdefendercoreservice.exe" => ("Skan antywirusa Windows", "Windows antivirus scan"),
            "tiworker.exe" | "trustedinstaller.exe" | "mousocoreworker.exe" | "wuauclt.exe" => ("Instalowanie aktualizacji Windows", "Installing Windows updates"),
            "searchindexer.exe" | "searchprotocolhost.exe" | "searchfilterhost.exe" => ("Spis plików do wyszukiwarki Windows", "File index for Windows search"),
            "compattelrunner.exe" => ("Telemetria Windows", "Windows telemetry"),
            "mscorsvw.exe" | "ngentask.exe" | "ngen.exe" => ("Windows przygotowuje programy .NET", "Windows prepares .NET programs"),
            "defrag.exe" | "dfrgui.exe" => ("Optymalizacja dysku", "Disk optimization"),
            "svchost.exe" if matches!(self.who, Who::Windows) => ("Usługi Windows", "Windows services"),
            "system" => ("Windows i sterowniki", "Windows and drivers"),
            "dwm.exe" if matches!(self.who, Who::Windows) => ("Rysowanie okien", "Drawing windows"),
            _ => return None,
        })
    }
}

fn odd(path: &str, who: &Who, windows: &str) -> Option<Odd> {
    let low = path.to_lowercase();
    if !low.contains('\\') { return None; }
    let (name, home) = (name_of(&low), low.starts_with(windows));
    if WINDOWS_ONLY.contains(&name) && !home { return Some(Odd::Name); }
    if home && LITTLE_TO_DO.contains(&name) { return Some(Odd::Job); }
    let open = ["\\appdata\\", "\\temp\\", "\\programdata\\", "\\users\\public\\", "\\downloads\\", "\\$recycle.bin\\"].iter().any(|d| low.contains(d)) || home;
    (*who == Who::Unsigned && open).then_some(Odd::Place)
}

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }

/// Who signed the file itself, if the signature is valid. Nothing is downloaded for it.
fn embedded(path: &str) -> Option<String> {
    use windows_sys::Win32::Security::{Cryptography::{CertGetNameStringW, CERT_NAME_SIMPLE_DISPLAY_TYPE}, WinTrust::*};
    let path = wide(path);
    // SAFETY: the structures have their sizes set and outlive both calls; the second call frees what the first one
    // kept, and the certificate is read in between.
    unsafe {
        let mut file: WINTRUST_FILE_INFO = std::mem::zeroed();
        file.cbStruct = size_of::<WINTRUST_FILE_INFO>() as u32;
        file.pcwszFilePath = path.as_ptr();
        let mut data: WINTRUST_DATA = std::mem::zeroed();
        data.cbStruct = size_of::<WINTRUST_DATA>() as u32;
        data.dwUIChoice = WTD_UI_NONE;
        data.fdwRevocationChecks = WTD_REVOKE_NONE;
        data.dwUnionChoice = WTD_CHOICE_FILE;
        data.Anonymous.pFile = &mut file;
        data.dwStateAction = WTD_STATEACTION_VERIFY;
        data.dwProvFlags = WTD_CACHE_ONLY_URL_RETRIEVAL | WTD_REVOCATION_CHECK_NONE;
        let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
        let ok = WinVerifyTrust(std::ptr::null_mut(), &mut action, (&mut data as *mut WINTRUST_DATA).cast()) == 0;
        let signer = || {
            let p = WTHelperProvDataFromStateData(data.hWVTStateData);
            let s = (!p.is_null()).then(|| WTHelperGetProvSignerFromChain(p, 0, 0, 0)).filter(|s| !s.is_null())?;
            let c = WTHelperGetProvCertFromChain(s, 0);
            if c.is_null() || (*c).pCert.is_null() { return None; }
            let mut buf = [0u16; 256];
            let n = CertGetNameStringW((*c).pCert, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, std::ptr::null(), buf.as_mut_ptr(), buf.len() as u32) as usize;
            (n > 1).then(|| String::from_utf16_lossy(&buf[..n - 1]))
        };
        let name = if ok { Some(signer().unwrap_or_else(|| "?".into())) } else { None };
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(std::ptr::null_mut(), &mut action, (&mut data as *mut WINTRUST_DATA).cast());
        name
    }
}

/// Is the file in one of the signed lists that Windows keeps of its own files?
fn in_catalog(path: &Path) -> bool {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Security::Cryptography::Catalog::*;
    let Ok(file) = std::fs::File::open(path) else { return false };
    ["SHA256", "SHA1"].iter().any(|algorithm| {
        let algorithm = wide(algorithm);
        // SAFETY: every handle is released once; the hash length comes from the call that fills the buffer.
        unsafe {
            let mut admin = 0;
            if CryptCATAdminAcquireContext2(&mut admin, std::ptr::null(), algorithm.as_ptr(), std::ptr::null(), 0) == 0 { return false; }
            let (mut hash, mut len) = ([0u8; 64], 64);
            let mut found = false;
            if CryptCATAdminCalcHashFromFileHandle2(admin, file.as_raw_handle(), &mut len, hash.as_mut_ptr(), 0) != 0 {
                let c = CryptCATAdminEnumCatalogFromHash(admin, hash.as_ptr(), len, 0, std::ptr::null_mut());
                if c != 0 { found = true; CryptCATAdminReleaseCatalogContext(admin, c, 0); }
            }
            CryptCATAdminReleaseContext(admin, 0);
            found
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signatures_are_read() {
        let system = |n: &str| Program::look(&crate::tweaks::system::system32(n).to_string_lossy()).who;
        // one file signed in a catalog and one in itself
        assert_eq!((system("ping.exe"), system("services.exe")), (Who::Windows, Who::Windows));
        // this test program itself isn't signed, and a copy of a signed file with one byte more is no longer valid
        let me = std::env::current_exe().unwrap();
        assert_eq!(Program::look(&me.to_string_lossy()).who, Who::Unsigned);
        assert_eq!(Program::look("C:\\no\\such\\file.exe").who, Who::Unknown);
        assert_eq!(Program::look("System").who, Who::Windows);
        let changed = std::env::temp_dir().join(format!("nexus-signature-{}.exe", std::process::id()));
        let mut bytes = std::fs::read(crate::tweaks::system::system32("services.exe")).unwrap();
        bytes.push(0);
        std::fs::write(&changed, bytes).unwrap();
        let who = Program::look(&changed.to_string_lossy()).who;
        std::fs::remove_file(&changed).unwrap();
        assert_eq!(who, Who::Unsigned);
    }
    #[test]
    fn strange_places_and_names_are_noticed() {
        let w = "c:\\windows\\";
        let signed = Who::Signed("Valve Corp.".into());
        assert_eq!(odd("C:\\Users\\a\\AppData\\Roaming\\svchost.exe", &signed, w), Some(Odd::Name));
        assert_eq!(odd("C:\\Windows\\System32\\svchost.exe", &Who::Windows, w), None);
        assert_eq!(odd("C:\\Windows\\explorer.exe", &Who::Windows, w), Some(Odd::Job));
        assert_eq!(odd("C:\\Users\\a\\AppData\\Local\\x\\helper.exe", &Who::Unsigned, w), Some(Odd::Place));
        assert_eq!(odd("C:\\Windows\\Fonts\\helper.exe", &Who::Unsigned, w), Some(Odd::Place));
        // unsigned games and tools are common and mean nothing by themselves
        assert_eq!(odd("D:\\Games\\game.exe", &Who::Unsigned, w), None);
        assert_eq!(odd("C:\\Program Files\\Steam\\steam.exe", &signed, w), None);
        assert_eq!(odd("System", &Who::Windows, w), None);
    }
}
