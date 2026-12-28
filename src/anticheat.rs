//! Will the anti-cheat of a game let this computer in: what each one asks for, and what Windows says about it here.
//! Only reads. Requirements come from the companies themselves, checked in December 2026:
//! - FACEIT: support.faceit.com, "Windows Security Requirements FAQ" (Windows 11 from 14 October 2026, TPM 2.0 and
//!   Secure Boot for all from 25 November 2025, IOMMU and VBS above 3000 Elo, extended step by step),
//! - Riot: support.riotgames.com, "Vanguard Security Requirements" and "VAN: RESTRICTION",
//! - EA: ea.com, "Get Ready for Battlefield 6",
//! - Activision: support.activision.com, "Trusted Platform Module and Secure Boot",
//! - Epic: fortnite.com, "New Fortnite Anti-Cheat PC Requirements" (tournaments, from 19 February 2026).

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Need { SecureBoot, Tpm2, Windows11, Iommu, Vbs }
impl Need {
    pub fn name(self) -> &'static str { match self { Need::SecureBoot => "Secure Boot", Need::Tpm2 => "TPM 2.0", Need::Windows11 => "Windows 11", Need::Iommu => "IOMMU", Need::Vbs => "VBS" } }
}
pub const ALL: [Need; 5] = [Need::SecureBoot, Need::Tpm2, Need::Iommu, Need::Vbs, Need::Windows11];

/// What Windows says about this computer. `None` means that it didn't tell.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Pc {
    pub build: u32,
    pub secure_boot: Option<bool>,
    pub tpm2: Option<bool>,
    pub iommu: Option<bool>,
    pub vbs: Option<bool>,
    /// Memory integrity.
    pub hvci: Option<bool>,
    /// Windows was installed in the old BIOS mode, where Secure Boot can't simply be turned on.
    pub legacy: bool,
}
impl Pc {
    pub fn has(&self, n: Need) -> Option<bool> {
        match n { Need::SecureBoot => self.secure_boot, Need::Tpm2 => self.tpm2, Need::Iommu => self.iommu, Need::Vbs => self.vbs, Need::Windows11 => (self.build > 0).then_some(self.build >= 22_000) }
    }
    /// Riot's driver can stay off until a game starts (Windows 11 25H2 with everything on).
    pub fn vanguard_on_demand(&self) -> bool { self.build >= 26_200 && self.hvci == Some(true) && ALL.iter().all(|n| self.has(*n) == Some(true)) }
}

pub struct Game {
    pub name: &'static str,
    pub icon: &'static str,
    /// Needed by everyone who plays.
    pub must: &'static [Need],
    /// Needed only by some players or in some modes.
    pub some: &'static [Need],
    /// Who that is, Polish and English.
    pub who: (&'static str, &'static str),
    /// Windows 10 is let in without any of this.
    pub free_on_10: bool,
}
use Need::*;
pub const GAMES: [Game; 5] = [
    Game { name: "FACEIT (CS2)", icon: "🎯", must: &[Windows11, SecureBoot, Tpm2], some: &[Iommu, Vbs], who: ("IOMMU i VBS: powyżej 3000 Elo, u innych graczy wprowadzane etapami.", "IOMMU and VBS: above 3000 Elo, and step by step for other players."), free_on_10: false },
    Game { name: "VALORANT, League of Legends", icon: "🛡", must: &[SecureBoot, Tpm2], some: &[Iommu, Vbs], who: ("IOMMU i VBS: tylko gdy Vanguard sam o nie poprosi.", "IOMMU and VBS: only when Vanguard itself asks for them."), free_on_10: true },
    Game { name: "Battlefield 6", icon: "💥", must: &[SecureBoot, Tpm2], some: &[], who: ("", ""), free_on_10: false },
    Game { name: "Call of Duty: Black Ops 7, Modern Warfare 4, Warzone", icon: "🎖", must: &[SecureBoot, Tpm2], some: &[], who: ("", ""), free_on_10: false },
    Game { name: "Fortnite", icon: "🏆", must: &[], some: &[SecureBoot, Tpm2, Iommu], who: ("Tylko turnieje. Zwykłe mecze działają bez tego.", "Only tournaments. Normal matches work without it."), free_on_10: false },
];

#[derive(Clone, PartialEq, Debug)]
pub enum Verdict { /** Everything is on. */ Ready, /** It lets in, but some players or modes need more. */ Partly(Vec<Need>), /** The game won't start or won't let into a match. */ Missing(Vec<Need>), /** Windows didn't tell enough. */ Unknown }
pub fn verdict(g: &Game, pc: &Pc) -> Verdict {
    let must: &[Need] = if g.free_on_10 && pc.has(Windows11) == Some(false) { &[] } else { g.must };
    let without = |l: &[Need]| l.iter().copied().filter(|n| pc.has(*n) == Some(false)).collect::<Vec<_>>();
    let missing = without(must);
    if !missing.is_empty() { return Verdict::Missing(missing); }
    if must.iter().any(|n| pc.has(*n).is_none()) { return Verdict::Unknown; }
    let more = without(g.some);
    if !more.is_empty() { return Verdict::Partly(more); }
    if g.some.iter().any(|n| pc.has(*n).is_none()) { Verdict::Unknown } else { Verdict::Ready }
}

/// `status|running services|available properties` from Win32_DeviceGuard. A running secure kernel is 2, memory
/// integrity is service 2, and property 3 means that Windows sees the IOMMU (protection against DMA).
fn device_guard(text: &str) -> Option<(bool, bool, bool)> {
    let mut p = text.trim().split('|');
    let (status, running, available) = (p.next()?.trim().parse::<u32>().ok()?, p.next()?, p.next()?);
    let any = |list: &str, n: &str| list.split(',').any(|v| v.trim() == n);
    Some((status == 2, any(running, "2"), any(available, "3")))
}

/// Asks Windows. Takes about half a second, so call it off the UI thread.
pub fn read() -> Pc {
    use windows_sys::Win32::System::{SystemInformation::{FirmwareTypeBios, GetFirmwareType}, TpmBaseServices::{Tbsi_GetDeviceInfo, TPM_DEVICE_INFO}};
    use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let mut firmware = 0;
    // SAFETY: a valid pointer to a number.
    let legacy = unsafe { GetFirmwareType(&mut firmware) } != 0 && firmware == FirmwareTypeBios;
    let secure_boot = hklm.open_subkey(r"SYSTEM\CurrentControlSet\Control\SecureBoot\State").and_then(|k| k.get_value::<u32, _>("UEFISecureBootEnabled")).ok().map(|v| v == 1);
    let mut t = TPM_DEVICE_INFO { structVersion: 1, tpmVersion: 0, tpmInterfaceType: 0, tpmImpRevision: 0 };
    // SAFETY: the size and the structure match. Windows fills it in or returns an error.
    let r = unsafe { Tbsi_GetDeviceInfo(std::mem::size_of::<TPM_DEVICE_INFO>() as u32, (&raw mut t).cast()) };
    const NOT_FOUND: u32 = 0x8028_400F;
    let tpm2 = match r { 0 => Some(t.tpmVersion == 2), NOT_FOUND => Some(false), _ => None };
    let guard = crate::scripts::powershell("$d = Get-CimInstance -Namespace root\\Microsoft\\Windows\\DeviceGuard -ClassName Win32_DeviceGuard -ErrorAction Stop; \"$($d.VirtualizationBasedSecurityStatus)|$($d.SecurityServicesRunning -join ',')|$($d.AvailableSecurityProperties -join ',')\"", false).ok().and_then(|t| device_guard(&t));
    let build = hklm.open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion").and_then(|k| k.get_value::<String, _>("CurrentBuildNumber")).ok().and_then(|b| b.parse().ok()).unwrap_or(0);
    // without UEFI there is no Secure Boot, even if Windows doesn't say so
    Pc { build, secure_boot: if legacy { Some(false) } else { secure_boot }, tpm2, vbs: guard.map(|g| g.0), hvci: guard.map(|g| g.1), iommu: guard.map(|g| g.2), legacy }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pc(build: u32, on: bool) -> Pc { let v = Some(on); Pc { build, secure_boot: v, tpm2: v, iommu: v, vbs: v, hvci: v, legacy: false } }
    fn all(pc: &Pc) -> Vec<Verdict> { GAMES.iter().map(|g| verdict(g, pc)).collect() }

    #[test]
    fn a_complete_pc_gets_everywhere() {
        assert!(all(&pc(26_200, true)).iter().all(|v| *v == Verdict::Ready));
        assert!(pc(26_200, true).vanguard_on_demand());
        assert!(!pc(26_100, true).vanguard_on_demand() && !Pc { hvci: Some(false), ..pc(26_200, true) }.vanguard_on_demand());
    }
    #[test]
    fn missing_things_are_named() {
        let p = Pc { iommu: Some(false), ..pc(26_200, true) };
        assert_eq!(all(&p), [Verdict::Partly(vec![Iommu]), Verdict::Partly(vec![Iommu]), Verdict::Ready, Verdict::Ready, Verdict::Partly(vec![Iommu])]);
        let p = Pc { secure_boot: Some(false), ..pc(26_200, true) };
        assert_eq!(all(&p), [Verdict::Missing(vec![SecureBoot]), Verdict::Missing(vec![SecureBoot]), Verdict::Missing(vec![SecureBoot]), Verdict::Missing(vec![SecureBoot]), Verdict::Partly(vec![SecureBoot])]);
    }
    #[test]
    fn windows_10() {
        let v = all(&pc(19_045, true));
        assert_eq!((&v[0], &v[1], &v[2]), (&Verdict::Missing(vec![Windows11]), &Verdict::Ready, &Verdict::Ready));
        // Vanguard lets Windows 10 in without Secure Boot and TPM
        assert_eq!(verdict(&GAMES[1], &pc(19_045, false)), Verdict::Partly(vec![Iommu, Vbs]));
    }
    #[test]
    fn nothing_is_promised_without_an_answer() {
        assert!(all(&Pc::default()).iter().all(|v| *v == Verdict::Unknown));
        assert_eq!(verdict(&GAMES[2], &Pc { tpm2: None, ..pc(26_200, true) }), Verdict::Unknown);
        // a known gap is worth saying even when the rest is unknown
        assert_eq!(verdict(&GAMES[2], &Pc { secure_boot: Some(false), build: 26_200, ..Pc::default() }), Verdict::Missing(vec![SecureBoot]));
    }
    #[test]
    fn answers_of_windows() {
        assert_eq!(device_guard("2|2|1,2,3,5,6,7\n"), Some((true, true, true)));
        assert_eq!(device_guard("0|0|1,2"), Some((false, false, false)));
        assert_eq!(device_guard("1||"), Some((false, false, false)));
        assert_eq!(device_guard("||"), None);
        assert_eq!(device_guard("Gotowe."), None);
    }
    #[test]
    #[ignore = "asks the Windows of this computer"]
    fn live() { let p = read(); println!("{p:?} {:?} on demand: {}", all(&p), p.vanguard_on_demand()); }
}
