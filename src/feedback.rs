//! Reports from users: a bug, an idea or an opinion. NEXUS sends nothing by itself: it fills in a form on GitHub
//! and opens it in the browser, where the user reads it once more and submits it.
use std::path::PathBuf;

const NEW_ISSUE: &str = "https://github.com/NEXUS-OPTIMIZER/NEXUS-OPTIMIZER/issues/new";
/// Windows refuses to open much longer addresses.
const MAX_URL: usize = 2000;
/// Put in the form when the technical details don't fit in the address.
const PASTE: &str = "Ctrl+V";

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Kind { #[default] Bug, Idea, Opinion }
impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Bug, Kind::Idea, Kind::Opinion];
    /// The form in `.github/ISSUE_TEMPLATE`, which also gives the report its label.
    pub fn form(self) -> &'static str { ["blad.yml", "pomysl.yml", "opinia.yml"][self as usize] }
}

/// A short code for an error. The same error gives the same code on every PC, so reports are easy to group.
pub fn code(error: &str) -> String {
    // numbers and paths differ between computers
    let mut h: u32 = 0x811c_9dc5;
    for word in error.split_whitespace().filter(|w| !w.contains(['\\', '/']) && !w.contains(|c: char| c.is_ascii_digit())) {
        for b in word.to_lowercase().bytes().chain(*b" ") { h = (h ^ u32::from(b)).wrapping_mul(0x0100_0193); }
    }
    format!("NX-{:04X}", (h >> 16) ^ (h & 0xffff))
}

/// Hides the account name, the computer name and network addresses.
pub fn clean(text: &str) -> String {
    let var = |n: &str| std::env::var(n).unwrap_or_default();
    clean_names(text, &[&var("USERNAME"), &var("COMPUTERNAME")])
}

fn clean_names(text: &str, names: &[&str]) -> String {
    let mut out = hide_profile(text);
    for n in names.iter().filter(|n| n.chars().count() >= 3) { out = hide_word(&out, n); }
    // addresses: IPv4, IPv6 and MAC
    let mut done = String::with_capacity(out.len());
    let mut token = String::new();
    for c in out.chars().chain(['\0']) {
        if c.is_ascii_hexdigit() || matches!(c, '.' | ':' | '-') { token.push(c); continue; }
        let bare = token.trim_matches(['.', ':', '-']);
        done += &if !bare.is_empty() && is_address(bare) { token.replace(bare, "***") } else { std::mem::take(&mut token) };
        token.clear();
        if c != '\0' { done.push(c); }
    }
    done
}

fn is_address(s: &str) -> bool {
    let mac = |sep| { let p: Vec<&str> = s.split(sep).collect(); p.len() == 6 && p.iter().all(|x| x.len() == 2) };
    s.parse::<std::net::IpAddr>().is_ok() || mac(':') || mac('-')
}

/// `C:\Users\Name With Spaces\…` keeps only what comes after the name.
fn hide_profile(text: &str) -> String {
    let (mut out, mut rest) = (String::new(), text);
    // ASCII lowercase keeps every byte in its place
    while let Some(i) = rest.to_ascii_lowercase().find("\\users\\") {
        let after = i + "\\users\\".len();
        out += &rest[..after];
        out += "***";
        rest = &rest[after..];
        rest = &rest[rest.find(['\\', '"', '\'', '\n', '\r', ';', ',']).unwrap_or(rest.len())..];
    }
    out + rest
}

/// Replaces whole words only, so an account called "Win" doesn't cut "Windows".
fn hide_word(text: &str, word: &str) -> String {
    let (low, word) = (text.to_ascii_lowercase(), word.to_ascii_lowercase());
    let (mut out, mut from) = (String::new(), 0);
    let mut at = 0;
    while let Some(i) = low[at..].find(&word).map(|i| i + at) {
        at = i + word.len();
        let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
        if edge(text[..i].chars().next_back()) && edge(text[at..].chars().next()) { out += &text[from..i]; out += "***"; from = at; }
    }
    out + &text[from..]
}

/// What helps to find the cause: versions and the main parts. No serial numbers, names or addresses.
pub fn computer() -> String {
    use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let read = |k: &str, v: &str| hklm.open_subkey(k).and_then(|k| k.get_value::<String, _>(v)).map(|s| s.trim().to_string()).unwrap_or_default();
    const NT: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let build = read(NT, "CurrentBuildNumber");
    // the registry still says "Windows 10" on Windows 11
    let name = if build.parse::<u32>().is_ok_and(|b| b >= 22000) { "Windows 11" } else { "Windows 10" };
    let mut o = format!("NEXUS {}\n{name} {} ({build})\n", crate::VERSION, read(NT, "DisplayVersion"));
    o += &format!("CPU: {}\n", read(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0", "ProcessorNameString"));
    const CARDS: &str = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    let mut seen = vec![];
    for i in 0..8 {
        let key = format!(r"{CARDS}\{i:04}");
        let card = format!("{} ({})", read(&key, "DriverDesc"), read(&key, "DriverVersion"));
        if card.len() > 3 && !card.contains("Basic") && !seen.contains(&card) { o += &format!("GPU: {card}\n"); seen.push(card); }
    }
    let mut s = sysinfo::System::new();
    s.refresh_memory();
    o + &format!("RAM: {:.0} GB\n", s.total_memory() as f64 / 1_073_741_824.0)
}

fn encode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Title of the report: its first line, not too long.
fn title(text: &str) -> String {
    let line = text.trim().lines().next().unwrap_or("").trim();
    if line.chars().count() <= 70 { line.into() } else { line.chars().take(69).chain(['…']).collect() }
}

/// Address of the filled form. `false` when not everything fits, so the user must paste the rest.
pub fn url(kind: Kind, text: &str, data: &str) -> (String, bool) {
    let make = |text: &str, data: &str| format!("{NEW_ISSUE}?template={}&title={}&opis={}&dane={}", kind.form(), encode(&title(text)), encode(text), encode(data));
    let full = make(text, data);
    if full.len() <= MAX_URL { return (full, true); }
    let mut keep: Vec<char> = text.chars().collect();
    loop {
        let short: String = keep.iter().collect();
        let u = make(&short, PASTE);
        if u.len() <= MAX_URL || keep.is_empty() { return (u, false); }
        keep.truncate(keep.len().saturating_sub(20));
    }
}

/// Everything as plain text, for the clipboard.
pub fn plain(text: &str, data: &str) -> String { if data.trim().is_empty() { text.trim().into() } else { format!("{}\n\n{}", text.trim(), data.trim()) } }

// ── NEXUS itself crashed ──
fn crash_file() -> PathBuf { crate::install::app_data_dir().join("last-crash.txt") }

/// Notes on this PC why NEXUS closed, so it can offer a report after the next start.
pub fn watch_crashes() {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        // a panic in another thread doesn't close NEXUS
        if std::thread::current().name() == Some("main") {
            let why = info.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_default();
            let place = info.location().map(|l| format!("{}:{}", l.file().rsplit(['/', '\\']).next().unwrap_or(""), l.line())).unwrap_or_default();
            let _ = std::fs::create_dir_all(crate::install::app_data_dir());
            let _ = std::fs::write(crash_file(), format!("NEXUS {} {place}: {why}", crate::VERSION));
        }
        before(info);
    }));
}

/// The crash noted last time, once.
pub fn take_crash() -> Option<String> {
    let text = std::fs::read_to_string(crash_file()).ok()?;
    let _ = std::fs::remove_file(crash_file());
    Some(text.trim().chars().take(600).collect::<String>()).filter(|t| !t.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_error_has_the_same_code_everywhere() {
        let a = code(r"Nie można zapisać pliku C:\Users\Ala\x.json (os error 5)");
        assert_eq!(a, code(r"Nie można zapisać pliku D:\Inny\y.json (os error 32)"));
        assert_ne!(a, code("Nie można odczytać pliku"));
        assert!(a.len() == 7 && a.starts_with("NX-"));
    }

    #[test]
    fn private_data_is_hidden() {
        let c = |t: &str| clean_names(t, &["Win", "DESKTOP-AB12"]);
        assert_eq!(c(r#"plik "C:\Users\Jan Kowalski\AppData\x" i c:\users\win"#), r#"plik "C:\Users\***\AppData\x" i c:\users\***"#);
        assert_eq!(c("Windows, konto WIN na desktop-ab12."), "Windows, konto *** na ***.");
        assert_eq!(c("ping 192.168.0.12: brak, fe80::1 i 00-1A-2B-3C-4D-5E, aa:bb:cc:dd:ee:ff"), "ping ***: brak, *** i ***, ***");
        // versions, times and Polish letters stay
        let same = "NEXUS 0.8.13, sterownik 32.0.15.6094, 12:34:56, zażółć gęślą – 0x80070005";
        assert_eq!(c(same), same);
    }

    #[test]
    fn long_reports_still_open() {
        let (u, whole) = url(Kind::Bug, "Nie działa & już", "NEXUS 1");
        assert!(whole && u.ends_with("?template=blad.yml&title=Nie%20dzia%C5%82a%20%26%20ju%C5%BC&opis=Nie%20dzia%C5%82a%20%26%20ju%C5%BC&dane=NEXUS%201"), "{u}");
        let (u, whole) = url(Kind::Idea, &"ąę ".repeat(500), &"x".repeat(3000));
        assert!(!whole && u.len() <= MAX_URL && u.ends_with("&dane=Ctrl%2BV"));
    }

    #[test]
    fn every_kind_has_its_form() {
        for k in Kind::ALL {
            let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(".github/ISSUE_TEMPLATE").join(k.form());
            let t = std::fs::read_to_string(&p).unwrap_or_else(|_| panic!("{p:?}"));
            assert!(t.contains("id: opis") && t.contains("id: dane"), "{p:?}");
        }
    }
}
