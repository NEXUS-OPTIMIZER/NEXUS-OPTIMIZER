//! Access to the values a tweak touches. `System` is a trait so the engine can be tested without a registry.
use super::defs::{Hive, Location, RegValue};
use std::io::ErrorKind;
use winreg::{enums::*, RegKey};

pub trait System {
    fn read_raw(&self, hive: Hive, key: &str, name: &str) -> Result<RegValue, String>;
    fn write_raw(&self, hive: Hive, key: &str, name: &str, v: &RegValue) -> Result<(), String>;
    fn hibernation(&self) -> Result<bool, String>;
    fn set_hibernation(&self, on: bool) -> Result<(), String>;

    fn read(&self, at: &Location) -> Result<RegValue, String> {
        // asked from Windows itself: the registry value is missing on many PCs
        if at.via.is_some() { return Ok(RegValue::Dword { value: self.hibernation()? as u32 }); }
        let raw = self.read_raw(at.hive, &at.key, &at.name)?;
        let Some(flag) = &at.flag else { return Ok(raw) };
        match raw {
            RegValue::Absent => Ok(RegValue::Absent),
            RegValue::String { value } => Ok(flag_get(&value, flag).map_or(RegValue::Absent, |value| RegValue::String { value })),
            _ => Err(format!("Nieoczekiwany typ wartości: {}", at.show())),
        }
    }

    fn write(&self, at: &Location, v: &RegValue) -> Result<(), String> {
        if at.via.is_some() { return self.set_hibernation(!matches!(v, RegValue::Dword { value: 0 } | RegValue::Absent)); }
        let Some(flag) = &at.flag else { return self.write_raw(at.hive, &at.key, &at.name, v) };
        let old = match self.read_raw(at.hive, &at.key, &at.name)? {
            RegValue::Absent => String::new(),
            RegValue::String { value } => value,
            _ => return Err(format!("Nieoczekiwany typ wartości: {}", at.show())),
        };
        let new = flag_set(&old, flag, match v { RegValue::String { value } => Some(value), _ => None });
        let out = if new.is_empty() { RegValue::Absent } else { RegValue::String { value: new } };
        self.write_raw(at.hive, &at.key, &at.name, &out)
    }
}

fn flag_get(s: &str, flag: &str) -> Option<String> {
    s.split(';').find_map(|p| p.split_once('=').filter(|(k, _)| *k == flag).map(|(_, v)| v.to_string()))
}
fn flag_set(s: &str, flag: &str, v: Option<&String>) -> String {
    let mut items: Vec<String> = s.split(';').filter(|p| !p.is_empty() && p.split_once('=').is_none_or(|(k, _)| k != flag)).map(str::to_string).collect();
    if let Some(v) = v { items.push(format!("{flag}={v}")); }
    items.into_iter().map(|i| i + ";").collect()
}

/// The real registry. `user_sid`: the elevated helper may run as a different account, so it addresses the
/// original user's hive explicitly instead of using its own HKCU.
#[derive(Default)]
pub struct Windows { pub user_sid: Option<String> }

impl Windows {
    fn path(&self, hive: Hive, key: &str) -> (RegKey, String) {
        match (hive, &self.user_sid) {
            (Hive::Hklm, _) => (RegKey::predef(HKEY_LOCAL_MACHINE), key.to_string()),
            (Hive::Hkcu, None) => (RegKey::predef(HKEY_CURRENT_USER), key.to_string()),
            (Hive::Hkcu, Some(sid)) => (RegKey::predef(HKEY_USERS), format!("{sid}\\{key}")),
        }
    }
}

impl System for Windows {
    fn read_raw(&self, hive: Hive, key: &str, name: &str) -> Result<RegValue, String> {
        let (root, path) = self.path(hive, key);
        let err = |e: std::io::Error| format!("Nie można odczytać {}\\{key}\\{name}: {e}", hive.label());
        let k = match root.open_subkey_with_flags(&path, KEY_READ | KEY_WOW64_64KEY) {
            Ok(k) => k,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(RegValue::Absent),
            Err(e) => return Err(err(e)),
        };
        let raw = match k.get_raw_value(name) {
            Ok(r) => r,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(RegValue::Absent),
            Err(e) => return Err(err(e)),
        };
        Ok(match raw.vtype {
            REG_DWORD if raw.bytes.len() == 4 => RegValue::Dword { value: u32::from_le_bytes([raw.bytes[0], raw.bytes[1], raw.bytes[2], raw.bytes[3]]) },
            REG_SZ => RegValue::String { value: k.get_value(name).map_err(err)? },
            t => RegValue::Raw { reg_type: t as u32, hex: super::elevate::to_hex(&raw.bytes) },
        })
    }

    fn write_raw(&self, hive: Hive, key: &str, name: &str, v: &RegValue) -> Result<(), String> {
        let (root, path) = self.path(hive, key);
        let err = |e: std::io::Error| format!("Nie można zapisać {}\\{key}\\{name}: {e}", hive.label());
        if *v == RegValue::Absent {
            let k = match root.open_subkey_with_flags(&path, KEY_SET_VALUE | KEY_WOW64_64KEY) {
                Ok(k) => k,
                Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
                Err(e) => return Err(err(e)),
            };
            let r = match k.delete_value(name) { Err(e) if e.kind() != ErrorKind::NotFound => Err(err(e)), _ => Ok(()) };
            // an empty class key still overrides the one of Windows, so it goes away with its value
            if name.is_empty() && key.starts_with("Software\\Classes\\CLSID\\{") {
                let mut at = path.as_str();
                for _ in 0..2 {
                    let empty = root.open_subkey_with_flags(at, KEY_READ | KEY_WOW64_64KEY).is_ok_and(|k| k.enum_values().next().is_none() && k.enum_keys().next().is_none());
                    if !empty || root.delete_subkey_with_flags(at, KEY_WOW64_64KEY).is_err() { break; }
                    at = at.rsplit_once('\\').map_or(at, |(a, _)| a);
                }
            }
            return r;
        }
        let (k, _) = root.create_subkey_with_flags(&path, KEY_SET_VALUE | KEY_WOW64_64KEY).map_err(err)?;
        match v {
            RegValue::Absent => Ok(()),
            RegValue::Dword { value } => k.set_value(name, value),
            RegValue::String { value } => k.set_value(name, value),
            RegValue::Raw { reg_type, hex } => {
                let bytes = super::elevate::from_hex(hex).ok_or("Uszkodzona kopia wartości")?;
                let vtype = [REG_NONE, REG_EXPAND_SZ, REG_BINARY, REG_DWORD, REG_MULTI_SZ, REG_QWORD].into_iter().find(|t| t.clone() as u32 == *reg_type).ok_or("Nieobsługiwany typ wartości rejestru")?;
                k.set_raw_value(name, &winreg::RegValue { bytes, vtype })
            }
        }
        .map_err(err)
    }

    fn hibernation(&self) -> Result<bool, String> {
        // SAFETY: the struct is plain data filled in by the call.
        unsafe {
            let mut c: windows_sys::Win32::System::Power::SYSTEM_POWER_CAPABILITIES = std::mem::zeroed();
            if windows_sys::Win32::System::Power::GetPwrCapabilities(&mut c) == 0 { return Err("Nie można odczytać stanu hibernacji.".into()); }
            Ok(c.HiberFilePresent != 0)
        }
    }

    fn set_hibernation(&self, on: bool) -> Result<(), String> {
        let out = crate::hidden_command(system32("powercfg.exe")).args(["/hibernate", if on { "on" } else { "off" }]).output().map_err(|e| e.to_string())?;
        if out.status.success() { Ok(()) } else { Err("powercfg nie zmienił ustawienia hibernacji".into()) }
    }
}

/// Full path inside System32, taken from the system and not from an environment variable the user could change.
pub fn system32(exe: &str) -> std::path::PathBuf {
    let mut buf = [0u16; 260];
    // SAFETY: the buffer and its length match; the call writes at most that many UTF-16 units.
    let n = unsafe { windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    std::path::PathBuf::from(String::from_utf16_lossy(&buf[..n.min(buf.len())])).join(exe)
}

pub fn os_build() -> u32 {
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion")
        .and_then(|k| k.get_value::<String, _>("CurrentBuildNumber"))
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn flags_keep_their_neighbours() {
        let s = "VRROptimizeEnable=0;AutoHDREnable=1;";
        assert_eq!(flag_get(s, "AutoHDREnable").as_deref(), Some("1"));
        assert_eq!(flag_set(s, "VRROptimizeEnable", Some(&"1".into())), "AutoHDREnable=1;VRROptimizeEnable=1;");
        assert_eq!(flag_set("VRROptimizeEnable=1;", "VRROptimizeEnable", None), "");
    }
    /// Round trip through the real registry, inside a throw-away key.
    #[test]
    fn empty_class_keys_go_away() {
        let key = format!("Software\\Classes\\CLSID\\{{nexus-test-{}}}\\InprocServer32", std::process::id());
        let w = Windows::default();
        w.write_raw(Hive::Hkcu, &key, "", &RegValue::String { value: String::new() }).unwrap();
        assert_eq!(w.read_raw(Hive::Hkcu, &key, "").unwrap(), RegValue::String { value: String::new() });
        w.write_raw(Hive::Hkcu, &key, "", &RegValue::Absent).unwrap();
        assert!(RegKey::predef(HKEY_CURRENT_USER).open_subkey(key.rsplit_once('\\').unwrap().0).is_err());
    }

    #[test]
    fn real_registry_round_trip() {
        let key = format!("Software\\NEXUS-OPTIMIZER-Test-{}", std::process::id());
        let w = Windows::default();
        for v in [RegValue::Dword { value: u32::MAX }, RegValue::String { value: "zażółć".into() }, RegValue::Raw { reg_type: 3, hex: "00ff10".into() }] {
            assert_eq!(w.read_raw(Hive::Hkcu, &key, "x").unwrap(), RegValue::Absent);
            w.write_raw(Hive::Hkcu, &key, "x", &v).unwrap();
            assert_eq!(w.read_raw(Hive::Hkcu, &key, "x").unwrap(), v);
            w.write_raw(Hive::Hkcu, &key, "x", &RegValue::Absent).unwrap();
        }
        RegKey::predef(HKEY_CURRENT_USER).delete_subkey(&key).unwrap();
        assert!(os_build() > 0);
    }
}
