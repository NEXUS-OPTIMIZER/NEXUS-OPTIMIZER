//! Languages. The code holds Polish text, and English next to it on most screens. Everything drawn on the screen goes
//! through `tx`, which looks the text up in `assets/lang/*.txt`, so no screen or message can miss the translation.
//!
//! * `ui.txt`       – English|Deutsch|Español: screens whose English is in the code
//! * `library.txt`  – Polski|English|Deutsch|Español: library items and the scripts themselves
//! * `messages.txt` – the same columns: messages the program builds in Polish
//!
//! `{}` stands for a part that changes. A missing language falls back to English.
use std::{
    cell::RefCell,
    collections::HashMap,
    path::PathBuf,
    sync::{atomic::{AtomicU8, Ordering}, OnceLock},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang { Pl, En, De, Es }
impl Lang {
    pub const ALL: [Lang; 4] = [Lang::Pl, Lang::En, Lang::De, Lang::Es];
    pub fn code(self) -> &'static str { ["pl", "en", "de", "es"][self as usize] }
    pub fn name(self) -> &'static str { ["Polski", "English", "Deutsch", "Español"][self as usize] }
    pub fn from_code(c: &str) -> Option<Lang> { Self::ALL.into_iter().find(|l| l.code() == c.trim()) }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);
pub fn current() -> Lang { Lang::ALL[CURRENT.load(Ordering::Relaxed) as usize % 4] }
pub fn set(l: Lang) { CURRENT.store(l as u8, Ordering::Relaxed); }

/// Written by the installer and by the language menu.
fn file() -> PathBuf { crate::install::app_data_dir().join("language.txt") }
/// The saved language, else the one Windows uses.
pub fn load() -> Lang {
    std::fs::read_to_string(file()).ok().and_then(|s| Lang::from_code(s.trim_start_matches('\u{feff}'))).unwrap_or_else(|| {
        // SAFETY: takes nothing and returns a number. The low 10 bits name the language.
        match unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3ff { 0x15 => Lang::Pl, 0x07 => Lang::De, 0x0a => Lang::Es, _ => Lang::En }
    })
}
pub fn save(l: Lang) -> std::io::Result<()> {
    let p = file();
    if let Some(d) = p.parent() { std::fs::create_dir_all(d)?; }
    std::fs::write(p, l.code())
}

struct Template { parts: Vec<String>, to: String, weight: usize }
#[derive(Default)]
struct Table {
    exact: HashMap<String, String>,
    templates: Vec<Template>,
    /// Polish library texts only: what may be replaced inside a script.
    scripts: HashMap<String, String>,
}

fn rows(text: &'static str) -> impl Iterator<Item = Vec<&'static str>> { text.lines().filter(|l| !l.starts_with("# ") && l.contains('|')).map(|l| l.split('|').collect()) }
const UI: &str = include_str!("../assets/lang/ui.txt");
const LIBRARY: &str = include_str!("../assets/lang/library.txt");
const MESSAGES: &str = include_str!("../assets/lang/messages.txt");

impl Table {
    fn add(&mut self, from: &str, to: &str) {
        if from.contains("{}") {
            let parts: Vec<String> = from.split("{}").map(str::to_string).collect();
            let weight = parts.iter().map(|p| p.chars().filter(|c| c.is_alphabetic()).count()).sum();
            self.templates.push(Template { parts, to: to.into(), weight });
        }
        self.exact.entry(from.into()).or_insert_with(|| to.into());
    }
    fn build(l: Lang) -> Table {
        let mut t = Table::default();
        if l == Lang::Pl { return t; }
        let column = l as usize;
        for (text, scripts) in [(LIBRARY, true), (MESSAGES, false)] {
            for r in rows(text) {
                let Some(to) = r.get(column).or(r.get(1)) else { continue };
                t.add(r[0], to);
                if scripts { t.scripts.insert(r[0].into(), to.to_string()); }
                if l != Lang::En { t.add(r[1], to); }
            }
        }
        if l != Lang::En { for r in rows(UI) { if let Some(to) = r.get(column - 1) { t.add(r[0], to); } } }
        t.templates.sort_by_key(|t| std::cmp::Reverse(t.weight));
        t
    }
    fn of(l: Lang) -> &'static Table {
        static T: [OnceLock<Table>; 4] = [const { OnceLock::new() }; 4];
        T[l as usize].get_or_init(|| Table::build(l))
    }

    fn translate(&self, s: &str, depth: u8) -> Option<String> {
        if depth > 5 || !s.contains(char::is_alphabetic) { return None; }
        if let Some(t) = self.exact.get(s) { return Some(t.clone()); }
        // spaces around the text don't matter
        let core = s.trim();
        if core.len() != s.len() && !core.is_empty() {
            let at = s.find(core).unwrap_or(0);
            return self.translate(core, depth + 1).map(|t| format!("{}{t}{}", &s[..at], &s[at + core.len()..]));
        }
        let many = |sep: &str| -> Option<String> {
            let mut changed = false;
            let out: Vec<String> = s.split(sep).map(|p| self.translate(p, depth + 1).inspect(|_| changed = true).unwrap_or_else(|| p.into())).collect();
            changed.then(|| out.join(sep))
        };
        if s.contains('\n') { return many("\n"); }
        for t in &self.templates {
            let Some(holes) = matches(&t.parts, s) else { continue };
            // a template with hardly any text of its own fits only numbers
            if t.weight < 3 && !holes.iter().all(|h| h.chars().all(|c| !c.is_alphabetic())) { continue; }
            let mut out = String::new();
            for (i, p) in t.to.split("{}").enumerate() {
                if i > 0 { if let Some(h) = holes.get(i - 1) { out += &self.translate(h, depth + 1).unwrap_or_else(|| h.to_string()); } }
                out += p;
            }
            return Some(out);
        }
        for sep in [" · ", "   "] { if s.contains(sep) { if let Some(t) = many(sep) { return Some(t); } } }
        // "Label: value" with the colon kept in the table or not
        if let Some((a, b)) = s.split_once(": ") {
            let left = self.exact.get(&format!("{a}:")).cloned().or_else(|| self.translate(a, depth + 1).map(|t| t + ":"));
            let right = self.translate(b, depth + 1);
            if left.is_some() || right.is_some() { return Some(format!("{} {}", left.unwrap_or_else(|| format!("{a}:")), right.unwrap_or_else(|| b.into()))); }
        }
        // "Label (12)", "⚡  Label", "✔ text"
        if let Some((a, b)) = s.rsplit_once(" (") { if let Some(t) = self.translate(a, depth + 1) { return Some(format!("{t} ({b}")); } }
        if let Some((a, b)) = s.split_once(' ').filter(|(a, _)| !a.contains(char::is_alphanumeric)) { if let Some(t) = self.translate(b, depth + 1) { return Some(format!("{a} {t}")); } }
        for sep in [". ", "; ", ", "] {
            if !s.contains(sep) { continue; }
            // sentences are stored with their full stop
            let parts: Vec<&str> = s.split(sep).collect();
            let mut changed = false;
            let out: Vec<String> = parts.iter().enumerate().map(|(i, p)| {
                let dotted = format!("{p}.");
                let t = if sep == ". " && i + 1 < parts.len() { self.translate(&dotted, depth + 1).map(|t| t.trim_end_matches('.').to_string()) } else { None }.or_else(|| self.translate(p, depth + 1));
                t.inspect(|_| changed = true).unwrap_or_else(|| p.to_string())
            }).collect();
            if changed { return Some(out.join(sep)); }
        }
        s.strip_suffix('.').and_then(|p| self.exact.get(p)).map(|t| format!("{t}."))
    }
}

/// Splits `s` along the fixed parts of a template.
fn matches<'a>(parts: &[String], s: &'a str) -> Option<Vec<&'a str>> {
    let (first, last) = (parts.first()?, parts.last()?);
    if s.len() < first.len() + last.len() || !s.starts_with(first.as_str()) || !s.ends_with(last.as_str()) { return None; }
    let end = s.len() - last.len();
    let mut at = first.len();
    let mut holes = vec![];
    for p in &parts[1..parts.len() - 1] {
        let next = at + s.get(at..end)?.find(p.as_str())?;
        holes.push(&s[at..next]);
        at = next + p.len();
    }
    holes.push(s.get(at..end)?);
    Some(holes)
}

/// Text in the chosen language. Unknown text comes back as it is.
pub fn tx(s: impl Into<String>) -> String {
    let s = s.into();
    let l = current();
    if l == Lang::Pl || s.is_empty() { return s; }
    thread_local! { static SEEN: RefCell<(u8, HashMap<String, String>)> = RefCell::new((0, HashMap::new())); }
    SEEN.with_borrow_mut(|(of, seen)| {
        if *of != l as u8 || seen.len() > 6000 { *of = l as u8; seen.clear(); }
        if let Some(t) = seen.get(&s) { return t.clone(); }
        let t = Table::of(l).translate(&s, 0).unwrap_or_else(|| s.clone());
        seen.insert(s, t.clone());
        t
    })
}

// ───────────────────────────── scripts ─────────────────────────────
/// A PowerShell script with its texts and comments in the chosen language. Only whole known texts are replaced;
/// commands, variables and unknown texts stay exactly as they are.
pub fn script(code: &str, l: Lang) -> String {
    if l == Lang::Pl { return code.into(); }
    let c: Vec<char> = code.chars().collect();
    convert(&c, Table::of(l))
}

fn convert(c: &[char], t: &Table) -> String {
    let mut o = String::with_capacity(c.len());
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            '@' if c.get(i + 1) == Some(&'\'') => {
                // a here-string (C# code) is copied as it is
                let mut j = i + 2;
                while j < c.len() && !(c[j] == '\n' && c.get(j + 1) == Some(&'\'') && c.get(j + 2) == Some(&'@')) { j += 1; }
                let end = (j + 3).min(c.len());
                o.extend(&c[i..end]);
                i = end;
            }
            '#' if i == 0 || c[i - 1].is_whitespace() => {
                let end = (i..c.len()).find(|j| c[*j] == '\n').unwrap_or(c.len());
                let text: String = c[i + 1..end].iter().collect();
                o.push('#');
                o += &t.translate(&text, 0).unwrap_or(text);
                i = end;
            }
            '\'' => {
                let (mut j, mut text) = (i + 1, String::new());
                while j < c.len() {
                    if c[j] == '\'' { if c.get(j + 1) == Some(&'\'') { text.push('\''); j += 2; continue; } break; }
                    text.push(c[j]);
                    j += 1;
                }
                let text = t.scripts.get(&text).cloned().unwrap_or(text);
                o += &format!("'{}'", text.replace('\'', "''"));
                i = j + 1;
            }
            '"' => {
                let (key, holes, end) = quoted(c, i + 1, t);
                let text = t.scripts.get(&key).filter(|v| v.matches("{}").count() == holes.len()).map_or(key.as_str(), |v| v.as_str());
                o.push('"');
                for (n, p) in text.split("{}").enumerate() { if n > 0 { if let Some(h) = holes.get(n - 1) { o += h; } } o += p; }
                o.push('"');
                i = end + 1;
            }
            x => { o.push(x); i += 1; }
        }
    }
    o
}

/// Reads a double-quoted string from `i`: its text with `{}` for every variable and expression, those parts, and
/// the position of the closing quote.
fn quoted(c: &[char], mut i: usize, t: &Table) -> (String, Vec<String>, usize) {
    let (mut key, mut holes) = (String::new(), vec![]);
    while i < c.len() && c[i] != '"' {
        let word = |x: &char| x.is_alphanumeric() || *x == '_';
        match c[i] {
            '`' => { key.push('`'); if let Some(n) = c.get(i + 1) { key.push(*n); } i += 2; }
            '$' if c.get(i + 1) == Some(&'(') => {
                let end = closing(c, i + 2);
                holes.push(format!("$({})", convert(&c[i + 2..end], t)));
                key += "{}";
                i = end + 1;
            }
            '$' if c.get(i + 1) == Some(&'{') => {
                let end = (i..c.len()).find(|j| c[*j] == '}').unwrap_or(c.len() - 1);
                holes.push(c[i..=end].iter().collect());
                key += "{}";
                i = end + 1;
            }
            '$' if c.get(i + 1).is_some_and(word) => {
                let mut end = i + 1;
                while c.get(end).is_some_and(word) { end += 1; }
                if c.get(end) == Some(&':') && c.get(end + 1).is_some_and(word) { end += 1; while c.get(end).is_some_and(word) { end += 1; } }
                holes.push(c[i..end].iter().collect());
                key += "{}";
                i = end;
            }
            x => { key.push(x); i += 1; }
        }
    }
    (key, holes, i)
}
/// Position of the bracket that closes `$(`, skipping quoted text inside.
fn closing(c: &[char], mut i: usize) -> usize {
    let mut depth = 1;
    while i < c.len() {
        match c[i] {
            '(' => depth += 1,
            ')' => { depth -= 1; if depth == 0 { return i; } }
            '\'' => { i += 1; while i < c.len() && c[i] != '\'' { i += 1; } }
            '"' => i = quoted(c, i + 1, Table::of(Lang::Pl)).2,
            _ => {}
        }
        i += 1;
    }
    c.len().saturating_sub(1)
}

#[cfg(test)]
pub fn polish(s: &str) -> bool { s.contains(|c| "ąćęłńśźżĄĆĘŁŃŚŹŻ".contains(c)) }

#[cfg(test)]
mod tests {
    use super::*;
    fn to(l: Lang, s: &str) -> String { Table::of(l).translate(s, 0).unwrap_or_else(|| s.into()) }

    #[test]
    fn files_are_consistent() {
        for (name, text, first) in [("ui", UI, 3), ("library", LIBRARY, 2), ("messages", MESSAGES, 2)] {
            let mut seen = std::collections::HashSet::new();
            for r in rows(text) {
                assert!(r.len() >= first && r.len() <= 4, "{name}: {r:?}");
                assert!(seen.insert(r[0]), "{name}: repeated {}", r[0]);
                let holes = r[0].matches("{}").count();
                for c in &r[1..] {
                    assert!(!c.is_empty() && c.matches("{}").count() == holes || r[0].ends_with(" {}") && c.matches("{}").count() + 1 == holes, "{name}: {c}");
                    assert!(!polish(c), "{name}: {c}");
                }
            }
        }
        // script texts must not contain quotes that PowerShell treats as the end of a string
        for r in rows(LIBRARY).filter(|r| r.len() == 4) { for c in &r[1..] { assert!(!c.contains('"') && !c.contains(['‘', '’']) , "{c}"); } }
    }

    #[test]
    fn whole_parts_and_templates() {
        assert_eq!(to(Lang::En, "Wolne jest 56 % RAM-u."), "56 % of RAM is free.");
        assert_eq!(to(Lang::De, "Wolne jest 56 % RAM-u."), "56 % RAM frei.");
        assert_eq!(to(Lang::Es, "Last: 20.12.2026 13:37"), "Último: 20.12.2026 13:37");
        assert_eq!(to(Lang::De, "Check again · about 25 s"), "Erneut prüfen · etwa 25 s");
        assert_eq!(to(Lang::De, "Fine: 55 of 57 · 20.12.2026 14:06"), "In Ordnung: 55 von 57 · 20.12.2026 14:06");
        assert_eq!(to(Lang::En, "✔ TRIM jest włączony.\n⚠ Shadery gier zajmują 17.7 GB."), "✔ TRIM is on.\n⚠ Game shaders take 17.7 GB.");
        assert_eq!(to(Lang::En, "TRIM jest włączony. Windows jest aktualny."), "TRIM is on. Windows is up to date.");
        assert_eq!(to(Lang::Es, "{} 5 s".trim_start_matches("{} ")), "5 s");
        assert_eq!(to(Lang::Es, "Lowest ping: Poland (Warsaw), 39 ms. Weakest connection: Bahrain."), "Ping más bajo: Polonia (Varsovia), 39 ms. Conexión más débil: Baréin.");
        for same in ["C:\\Users\\A\\x.txt", "NVIDIA GeForce RTX 5060 Ti", "20.12.2026 13:37", "cs2.exe"] { assert_eq!(to(Lang::De, same), same); }
    }

    #[test]
    fn scripts_change_only_texts() {
        let code = "# Przywrócono: x\n$a = 'Kosz jest pusty.'; \"Kopia plików: $(if ($fh) { 'Historia plików' } else { \"$x\" }).\" # xyz\nGet-Item 'nieznane' \"Dysk ${s}: $gb GB wolnego ($p %).\"\n@'\n\"Kosz jest pusty.\"\n'@\n";
        let want = "# Restored: x\n$a = 'The Recycle Bin is empty.'; \"File backup: $(if ($fh) { 'File History' } else { \"$x\" }).\" # xyz\nGet-Item 'nieznane' \"Drive ${s}: $gb GB free ($p %).\"\n@'\n\"Kosz jest pusty.\"\n'@\n";
        assert_eq!(script(code, Lang::En), want);
        assert_eq!(script(code, Lang::Pl), code);
        assert!(script("'Windows nie zapisał ustawienia.'", Lang::En).contains("didn''t"));
    }

    /// No Polish is left in the library, the scripts or the tweaks in any other language.
    #[test]
    fn library_is_fully_translated() {
        let (mut left, mut code_left) = (std::collections::BTreeSet::new(), std::collections::BTreeSet::new());
        for l in [Lang::En, Lang::De, Lang::Es] {
            let mut check = |s: &str| { let t = to(l, s); if polish(&t) || t == s && l == Lang::En && s.contains(' ') { left.insert(format!("{} {s}", l.code())); } };
            for i in crate::optimization_catalog::catalog() { check(i.title); }
            for s in crate::scripts::all() {
                check(s.about);
                check(s.title());
                if let Some(w) = s.warning { check(w); }
                for h in &s.hints { check(h); }
                for undo in [false, true] { for line in script(&s.source(undo), l).lines().filter(|x| polish(x)) { code_left.insert(format!("{} {}: {line}", l.code(), s.id)); } }
            }
            for h in crate::all_hints_with_text() { check(&h.0); check(&h.1); }
        }
        left.extend(code_left);
        assert!(left.is_empty(), "{} left:\n{}", left.len(), left.into_iter().collect::<Vec<_>>().join("\n"));
    }

    /// English texts of the tweaks exist in the other languages.
    #[test]
    fn tweaks_are_translated() {
        for t in crate::tweaks::defs::all() {
            for s in [Some(t.title(true)), Some(t.description(true)), t.warning(true)].into_iter().flatten() {
                for l in [Lang::De, Lang::Es] { assert_ne!(to(l, s), s, "{}", t.id); }
            }
        }
    }

    /// Lists texts that stay the same: `NEXUS_TEXTS=<file> cargo test -- --ignored --nocapture missing_texts`.
    #[test]
    #[ignore]
    fn missing_texts() {
        let (file, l) = (std::env::var("NEXUS_TEXTS").unwrap(), Lang::from_code(&std::env::var("NEXUS_LANG").unwrap()).unwrap());
        for line in std::fs::read_to_string(file).unwrap().lines().filter(|l| !l.starts_with("##")) {
            let s = line.replace("\\n", "\n").replace("\\\\", "\\").replace("\\\"", "\"").replace("{}", "7");
            if to(l, &s) == s { println!("MISS {line}"); }
        }
    }
}
