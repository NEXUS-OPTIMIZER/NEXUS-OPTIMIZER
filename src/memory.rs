//! Compacts RAM the way the "Free up memory" buttons of PC makers do: asks Windows to take back from every program the
//! memory it isn't using right now (`EmptyWorkingSet`). Nothing is closed and nothing is lost: a page that is needed
//! again comes back by itself. It only runs when the user asks, and games are left alone.
use windows_sys::Win32::{
    Foundation::CloseHandle,
    System::{
        ProcessStatus::K32EmptyWorkingSet,
        SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
        Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA},
    },
};

/// Left alone: anti-cheats don't like other programs opening them.
const SKIP: [&str; 9] = ["easyanticheat", "beservice", "bedaisy", "vgc.exe", "vgtray", "faceit", "eaanticheat", "gameguard", "ricochet"];

/// RAM in use, in bytes: what Task Manager calls "In use".
pub fn used() -> u64 {
    // SAFETY: a plain structure with its size set, filled by the call.
    unsafe {
        let mut m: MEMORYSTATUSEX = std::mem::zeroed();
        m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut m) == 0 { return 0; }
        m.ullTotalPhys - m.ullAvailPhys
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Done {
    pub before: u64,
    pub after: u64,
    /// Programs that gave memory back.
    pub programs: usize,
    /// Programs Windows didn't let NEXUS touch, mostly parts of the system.
    pub refused: usize,
}
impl Done { pub fn freed(&self) -> u64 { self.before.saturating_sub(self.after) } }

/// Folders of game shops. Taking memory from a running game would make it stutter.
const GAMES: [&str; 7] = ["\\ubisoft game launcher\\games\\", "\\steamapps\\common\\", "\\epic games\\", "\\riot games\\", "\\xboxgames\\", "\\ea games\\", "\\gog games\\"];
fn is_game(path: &str) -> bool { let p = path.to_ascii_lowercase(); GAMES.iter().any(|g| p.contains(g)) }

/// `name` in lower case.
fn left_alone(name: &str) -> bool { SKIP.iter().any(|s| name.contains(s)) }

/// Asks every program for the memory it doesn't use, then measures again.
pub fn compact() -> Result<Done, String> {
    let before = used();
    let list = crate::games::process_list();
    if before == 0 || list.is_empty() { return Err("Windows nie podał listy programów.".into()); }
    let (mut programs, mut refused) = (0, 0);
    // 0 and 4 are Windows itself
    for (pid, name) in list.iter().filter(|(p, _)| *p > 4) {
        if left_alone(name) || crate::agent::exe_of(*pid).is_some_and(|p| is_game(&p)) { continue; }
        // SAFETY: the handle is checked and closed once; the call only trims the working set.
        let ok = unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA, 0, *pid);
            !h.is_null() && { let r = K32EmptyWorkingSet(h) != 0; CloseHandle(h); r }
        };
        if ok { programs += 1 } else { refused += 1 }
    }
    // Windows puts the memory away over several seconds: wait until the number stops falling
    let (mut after, mut still) = (used(), 0);
    for _ in 0..30 {
        std::thread::sleep(std::time::Duration::from_millis(500));
        let now = used();
        if now + (32 << 20) < after { still = 0 } else { still += 1 }
        after = after.min(now);
        if still >= 6 { break; }
    }
    Ok(Done { before, after, programs, refused })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_and_programs_are_seen() {
        assert!(used() > 100 << 20);
        let me = std::process::id();
        assert!(crate::games::process_list().iter().any(|(p, _)| *p == me));
    }

    #[test]
    fn games_and_anticheats_are_left_alone() {
        assert!(left_alone("easyanticheat_eos.exe") && left_alone("beservice.exe") && left_alone("vgc.exe") && left_alone("faceitservice.exe"));
        assert!(is_game(r"D:\SteamLibrary\steamapps\common\Counter-Strike 2\game\bin\win64\cs2.exe") && !is_game(r"C:\Program Files (x86)\Steam\steam.exe"));
        assert!(!left_alone("discord.exe") && !left_alone("opera.exe"));
    }

    #[test]
    fn a_result_never_goes_below_zero() {
        assert_eq!(Done { before: 5, after: 9, programs: 1, refused: 0 }.freed(), 0);
    }

    /// Runs it on this PC and shows how the memory comes back: `cargo test measure_compacting -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn measure_compacting() {
        let gb = |b: u64| b as f64 / 1_073_741_824.0;
        let t = std::time::Instant::now();
        let d = compact().unwrap();
        println!("{:.2} -> {:.2} GB, programs {}, refused {}, {:.1} s", gb(d.before), gb(d.after), d.programs, d.refused, t.elapsed().as_secs_f32());
        for s in [10, 20, 25] { std::thread::sleep(std::time::Duration::from_secs(s)); println!("+{:.0} s: {:.2} GB", t.elapsed().as_secs_f32(), gb(used())); }
    }
}
