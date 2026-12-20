//! Settings of professional players for Counter-Strike 2, written straight into the game's own files.
//!
//! Only the chosen parts change, the previous values are kept in `cs2-originals.json`, and the same settings are also
//! saved as `nexus.cfg`, because Steam Cloud may bring older files back: then `exec nexus` in the console sets them.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::{Path, PathBuf}, sync::OnceLock};

#[derive(Deserialize, Clone, Debug)]
pub struct Crosshair { pub style: u8, pub dot: bool, pub length: i32, pub thickness: i32, pub gap: i32, pub outline: u8, pub outline_alpha: u8, pub rgb: [u8; 3], pub alpha: u8 }
#[derive(Deserialize, Clone, Debug)]
pub struct Video { pub msaa: u8, pub shadows: u8, pub textures: u8, pub filtering: u8, pub shaders: u8, pub particles: u8, pub ao: u8, pub reflex: u8 }
#[derive(Deserialize, Clone, Debug)]
pub struct Player { /** Name on prosettings.net. */ #[cfg_attr(not(test), allow(dead_code))] pub id: String, pub name: String, pub team: String, pub date: String, pub dpi: u32, pub sens: f32, pub zoom: f32, pub width: u32, pub height: u32, pub crosshair: Crosshair, /** Field of view and the x, y, z offsets. */ pub viewmodel: [f32; 4], pub fps_max: u32, pub video: Video }

pub fn players() -> &'static [Player] {
    #[derive(Deserialize)]
    struct File { players: Vec<Player> }
    static P: OnceLock<Vec<Player>> = OnceLock::new();
    P.get_or_init(|| serde_json::from_str::<File>(include_str!("../assets/cs2_players.json")).expect("assets/cs2_players.json is valid (covered by a test)").players)
}

/// Which parts to take.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Parts { pub crosshair: bool, pub viewmodel: bool, pub sens: bool, pub graphics: bool, pub resolution: bool }
impl Default for Parts { fn default() -> Self { Parts { crosshair: true, viewmodel: true, sens: true, graphics: false, resolution: false } } }

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub enum Place { /** `cs2_user_convars_0_slot0.vcfg` */ User, /** `cs2_machine_convars.vcfg` */ Machine, /** `cs2_video.txt` */ Video }
impl Place { fn file(self) -> &'static str { match self { Place::User => "cs2_user_convars_0_slot0.vcfg", Place::Machine => "cs2_machine_convars.vcfg", Place::Video => "cs2_video.txt" } } }
type Values = Vec<(Place, String, String)>;

fn number(v: f32) -> String { let s = format!("{v:.3}"); s.trim_end_matches('0').trim_end_matches('.').to_string() }
/// The same hand movement needs another number when the mouse has another DPI.
pub fn sens_for(p: &Player, dpi: u32) -> f32 { p.sens * p.dpi as f32 / dpi.max(1) as f32 }

/// Everything that has to be written for the chosen parts.
pub fn values(p: &Player, parts: Parts, dpi: u32) -> Values {
    let mut v: Values = vec![];
    let mut put = |place, k: &str, x: String| v.push((place, k.into(), x));
    if parts.crosshair {
        let c = &p.crosshair;
        for (k, x) in [("cl_crosshairstyle", c.style as i32), ("cl_crosshair_length", c.length), ("cl_crosshair_thickness", c.thickness), ("cl_crosshair_gap", c.gap), ("cl_crosshair_drawoutline", c.outline as i32), ("cl_crosshairoutline_a", c.outline_alpha as i32),
            ("cl_crosshairoutline_r", 0), ("cl_crosshairoutline_g", 0), ("cl_crosshairoutline_b", 0), ("cl_crosshaircolor_r", c.rgb[0] as i32), ("cl_crosshaircolor_g", c.rgb[1] as i32), ("cl_crosshaircolor_b", c.rgb[2] as i32), ("cl_crosshaircolor_a", c.alpha as i32),
            // sizes are in pixels of the player's resolution; the game rescales them to yours
            ("cl_crosshair_screen_height", p.height as i32)] { put(Place::User, k, x.to_string()); }
        for (k, x) in [("cl_crosshairdot", c.dot), ("cl_crosshair_t", false), ("cl_crosshair_recoil", false)] { put(Place::User, k, x.to_string()); }
    }
    if parts.viewmodel {
        for (k, x) in ["viewmodel_fov", "viewmodel_offset_x", "viewmodel_offset_y", "viewmodel_offset_z"].into_iter().zip(p.viewmodel) { put(Place::User, k, number(x)); }
    }
    if parts.sens {
        put(Place::User, "sensitivity", number(sens_for(p, dpi)));
        put(Place::User, "zoom_sensitivity_ratio", number(p.zoom));
    }
    if parts.graphics {
        let g = &p.video;
        for (k, x) in [("msaa_samples", g.msaa), ("r_csgo_cmaa_enable", 0), ("videocfg_shadow_quality", g.shadows), ("videocfg_dynamic_shadows", 1), ("videocfg_texture_detail", g.textures), ("r_texturefilteringquality", g.filtering), ("shaderquality", g.shaders),
            ("videocfg_particle_detail", g.particles), ("videocfg_ao_detail", g.ao), ("videocfg_fsr_detail", 0), ("mat_vsync", 0), ("r_low_latency", g.reflex)] { put(Place::Video, &format!("setting.{k}"), x.to_string()); }
        put(Place::Machine, "fps_max", p.fps_max.to_string());
    }
    if parts.resolution {
        let wide = p.width * 9 == p.height * 16;
        for (k, x) in [("defaultres", p.width), ("defaultresheight", p.height), ("aspectratiomode", if wide { 1 } else { 0 }), ("fullscreen", 1)] { put(Place::Video, &format!("setting.{k}"), x.to_string()); }
    }
    v
}

// ───────────────────────────── the game's files ─────────────────────────────

/// Position of the value of `"key" "value"` in the text.
fn find(text: &str, key: &str) -> Option<std::ops::Range<usize>> {
    let at = text.find(&format!("\"{key}\""))? + key.len() + 2;
    let start = at + text[at..].find('"')? + 1;
    if text[at..start - 1].contains(['\n', '{', '}']) { return None; }
    Some(start..start + text[start..].find('"')?)
}
pub fn get(text: &str, key: &str) -> Option<String> { find(text, key).map(|r| text[r].to_string()) }
/// Sets, adds or removes (`None`) a value. A missing key is added only inside the list of console variables.
fn set(text: &mut String, key: &str, v: Option<&str>) -> bool {
    match (find(text, key), v) {
        (Some(r), Some(v)) => { text.replace_range(r, v); true }
        (Some(r), None) => {
            let start = text[..r.start].rfind('\n').map_or(0, |i| i + 1);
            let end = text[r.end..].find('\n').map_or(text.len(), |i| r.end + i + 1);
            text.replace_range(start..end, "");
            true
        }
        (None, Some(v)) => {
            let Some(at) = text.find("\"convars\"").and_then(|i| text[i..].find('{').map(|j| i + j + 1)) else { return false };
            let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
            text.insert_str(at, &format!("{nl}\t\t\"{key}\"\t\t\"{v}\""));
            true
        }
        (None, None) => true,
    }
}

fn steam() -> Option<PathBuf> { winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey("Software\\Valve\\Steam").ok()?.get_value::<String, _>("SteamPath").ok().map(PathBuf::from) }
/// Settings folder of the account that played last.
pub fn folder() -> Option<PathBuf> {
    let all = std::fs::read_dir(steam()?.join("userdata")).ok()?.flatten().map(|d| d.path().join("730\\local\\cfg"));
    all.filter_map(|d| Some((std::fs::metadata(d.join(Place::User.file())).ok()?.modified().ok()?, d))).max_by_key(|(t, _)| *t).map(|(_, d)| d)
}
/// `game\csgo\cfg` of the installed game, for `exec`.
fn exec_folder() -> Option<PathBuf> {
    let s = steam()?;
    let libs = std::fs::read_to_string(s.join("steamapps\\libraryfolders.vdf")).unwrap_or_default();
    libs.lines().filter_map(|l| l.trim().strip_prefix("\"path\"")).map(|v| PathBuf::from(v.trim().trim_matches('"').replace("\\\\", "\\"))).chain([s])
        .map(|l| l.join("steamapps\\common\\Counter-Strike Global Offensive\\game\\csgo\\cfg")).find(|d| d.is_dir())
}
pub fn running() -> bool { crate::games::processes().iter().any(|p| p == "cs2.exe") }

// ───────────────────────────── apply and undo ─────────────────────────────

/// What the files held before the first change; a missing value is `None`.
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
pub struct Originals { pub folder: PathBuf, pub player: String, values: Vec<(Place, String, Option<String>)>, #[serde(default)] cfg: Option<PathBuf> }
fn originals_path() -> PathBuf { crate::install::app_data_dir().join("cs2-originals.json") }
pub fn originals() -> Option<Originals> { serde_json::from_str(&std::fs::read_to_string(originals_path()).ok()?).ok() }

fn write(dir: &Path, changes: &[(Place, String, Option<String>)]) -> Result<Vec<(Place, String, Option<String>)>, String> {
    let mut by: BTreeMap<Place, Vec<(&String, &Option<String>)>> = BTreeMap::new();
    for (p, k, v) in changes { by.entry(*p).or_default().push((k, v)); }
    let mut texts = vec![];
    let mut before = vec![];
    // everything is prepared first, so a problem in one file leaves all of them alone
    for (place, list) in by {
        let path = dir.join(place.file());
        let mut text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", place.file()))?;
        for (k, v) in list {
            let old = get(&text, k);
            // an unknown video setting belongs to another version of the game
            if old.is_none() && place == Place::Video { continue; }
            if !set(&mut text, k, v.as_deref()) || get(&text, k) != *v { return Err(format!("Nie można zapisać {k} w pliku {}.", place.file())); }
            before.push((place, k.clone(), old));
        }
        texts.push((path, text));
    }
    for (path, text) in texts { crate::tweaks::state::write_atomic(&path, &text)?; }
    Ok(before)
}

const RUNNING: &str = "CS2 działa. Zamknij grę i spróbuj ponownie.";
pub fn apply(p: &Player, parts: Parts, dpi: u32) -> Result<(), String> {
    if running() { return Err(RUNNING.into()); }
    let dir = folder().ok_or("Nie znaleziono ustawień CS2 na tym komputerze. Uruchom grę chociaż raz.")?;
    let v = values(p, parts, dpi);
    let mut o = originals().filter(|o| o.folder == dir).unwrap_or(Originals { folder: dir.clone(), ..Default::default() });
    // the note about the old values is written before the files change
    let read = |place: Place| std::fs::read_to_string(dir.join(place.file())).unwrap_or_default();
    for (place, k, _) in &v { if !o.values.iter().any(|(p, n, _)| p == place && n == k) { o.values.push((*place, k.clone(), get(&read(*place), k))); } }
    o.player = p.name.clone();
    if let Some(d) = exec_folder() {
        let lines: String = v.iter().filter(|(place, ..)| *place != Place::Video).map(|(_, k, x)| format!("{k} \"{x}\"\n")).collect();
        let f = d.join("nexus.cfg");
        if std::fs::write(&f, format!("// NEXUS: {} ({})\n{lines}echo NEXUS: {}\n", p.name, p.date, p.name)).is_ok() { o.cfg = Some(f); }
    }
    std::fs::create_dir_all(crate::install::app_data_dir()).map_err(|e| e.to_string())?;
    crate::tweaks::state::write_atomic(&originals_path(), &serde_json::to_string_pretty(&o).map_err(|e| e.to_string())?)?;
    write(&dir, &v.into_iter().map(|(p, k, x)| (p, k, Some(x))).collect::<Vec<_>>()).map(|_| ())
}
pub fn undo() -> Result<(), String> {
    if running() { return Err(RUNNING.into()); }
    let Some(o) = originals() else { return Ok(()) };
    write(&o.folder, &o.values)?;
    if let Some(f) = &o.cfg { let _ = std::fs::remove_file(f); }
    std::fs::remove_file(originals_path()).map_err(|e| e.to_string())
}
/// Text for the console, for those who prefer to paste it themselves.
pub fn console(p: &Player, parts: Parts, dpi: u32) -> String {
    values(p, parts, dpi).into_iter().filter(|(place, ..)| *place != Place::Video).map(|(_, k, v)| format!("{k} {v}")).collect::<Vec<_>>().join("; ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: Parts = Parts { crosshair: true, viewmodel: true, sens: true, graphics: true, resolution: true };

    #[test]
    fn players_are_complete() {
        assert_eq!(players().len(), 10);
        for p in players() {
            assert!((300.0..2000.0).contains(&(p.sens * p.dpi as f32)) && (1..=9).contains(&p.crosshair.style) && [0, 2, 4, 8].contains(&p.video.msaa) && p.height >= 768, "{}", p.name);
            assert!((sens_for(p, p.dpi) - p.sens).abs() < 1e-6);
        }
        let donk = players().iter().find(|p| p.id == "donk").unwrap();
        assert_eq!(number(sens_for(donk, 1600)), "0.625");
        assert!(console(donk, Parts { viewmodel: false, sens: false, ..Parts::default() }, 800).starts_with("cl_crosshairstyle 4; cl_crosshair_length 2;"));
    }

    #[test]
    fn values_are_replaced_added_and_removed() {
        let mut t = "\"config\"\n{\n\t\"convars\"\n\t{\n\t\t\"cl_crosshair_gap\"\t\t\"0\"\n\t\t\"sensitivity\"\t\t\"0.5\"\n\t\t\"sensitivity_y_scale\"\t\t\"1\"\n\t}\n}\n".to_string();
        let before = t.clone();
        assert!(set(&mut t, "sensitivity", Some("1.25")) && set(&mut t, "cl_crosshair_length", Some("2")));
        assert_eq!((get(&t, "sensitivity"), get(&t, "sensitivity_y_scale"), get(&t, "cl_crosshair_length")), (Some("1.25".into()), Some("1".into()), Some("2".into())));
        assert!(set(&mut t, "sensitivity", Some("0.5")) && set(&mut t, "cl_crosshair_length", None));
        assert_eq!(t, before);
        assert!(!set(&mut "\"video.cfg\"\n{\n}\n".to_string(), "x", Some("1")));
    }

    #[test]
    fn files_come_back_byte_for_byte() {
        let dir = std::env::temp_dir().join(format!("nexus-cs2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let files = [(Place::User, "\"config\"\n{\n\t\"convars\"\n\t{\n\t\t\"cl_crosshairstyle\"\t\t\"2\"\n\t\t\"sensitivity\"\t\t\"0.5\"\n\t}\n}\n"), (Place::Machine, "\"config\"\r\n{\r\n\t\"convars\"\r\n\t{\r\n\t\t\"fps_max\"\t\t\"0\"\r\n\t}\r\n}\r\n"),
            (Place::Video, "\"video.cfg\"\n{\n\t\"setting.defaultres\"\t\t\"1920\"\n\t\"setting.defaultresheight\"\t\t\"1440\"\n\t\"setting.msaa_samples\"\t\t\"0\"\n}\n")];
        for (p, t) in files { std::fs::write(dir.join(p.file()), t).unwrap(); }
        for p in players() {
            let want: Vec<_> = values(p, ALL, 1600).into_iter().map(|(a, b, c)| (a, b, Some(c))).collect();
            let old = write(&dir, &want).unwrap();
            let video = std::fs::read_to_string(dir.join(Place::Video.file())).unwrap();
            assert_eq!(get(&video, "setting.defaultresheight"), Some(p.height.to_string()));
            assert!(get(&video, "setting.shaderquality").is_none(), "unknown settings are not added");
            write(&dir, &old).unwrap();
            for (place, t) in files { assert_eq!(std::fs::read_to_string(dir.join(place.file())).unwrap(), t); }
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Looks at this computer only: `cargo test -- --ignored --nocapture cs2_here`
    #[test]
    #[ignore]
    fn cs2_here() {
        let d = folder().unwrap();
        let user = std::fs::read_to_string(d.join(Place::User.file())).unwrap();
        let missing: Vec<_> = values(&players()[0], ALL, 800).into_iter().filter(|(p, k, _)| get(&std::fs::read_to_string(d.join(p.file())).unwrap(), k).is_none()).map(|v| v.1).collect();
        println!("sens {:?}, missing {missing:?}, exec {}", get(&user, "sensitivity"), exec_folder().is_some());
    }
}
