//! Caches that Windows, drivers and Discord rebuild by themselves. Deleting is permanent, so the screen shows the
//! sizes first. Links and junctions are never followed, and files in use are skipped.
use std::path::{Path, PathBuf};

pub struct Cache {
    pub id: &'static str,
    pub icon: &'static str,
    title: [&'static str; 2],
    note: [&'static str; 2],
    /// Folders to empty; the folders themselves stay.
    roots: Vec<PathBuf>,
    /// Only files directly in the folder with this prefix and `.db`.
    prefix: Option<&'static str>,
    /// Must not be running while its cache is deleted.
    app: Option<&'static str>,
}
impl Cache {
    pub fn title(&self, en: bool) -> &'static str { self.title[en as usize] }
    pub fn note(&self, en: bool) -> &'static str { self.note[en as usize] }
    /// The same cleaning as a script.
    pub fn script(&self) -> String {
        let q = |p: &PathBuf| format!("'{}'", p.display().to_string().replace('\'', "''"));
        let mut o = format!("# {}\n$dirs = {}\n", self.title[0], self.roots.iter().map(q).collect::<Vec<_>>().join(",\n    "));
        if let Some(a) = self.app { o += &format!("if (Get-Process {a}* -ErrorAction SilentlyContinue) {{ throw '{}: zamknij program.' }}\n", self.title[0]); }
        match self.prefix {
            Some(p) => o += &format!("Get-ChildItem $dirs -File -Force -Filter '{p}*.db' -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue\n"),
            None => o += "Get-ChildItem $dirs -File -Recurse -Force -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue\n",
        }
        o
    }
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Size { pub files: u64, pub bytes: u64 }

pub fn all() -> Vec<Cache> {
    let dir = |v: &str| std::env::var_os(v).map(PathBuf::from).filter(|p| p.is_absolute());
    let under = |base: &Option<PathBuf>, subs: &[&str]| base.iter().flat_map(|b| subs.iter().map(|s| b.join(s))).collect::<Vec<_>>();
    let (local, roaming) = (dir("LOCALAPPDATA"), dir("APPDATA"));
    let low = dir("USERPROFILE").map(|p| p.join("AppData\\LocalLow"));
    let shader_note = ["Po wyczyszczeniu pierwsze uruchomienie gry może przycinać.", "After cleaning, the first launch of a game may stutter."];
    let mut gpu = under(&local, &["NVIDIA\\DXCache", "NVIDIA\\GLCache", "AMD\\DxCache", "AMD\\DxcCache", "AMD\\GLCache", "AMD\\VkCache"]);
    gpu.extend(under(&low, &["NVIDIA\\PerDriverVersion\\DXCache"]));
    let discord = ["discord", "discordptb", "discordcanary"].iter().flat_map(|d| under(&roaming, &[&format!("{d}\\Cache"), &format!("{d}\\Code Cache"), &format!("{d}\\GPUCache")])).collect();
    vec![
        Cache { id: "shaders_dx", icon: "🎮", title: ["Shadery DirectX", "DirectX shaders"], note: shader_note, roots: under(&local, &["D3DSCache"]), prefix: None, app: None },
        Cache { id: "shaders_gpu", icon: "🎛", title: ["Shadery NVIDIA i AMD", "NVIDIA and AMD shaders"], note: shader_note, roots: gpu, prefix: None, app: None },
        Cache { id: "thumbnails", icon: "🖼", title: ["Miniatury plików", "File thumbnails"], note: ["Windows utworzy je ponownie przy przeglądaniu folderów.", "Windows recreates them as you browse folders."], roots: under(&local, &["Microsoft\\Windows\\Explorer"]), prefix: Some("thumbcache_"), app: None },
        Cache { id: "discord", icon: "💬", title: ["Discord", "Discord"], note: ["Najpierw zamknij Discorda. Wiadomości i logowanie zostają.", "Close Discord first. Messages and sign-in stay."], roots: discord, prefix: None, app: Some("discord") },
    ]
}

/// Calls `f` for every plain file of the cache, deepest first, then removes folders left empty when `prune`.
fn walk(dir: &Path, prefix: Option<&str>, prune: bool, f: &mut dyn FnMut(&Path, u64)) {
    // a root that is itself a link could lead anywhere
    if !std::fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink()) { return; }
    let Ok(list) = std::fs::read_dir(dir) else { return };
    for e in list.flatten() {
        let Ok(m) = std::fs::symlink_metadata(e.path()) else { continue };
        if m.file_type().is_symlink() { continue; }
        if m.is_dir() {
            if prefix.is_some() { continue; }
            walk(&e.path(), None, prune, f);
            if prune { let _ = std::fs::remove_dir(e.path()); } // succeeds only when empty
        } else if m.is_file() {
            let name = e.file_name().to_string_lossy().to_lowercase();
            if prefix.is_none_or(|p| name.starts_with(p) && name.ends_with(".db")) { f(&e.path(), m.len()); }
        }
    }
}

pub fn size(c: &Cache) -> Size {
    let mut s = Size::default();
    for r in &c.roots { walk(r, c.prefix, false, &mut |_, n| { s.files += 1; s.bytes += n; }); }
    s
}

/// Returns what was deleted and how many files were in use.
pub fn clean(c: &Cache) -> Result<(Size, u64), String> {
    if let Some(app) = c.app {
        if crate::games::processes().iter().any(|p| p.starts_with(app)) { return Err("Discord działa. Zamknij go i spróbuj ponownie.".into()); }
    }
    let (mut done, mut skipped) = (Size::default(), 0);
    for r in &c.roots {
        walk(r, c.prefix, true, &mut |p, n| if std::fs::remove_file(p).is_ok() { done.files += 1; done.bytes += n; } else { skipped += 1; });
    }
    Ok((done, skipped))
}

pub fn show(bytes: u64) -> String {
    let mb = bytes as f64 / 1_048_576.0;
    if mb >= 1024.0 { format!("{:.1} GB", mb / 1024.0) } else if mb >= 10.0 { format!("{mb:.0} MB") } else { format!("{mb:.1} MB") }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cache(root: &Path, prefix: Option<&'static str>) -> Cache { Cache { id: "t", icon: "", title: ["", ""], note: ["", ""], roots: vec![root.into()], prefix, app: None } }
    #[test]
    fn cleans_only_inside_and_never_through_links() {
        let base = std::env::temp_dir().join(format!("nexus-cache-{}", std::process::id()));
        let (root, outside) = (base.join("cache"), base.join("outside"));
        std::fs::create_dir_all(root.join("a\\b")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(root.join("a\\b\\x.bin"), [0u8; 100]).unwrap();
        std::fs::write(root.join("y.bin"), [0u8; 50]).unwrap();
        std::fs::write(outside.join("keep.txt"), "x").unwrap();
        // a junction needs no special rights, unlike a symlink
        let made = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(root.join("link")).arg(&outside).output().unwrap().status.success();
        assert!(made);
        let c = cache(&root, None);
        assert_eq!(size(&c), Size { files: 2, bytes: 150 });
        assert_eq!(clean(&c).unwrap(), (Size { files: 2, bytes: 150 }, 0));
        assert!(outside.join("keep.txt").exists() && root.exists() && !root.join("a").exists());
        // a root that is a link itself is left alone
        assert_eq!(size(&cache(&root.join("link"), None)), Size::default());
        std::fs::remove_dir(root.join("link")).unwrap();
        std::fs::remove_dir_all(&base).unwrap();
    }
    #[test]
    fn thumbnails_leave_other_explorer_files() {
        let d = std::env::temp_dir().join(format!("nexus-thumb-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for n in ["thumbcache_96.db", "iconcache_96.db", "thumbcache.txt"] { std::fs::write(d.join(n), "1").unwrap(); }
        clean(&cache(&d, Some("thumbcache_"))).unwrap();
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 2);
        std::fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn every_root_is_absolute() { for c in all() { assert!(!c.roots.is_empty() && c.roots.iter().all(|r| r.is_absolute()), "{}", c.id); } }
}
