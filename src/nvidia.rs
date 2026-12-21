//! Driver settings of single games (the "3D settings" of the NVIDIA panel) through NVAPI.
//! Function numbers, ids and structures come from NVIDIA's public headers (github.com/NVIDIA/nvapi, MIT).
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, ffi::c_void, path::PathBuf};

pub struct Choice { pub value: u32, pub pl: &'static str, pub en: &'static str }
pub struct Setting { pub id: u32, pub pl: &'static str, pub en: &'static str, pub about_pl: &'static str, pub about_en: &'static str, pub choices: &'static [Choice] }
const fn c(value: u32, pl: &'static str, en: &'static str) -> Choice { Choice { value, pl, en } }

/// What can be changed. The first choice everywhere in the window is "as in the driver", which removes the setting.
pub const SETTINGS: [Setting; 6] = [
    Setting { id: 0x1083_5002, pl: "Limit FPS", en: "FPS limit", about_pl: "Z G-SYNC ustaw trochę poniżej odświeżania monitora.", about_en: "With G-SYNC set it a little below the monitor's refresh rate.",
        choices: &[c(0, "Bez", "None"), c(60, "60", "60"), c(141, "141", "141"), c(162, "162", "162"), c(237, "237", "237"), c(357, "357", "357")] },
    Setting { id: 0x007B_A09E, pl: "Niskie opóźnienie", en: "Low latency", about_pl: "Jedna klatka w kolejce. Reflex w grze jest lepszy i ma pierwszeństwo.", about_en: "One frame in the queue. Reflex inside the game is better and takes priority.",
        choices: &[c(0, "Decyduje gra", "Game decides"), c(1, "Włączone", "On")] },
    Setting { id: 0x00A8_79CF, pl: "V-Sync", en: "V-Sync", about_pl: "Włącz razem z G-SYNC. Bez G-SYNC dodaje opóźnienie.", about_en: "Turn it on together with G-SYNC. Without G-SYNC it adds delay.",
        choices: &[c(0x6092_5292, "Decyduje gra", "Game decides"), c(0x0841_6747, "Wyłączony", "Off"), c(0x4781_4940, "Włączony", "On")] },
    Setting { id: 0x1057_EB71, pl: "Zasilanie karty", en: "Card power", about_pl: "Maksymalna wydajność trzyma wysoki zegar także w lekkich grach. Więcej prądu.", about_en: "Maximum performance keeps the clock high in light games too. Uses more power.",
        choices: &[c(5, "Normalne", "Normal"), c(1, "Maksymalna wydajność", "Maximum performance")] },
    Setting { id: 0x00CE_2691, pl: "Filtrowanie tekstur", en: "Texture filtering", about_pl: "Wydajność to minimalnie słabszy obraz. Na nowych kartach zysk jest bliski zera.", about_en: "Performance looks slightly worse. On new cards the gain is close to zero.",
        choices: &[c(0, "Jakość", "Quality"), c(0xFFFF_FFF6, "Wysoka jakość", "High quality"), c(0x14, "Wydajność", "Performance")] },
    Setting { id: 0x10A8_79CF, pl: "G-SYNC w tej grze", en: "G-SYNC in this game", about_pl: "Wyłącz tylko, gdy obraz w tej grze miga.", about_en: "Turn off only if the picture flickers in this game.",
        choices: &[c(0, "Dozwolony", "Allowed"), c(1, "Wyłączony", "Off")] },
];

/// "Shader disk cache maximum size" of the global settings, and its "Unlimited" value (NvApiDriverSettings.h).
pub const SHADER_CACHE: u32 = 0x00AC_8497;
pub const UNLIMITED: u32 = 0xFFFF_FFFF;
/// Stands for the global settings where a game's EXE would be.
pub const GLOBAL: &str = "*";

/// New values of one game; `None` removes the setting from the game's profile.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Job { pub exe: String, pub values: Vec<(u32, Option<u32>)> }

/// Accepts only a plain file name and the settings above (the FPS limit may be any number the driver takes).
fn valid(j: &Job) -> bool {
    // in the global settings only the shader cache, and only "unlimited" or back to the driver's own
    if j.exe == GLOBAL { return !j.values.is_empty() && j.values.iter().all(|(id, v)| *id == SHADER_CACHE && v.is_none_or(|v| v == UNLIMITED)); }
    let name = j.exe.len() < 200 && j.exe.to_lowercase().ends_with(".exe") && !j.exe.contains(['\\', '/', ':', '*', '?', '"']);
    name && j.values.iter().all(|(id, v)| SETTINGS.iter().any(|s| s.id == *id && v.is_none_or(|v| s.choices.iter().any(|c| c.value == v) || (*id == SETTINGS[0].id && v <= 1000))))
}

// ───────────────────────────── NVAPI ─────────────────────────────

type Handle = *mut c_void;
type Text = [u16; 2048];
#[repr(C, packed(4))]
struct DrsSetting { version: u32, name: Text, id: u32, kind: i32, location: i32, is_predefined: u32, has_predefined: u32, predefined: [u8; 4100], current: [u8; 4100] }
#[repr(C, packed(4))]
struct DrsProfile { version: u32, name: Text, gpus: u32, predefined: u32, apps: u32, settings: u32 }
#[repr(C, packed(4))]
struct DrsApp { version: u32, predefined: u32, name: Text, friendly: Text, launcher: Text, folder_file: Text, flags: u32, command_line: Text }
fn version<T>(v: u32) -> u32 { std::mem::size_of::<T>() as u32 | v << 16 }
fn text(s: &str) -> Text { let mut t = [0; 2048]; for (a, b) in t[..2047].iter_mut().zip(s.encode_utf16()) { *a = b; } t }
fn zeroed<T>() -> Box<T> {
    // SAFETY: used only for the structures above, which are plain numbers.
    unsafe { Box::new(std::mem::zeroed()) }
}

const OK: i32 = 0;
const NOT_FOUND: [i32; 3] = [-160, -163, -166]; // setting, profile, executable
const NO_RIGHTS: i32 = -137;
fn check(what: &str, code: i32) -> Result<(), String> {
    match code { OK => Ok(()), NO_RIGHTS => Err("Zmiana wymaga uprawnień administratora.".into()), c => Err(format!("NVAPI {what}: {c}")) }
}

/// A copy of the driver's settings; changes reach the driver only through [`Session::save`].
struct Session { query: unsafe extern "C" fn(u32) -> *const c_void, handle: Handle }
impl Session {
    fn open() -> Result<Session, String> {
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
        let name: Vec<u16> = "nvapi64.dll\0".encode_utf16().collect();
        // SAFETY: loaded only from System32; the exported function has this signature.
        unsafe {
            let lib = LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if lib.is_null() { return Err("Nie znaleziono sterownika NVIDIA.".into()); }
            let q = GetProcAddress(lib, c"nvapi_QueryInterface".as_ptr().cast()).ok_or("Nie znaleziono sterownika NVIDIA.")?;
            let mut s = Session { query: std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "C" fn(u32) -> *const c_void>(q), handle: std::ptr::null_mut() };
            check("Initialize", s.get::<unsafe extern "C" fn() -> i32>(0x0150_E828)?())?;
            check("CreateSession", s.get::<unsafe extern "C" fn(*mut Handle) -> i32>(0x0694_D52E)?(&mut s.handle))?;
            check("LoadSettings", s.get::<unsafe extern "C" fn(Handle) -> i32>(0x375D_BD6B)?(s.handle))?;
            Ok(s)
        }
    }
    /// A function by its number. `T` must be its exact type.
    unsafe fn get<T: Copy>(&self, id: u32) -> Result<T, String> {
        assert_eq!(std::mem::size_of::<T>(), std::mem::size_of::<usize>());
        // SAFETY: the library returns null for numbers it doesn't know; the caller vouches for the type.
        unsafe { let p = (self.query)(id); if p.is_null() { Err("Ten sterownik NVIDIA jest za stary. Zaktualizuj go.".into()) } else { Ok(std::mem::transmute_copy(&p)) } }
    }
    /// The profile that holds this EXE, if any.
    fn profile(&self, exe: &str) -> Result<Option<Handle>, String> {
        if exe == GLOBAL {
            let mut p = std::ptr::null_mut();
            // SAFETY: a live session and a handle to fill.
            check("GetCurrentGlobalProfile", unsafe { self.get::<unsafe extern "C" fn(Handle, *mut Handle) -> i32>(0x617B_FF9F)?(self.handle, &mut p) })?;
            return Ok(Some(p));
        }
        let (mut name, mut app, mut p) = (text(exe), zeroed::<DrsApp>(), std::ptr::null_mut());
        app.version = version::<DrsApp>(4);
        // SAFETY: the structure carries its version and size.
        let r = unsafe { self.get::<unsafe extern "C" fn(Handle, *mut u16, *mut Handle, *mut DrsApp) -> i32>(0xEEE5_66B2)?(self.handle, name.as_mut_ptr(), &mut p, &mut *app) };
        if NOT_FOUND.contains(&r) { return Ok(None); }
        check("FindApplication", r)?;
        Ok(Some(p))
    }
    fn create(&self, exe: &str) -> Result<Handle, String> {
        let (mut profile, mut app, mut p) = (zeroed::<DrsProfile>(), zeroed::<DrsApp>(), std::ptr::null_mut());
        profile.version = version::<DrsProfile>(1);
        profile.name = text(&format!("NEXUS {exe}"));
        app.version = version::<DrsApp>(4);
        app.name = text(exe);
        // SAFETY: as above.
        unsafe {
            let r = self.get::<unsafe extern "C" fn(Handle, *mut DrsProfile, *mut Handle) -> i32>(0xCC17_6068)?(self.handle, &mut *profile, &mut p);
            // left over from an earlier change of the same game
            if r != OK { let mut n = text(&format!("NEXUS {exe}")); check("CreateProfile", self.get::<unsafe extern "C" fn(Handle, *mut u16, *mut Handle) -> i32>(0x7E4A_9A0B)?(self.handle, n.as_mut_ptr(), &mut p))?; }
            check("CreateApplication", self.get::<unsafe extern "C" fn(Handle, Handle, *mut DrsApp) -> i32>(0x4347_A9DE)?(self.handle, p, &mut *app))?;
        }
        Ok(p)
    }
    /// The value set in this very profile; `None` when it comes from the global settings.
    fn value(&self, profile: Handle, id: u32) -> Result<Option<u32>, String> {
        let mut s = zeroed::<DrsSetting>();
        s.version = version::<DrsSetting>(1);
        // SAFETY: as above.
        let r = unsafe { self.get::<unsafe extern "C" fn(Handle, Handle, u32, *mut DrsSetting) -> i32>(0x73BF_8338)?(self.handle, profile, id, &mut *s) };
        if NOT_FOUND.contains(&r) { return Ok(None); }
        check("GetSetting", r)?;
        let (kind, location, by_driver) = (s.kind, s.location, s.is_predefined);
        // a number, in the current profile, and not simply NVIDIA's own choice for this game
        Ok((kind == 0 && location == 0 && by_driver == 0).then(|| u32::from_le_bytes([s.current[0], s.current[1], s.current[2], s.current[3]])))
    }
    fn set(&self, profile: Handle, id: u32, v: Option<u32>) -> Result<(), String> {
        let Some(v) = v else {
            // back to NVIDIA's default for this game, or to the global setting
            // SAFETY: plain handles and a number.
            let r = unsafe { self.get::<unsafe extern "C" fn(Handle, Handle, u32) -> i32>(0x53F0_381E)?(self.handle, profile, id) };
            return if NOT_FOUND.contains(&r) { Ok(()) } else { check("RestoreDefault", r) };
        };
        let mut s = zeroed::<DrsSetting>();
        s.version = version::<DrsSetting>(1);
        s.id = id;
        s.current[..4].copy_from_slice(&v.to_le_bytes());
        // SAFETY: as above.
        check("SetSetting", unsafe { self.get::<unsafe extern "C" fn(Handle, Handle, *mut DrsSetting) -> i32>(0x577D_D202)?(self.handle, profile, &mut *s) })
    }
    fn save(&self) -> Result<(), String> {
        // SAFETY: a live session.
        check("SaveSettings", unsafe { self.get::<unsafe extern "C" fn(Handle) -> i32>(0xFCBC_7E14)?(self.handle) })
    }
    fn change(&self, j: &Job) -> Result<(), String> {
        let p = match self.profile(&j.exe)? { Some(p) => p, None => self.create(&j.exe)? };
        for (id, v) in &j.values { self.set(p, *id, *v)?; }
        for (id, v) in &j.values { if v.is_some() && self.value(p, *id)?.is_some_and(|got| Some(got) != *v) { return Err("Sterownik nie potwierdził zmiany.".into()); } }
        Ok(())
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        // SAFETY: closed once; null only if it was never created.
        unsafe { if !self.handle.is_null() { if let Ok(f) = self.get::<unsafe extern "C" fn(Handle) -> i32>(0xDAD9_CFF8) { f(self.handle); } } }
    }
}

/// The settings of a game, in the order of [`SETTINGS`].
pub fn read(exe: &str) -> Result<Vec<Option<u32>>, String> {
    let s = Session::open()?;
    let Some(p) = s.profile(exe)? else { return Ok(vec![None; SETTINGS.len()]) };
    SETTINGS.iter().map(|x| s.value(p, x.id)).collect()
}
pub fn apply(j: &Job) -> Result<(), String> {
    if !valid(j) { return Err("Nieprawidłowe ustawienie NVIDIA.".into()); }
    let s = Session::open()?;
    s.change(j)?;
    s.save()
}

// ───────────────────────────── undo ─────────────────────────────

/// EXE → setting → value before the first change.
pub type Originals = BTreeMap<String, BTreeMap<u32, Option<u32>>>;
fn path() -> PathBuf { crate::install::app_data_dir().join("nvidia-originals.json") }
pub fn originals() -> Originals { std::fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default() }
fn save_originals(o: &Originals) -> Result<(), String> {
    std::fs::create_dir_all(crate::install::app_data_dir()).map_err(|e| e.to_string())?;
    std::fs::write(path(), serde_json::to_string_pretty(o).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}
/// The driver takes the change from a normal program on some PCs; elsewhere the administrator helper does it.
fn carry_out(j: &Job) -> Result<(), String> { apply(j).or_else(|_| crate::agent::ask(crate::agent::Ask::Nvidia(j.clone()))) }

/// Changes one setting of a game and remembers what was there first.
pub fn change(exe: &str, id: u32, v: Option<u32>) -> Result<(), String> {
    let at = SETTINGS.iter().position(|s| s.id == id).ok_or("Nieprawidłowe ustawienie NVIDIA.")?;
    let before = read(exe)?[at];
    let mut o = originals();
    o.entry(exe.into()).or_default().entry(id).or_insert(before);
    save_originals(&o)?;
    carry_out(&Job { exe: exe.into(), values: vec![(id, v)] })
}
/// The shader cache size set in the global settings; `None` is the driver's own size.
pub fn shader_cache() -> Result<Option<u32>, String> {
    let s = Session::open()?;
    let p = s.profile(GLOBAL)?.ok_or("Brak ustawień globalnych NVIDIA.")?;
    s.value(p, SHADER_CACHE)
}
/// Unlimited shader cache, or back to what was there before NEXUS changed it.
pub fn set_shader_cache(unlimited: bool) -> Result<(), String> {
    if !unlimited { return undo(GLOBAL); }
    let before = shader_cache()?;
    let mut o = originals();
    o.entry(GLOBAL.into()).or_default().entry(SHADER_CACHE).or_insert(before);
    save_originals(&o)?;
    carry_out(&Job { exe: GLOBAL.into(), values: vec![(SHADER_CACHE, Some(UNLIMITED))] })
}
pub fn undo(exe: &str) -> Result<(), String> {
    let mut o = originals();
    let Some(v) = o.get(exe) else { return Ok(()) };
    carry_out(&Job { exe: exe.into(), values: v.iter().map(|(k, v)| (*k, *v)).collect() })?;
    o.remove(exe);
    save_originals(&o)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn structures_have_the_drivers_sizes() {
        assert_eq!((version::<DrsSetting>(1), version::<DrsProfile>(1), version::<DrsApp>(4)), (0x1_3020, 0x1_1014, 0x4_500C));
    }

    #[test]
    fn only_known_settings_are_accepted() {
        let j = |exe: &str, id, v| valid(&Job { exe: exe.into(), values: vec![(id, v)] });
        assert!(j("cs2.exe", SETTINGS[0].id, Some(237)) && j("cs2.exe", SETTINGS[0].id, Some(300)) && j("cs2.exe", SETTINGS[2].id, None));
        assert!(j(GLOBAL, SHADER_CACHE, Some(UNLIMITED)) && j(GLOBAL, SHADER_CACHE, None) && !j(GLOBAL, SHADER_CACHE, Some(5)) && !j(GLOBAL, SETTINGS[0].id, None) && !j("cs2.exe", SHADER_CACHE, Some(UNLIMITED)));
        assert!(!j("..\\cs2.exe", SETTINGS[0].id, None) && !j("cs2", SETTINGS[0].id, None) && !j("cs2.exe", 5, Some(1)) && !j("cs2.exe", SETTINGS[1].id, Some(9)) && !j("cs2.exe", SETTINGS[0].id, Some(5000)));
    }

    /// Changes only the copy in memory; nothing is saved to the driver: `cargo test -- --ignored --nocapture driver_takes`
    #[test]
    #[ignore]
    fn driver_takes_the_changes_in_memory() {
        println!("cs2.exe: {:?}", read("cs2.exe"));
        let s = Session::open().unwrap();
        for exe in ["cs2.exe", "nexus-no-such-game.exe"] {
            for x in &SETTINGS { let v = x.choices.last().unwrap().value; s.change(&Job { exe: exe.into(), values: vec![(x.id, Some(v))] }).unwrap(); println!("{exe} {}: {:?}", x.en, s.value(s.profile(exe).unwrap().unwrap(), x.id)); }
            s.change(&Job { exe: exe.into(), values: SETTINGS.iter().map(|x| (x.id, None)).collect() }).unwrap();
            let p = s.profile(exe).unwrap().unwrap();
            println!("{exe} restored: {:?}", SETTINGS.iter().map(|x| s.value(p, x.id).unwrap()).collect::<Vec<_>>());
        }
        drop(s);
        println!("cs2.exe: {:?}", read("cs2.exe"));
    }
}
