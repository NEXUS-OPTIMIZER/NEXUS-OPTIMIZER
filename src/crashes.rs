//! Blue screens and sudden restarts from the Windows log, explained in plain words.

/// What to look at first; the window turns it into a button.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Suspect { Memory, Processor, Graphics, Drivers, Disk, Power, Windows }

pub struct Meaning { pub code: u32, pub name: &'static str, pub pl: &'static str, pub en: &'static str, pub suspect: Suspect }
const fn m(code: u32, name: &'static str, suspect: Suspect, pl: &'static str, en: &'static str) -> Meaning { Meaning { code, name, pl, en, suspect } }

/// The codes that home computers really show.
pub const MEANINGS: [Meaning; 27] = [
    m(0x0A, "IRQL_NOT_LESS_OR_EQUAL", Suspect::Drivers, "Sterownik sięgnął do niewłaściwej pamięci. Zwykle winny jest sterownik, czasem niestabilny RAM.", "A driver touched the wrong memory. Usually a bad driver, sometimes unstable memory."),
    m(0x18, "REFERENCE_BY_POINTER", Suspect::Drivers, "Sterownik pomylił się w obsłudze pamięci. Zaktualizuj sterowniki.", "A driver made a mistake with memory. Update the drivers."),
    m(0x19, "BAD_POOL_HEADER", Suspect::Memory, "Uszkodzone dane w pamięci systemu. Sprawdź RAM, potem sterowniki.", "Damaged data in system memory. Check the memory, then the drivers."),
    m(0x1A, "MEMORY_MANAGEMENT", Suspect::Memory, "Błąd zarządzania pamięcią. Najczęściej niestabilny RAM lub profil XMP/EXPO.", "A memory management error. Most often unstable memory or an XMP/EXPO profile."),
    m(0x1E, "KMODE_EXCEPTION_NOT_HANDLED", Suspect::Drivers, "Sterownik wykonał niedozwoloną operację.", "A driver did something it must not do."),
    m(0x24, "NTFS_FILE_SYSTEM", Suspect::Disk, "Błąd systemu plików. Sprawdź dysk i jego kable.", "A file system error. Check the drive and its cables."),
    m(0x3B, "SYSTEM_SERVICE_EXCEPTION", Suspect::Drivers, "Błąd w usłudze systemowej, często przez sterownik karty graficznej.", "An error in a system service, often caused by the graphics driver."),
    m(0x50, "PAGE_FAULT_IN_NONPAGED_AREA", Suspect::Memory, "Windows nie znalazł danych w pamięci. Sprawdź RAM i ostatnio dodane sterowniki.", "Windows didn't find data in memory. Check the memory and recently added drivers."),
    m(0x7A, "KERNEL_DATA_INPAGE_ERROR", Suspect::Disk, "Nie udało się odczytać danych z dysku. Zrób kopię plików i sprawdź dysk.", "Data could not be read from the drive. Back up your files and check the drive."),
    m(0x7E, "SYSTEM_THREAD_EXCEPTION_NOT_HANDLED", Suspect::Drivers, "Sterownik przestał działać. Zaktualizuj go albo cofnij ostatnią aktualizację.", "A driver crashed. Update it, or go back to the previous version."),
    m(0x9F, "DRIVER_POWER_STATE_FAILURE", Suspect::Drivers, "Sterownik nie poradził sobie z uśpieniem lub wybudzeniem. Często sieć, Bluetooth lub USB.", "A driver failed during sleep or wake-up. Often network, Bluetooth or USB."),
    m(0xA0, "INTERNAL_POWER_ERROR", Suspect::Power, "Błąd zarządzania energią, zwykle przy usypianiu lub hibernacji.", "A power management error, usually around sleep or hibernation."),
    m(0xBE, "ATTEMPTED_WRITE_TO_READONLY_MEMORY", Suspect::Drivers, "Sterownik próbował zapisać zablokowaną pamięć.", "A driver tried to write to protected memory."),
    m(0xC2, "BAD_POOL_CALLER", Suspect::Drivers, "Sterownik źle poprosił o pamięć.", "A driver asked for memory in the wrong way."),
    m(0xC5, "DRIVER_CORRUPTED_EXPOOL", Suspect::Drivers, "Sterownik uszkodził pamięć systemu.", "A driver damaged system memory."),
    m(0xD1, "DRIVER_IRQL_NOT_LESS_OR_EQUAL", Suspect::Drivers, "Błąd sterownika, najczęściej karty sieciowej lub graficznej.", "A driver error, most often the network or graphics driver."),
    m(0xEF, "CRITICAL_PROCESS_DIED", Suspect::Windows, "Zatrzymał się ważny proces Windows. Napraw pliki systemowe i sprawdź dysk.", "An essential Windows process stopped. Repair the system files and check the drive."),
    m(0xF7, "DRIVER_OVERRAN_STACK_BUFFER", Suspect::Drivers, "Sterownik wyszedł poza swoją pamięć. Zaktualizuj sterowniki i przeskanuj komputer.", "A driver wrote past its memory. Update the drivers and scan the computer."),
    m(0x101, "CLOCK_WATCHDOG_TIMEOUT", Suspect::Processor, "Rdzeń procesora przestał odpowiadać. Cofnij podkręcanie i undervolting procesora.", "A processor core stopped responding. Undo the processor's overclock and undervolt."),
    m(0x113, "VIDEO_DXGKRNL_FATAL_ERROR", Suspect::Graphics, "Błąd grafiki. Zainstaluj sterownik karty od nowa.", "A graphics error. Reinstall the graphics driver."),
    m(0x116, "VIDEO_TDR_FAILURE", Suspect::Graphics, "Karta graficzna nie odpowiedziała na czas. Sterownik, podkręcanie karty, temperatura lub zasilacz.", "The graphics card didn't answer in time. Its driver, overclock, temperature or the power supply."),
    m(0x119, "VIDEO_SCHEDULER_INTERNAL_ERROR", Suspect::Graphics, "Karta graficzna zgłosiła błąd. Cofnij jej podkręcanie i zainstaluj sterownik od nowa.", "The graphics card reported an error. Undo its overclock and reinstall the driver."),
    m(0x124, "WHEA_UNCORRECTABLE_ERROR", Suspect::Processor, "Sprzęt zgłosił błąd nie do naprawienia. Zwykle napięcie lub podkręcanie procesora, przegrzanie, rzadziej RAM.", "The hardware reported an error it can't correct. Usually the processor's voltage or overclock, overheating, less often the memory."),
    m(0x133, "DPC_WATCHDOG_VIOLATION", Suspect::Drivers, "Sterownik zajął procesor zbyt długo. Często dysk lub karta sieciowa.", "A driver kept the processor busy for too long. Often storage or network."),
    m(0x139, "KERNEL_SECURITY_CHECK_FAILURE", Suspect::Memory, "Windows wykrył uszkodzone dane. Sprawdź RAM, potem sterowniki.", "Windows found damaged data. Check the memory, then the drivers."),
    m(0x154, "UNEXPECTED_STORE_EXCEPTION", Suspect::Disk, "Kłopot z odczytem danych z dysku lub pamięci. Zacznij od dysku.", "Trouble reading data from the drive or memory. Start with the drive."),
    m(0x1CA, "SYNTHETIC_WATCHDOG_TIMEOUT", Suspect::Processor, "Procesor przestał odpowiadać na czas. Cofnij podkręcanie i undervolting.", "The processor stopped answering in time. Undo overclocking and undervolting."),
];

pub const SUDDEN: (&str, &str) = ("Komputer zgasł lub zrestartował się bez niebieskiego ekranu. To zanik prądu, zasilacz, przegrzanie, przycisk Reset albo całkowite zawieszenie.", "The PC turned off or restarted without a blue screen: a power cut, the power supply, overheating, the Reset button or a complete freeze.");
pub const HELD: (&str, &str) = ("Komputer wyłączono przytrzymaniem przycisku zasilania, zwykle po zawieszeniu.", "The PC was turned off by holding the power button, usually after a freeze.");
pub const UNKNOWN: (&str, &str) = ("Rzadki kod. Zacznij od sterowników, potem sprawdź RAM.", "A rare code. Start with the drivers, then check the memory.");

#[derive(Clone, PartialEq, Debug)]
pub struct Crash { /** Local time, already formatted. */ pub at: String, /** `None` means that Windows recorded no blue screen. */ pub code: Option<u32>, pub button: bool }
impl Crash {
    pub fn meaning(&self) -> Option<&'static Meaning> { self.code.and_then(|c| MEANINGS.iter().find(|m| m.code == c)) }
    pub fn title(&self) -> String { match (self.code, self.meaning()) { (Some(_), Some(m)) => m.name.into(), (Some(c), None) => format!("0x{c:X}"), _ => String::new() } }
    pub fn about(&self, en: bool) -> &'static str {
        let pick = |(pl, e): (&'static str, &'static str)| if en { e } else { pl };
        match (self.meaning(), self.code) { (Some(m), _) => pick((m.pl, m.en)), (None, Some(_)) => pick(UNKNOWN), (None, None) => pick(if self.button { HELD } else { SUDDEN }) }
    }
    pub fn suspect(&self) -> Suspect { self.meaning().map_or(if self.code.is_some() { Suspect::Drivers } else { Suspect::Power }, |m| m.suspect) }
}

/// Lines of "sort key|local time|source|code|power button", newest first. Windows records one blue screen twice,
/// under both sources, so entries up to three minutes apart are one crash.
fn parse(text: &str) -> Vec<Crash> {
    let mut v: Vec<(i64, Crash)> = text.lines().filter_map(|l| {
        let f: Vec<&str> = l.trim().split('|').collect();
        let [secs, at, _, code, button] = f[..] else { return None };
        let code = code.trim().strip_prefix("0x").map_or_else(|| code.trim().parse().ok(), |h| u32::from_str_radix(h, 16).ok()).unwrap_or(0);
        Some((secs.parse().ok()?, Crash { at: at.into(), code: (code != 0).then_some(code), button: button.trim().parse::<u64>().unwrap_or(0) != 0 }))
    }).collect();
    v.sort_by_key(|(t, c)| (std::cmp::Reverse(*t), c.code.is_none()));
    let mut out: Vec<(i64, Crash)> = vec![];
    for (t, c) in v {
        match out.last_mut() { Some((last, kept)) if *last - t < 180 && (kept.code.is_none() || c.code.is_none() || kept.code == c.code) => { if kept.code.is_none() { kept.code = c.code; } } _ => out.push((t, c)) }
    }
    out.into_iter().map(|(_, c)| c).collect()
}

/// Crashes still in the Windows log, up to 30. Read only.
pub fn read() -> Result<Vec<Crash>, String> {
    let code = r#"[Console]::OutputEncoding=[Text.Encoding]::UTF8
function Show($e,$s,$c,$b){ "$([DateTimeOffset]::new($e.TimeCreated).ToUnixTimeSeconds())|$($e.TimeCreated.ToString('dd.MM.yyyy HH:mm'))|$s|$c|$b" }
Get-WinEvent -FilterHashtable @{LogName='System';ProviderName='Microsoft-Windows-WER-SystemErrorReporting';Id=1001} -MaxEvents 30 -EA SilentlyContinue | % { Show $_ 'W' (([string]$_.Properties[0].Value) -split ' ')[0] 0 }
Get-WinEvent -FilterHashtable @{LogName='System';ProviderName='Microsoft-Windows-Kernel-Power';Id=41} -MaxEvents 30 -EA SilentlyContinue | % { Show $_ 'K' $_.Properties[0].Value $_.Properties[6].Value }"#;
    let out = crate::powershell_command().args(["-NoProfile", "-NonInteractive", "-Command", code]).output().map_err(|e| e.to_string())?;
    let mut v = parse(&String::from_utf8_lossy(&out.stdout));
    v.truncate(30);
    Ok(v)
}
/// The same code at least this often is a pattern, not an accident.
pub const PATTERN: usize = 3;
pub fn pattern(list: &[Crash]) -> Option<(Suspect, usize)> {
    let count = |s: Suspect| list.iter().filter(|c| c.suspect() == s).count();
    [Suspect::Memory, Suspect::Processor, Suspect::Graphics, Suspect::Drivers, Suspect::Disk, Suspect::Power, Suspect::Windows].into_iter().map(|s| (s, count(s))).max_by_key(|x| x.1).filter(|x| x.1 >= PATTERN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_unique_and_explained() {
        let mut codes: Vec<u32> = MEANINGS.iter().map(|m| m.code).collect();
        codes.dedup();
        assert_eq!(codes.len(), MEANINGS.len());
        assert!(codes.is_sorted());
        assert!(MEANINGS.iter().all(|m| m.pl.ends_with('.') && m.en.ends_with('.')));
    }

    #[test]
    fn one_crash_in_two_entries_is_shown_once() {
        let v = parse("1000|a|K|292|0\n1060|b|W|0x00000124|0\n5000|c|K|0|0\n9000|d|K|0|133500000000000000\nbad line\n");
        assert_eq!(v, [Crash { at: "d".into(), code: None, button: true }, Crash { at: "c".into(), code: None, button: false }, Crash { at: "b".into(), code: Some(0x124), button: false }]);
        assert_eq!((v[0].about(false), v[1].about(true), v[2].suspect()), (HELD.0, SUDDEN.1, Suspect::Processor));
        // two different blue screens right after each other stay separate
        assert_eq!(parse("1000|a|W|0x1a|0\n1100|b|W|0x50|0").len(), 2);
        assert_eq!(Crash { at: String::new(), code: Some(0xDEAD), button: false }.title(), "0xDEAD");
        assert_eq!(pattern(&v), None);
    }

    /// `cargo test -- --ignored --nocapture crashes_here`
    #[test]
    #[ignore]
    fn crashes_here() { for c in read().unwrap() { println!("{} {} {}", c.at, c.title(), c.about(false)); } }
}
