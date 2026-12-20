//! DNS Switcher: adapters, presets, a benchmark of real DNS queries, and changing the servers of an adapter.
use crate::tweaks::{defs::{Hive, RegValue}, engine::DnsSystem, state::DnsServers, system::{system32, System, Windows}};
use serde::Deserialize;
use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket},
    sync::{atomic::{AtomicUsize, Ordering}, mpsc::Sender, OnceLock},
    time::{Duration, Instant},
};

// ───────────────────────────── presets ─────────────────────────────
#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct Preset {
    pub name: String,
    /// none · security · family · ads
    pub filter: String,
    #[serde(flatten)]
    pub servers: DnsServers,
}
#[derive(Deserialize)]
struct File { presets: Vec<Preset> }

/// Built-in list. Addresses were checked against the providers' published lists (see `assets/dns-presets.json`).
pub fn presets() -> &'static [Preset] {
    static P: OnceLock<Vec<Preset>> = OnceLock::new();
    P.get_or_init(|| serde_json::from_str::<File>(include_str!("../assets/dns-presets.json")).expect("assets/dns-presets.json is valid (covered by a test)").presets)
}

// ───────────────────────────── adapters ─────────────────────────────
#[derive(Clone, PartialEq, Debug, Deserialize)]
pub struct Adapter {
    pub name: String,
    pub description: String,
    pub guid: String,
    /// Servers in use right now, manual or from the router.
    pub current: Vec<IpAddr>,
    /// Has a route to the IPv6 internet.
    pub ipv6: bool,
    pub gateway: bool,
    pub router: Option<Ipv4Addr>,
}

/// Connected adapters, the one with internet access first. Takes about a second; call it off the UI thread.
pub fn adapters() -> Result<Vec<Adapter>, String> {
    let script = "[Console]::OutputEncoding=[Text.Encoding]::UTF8; $ErrorActionPreference='Stop'; \
        $l=@(Get-NetAdapter | Where-Object Status -eq 'Up' | ForEach-Object { $i=$_.ifIndex; $s=@(Get-DnsClientServerAddress -InterfaceIndex $i -ErrorAction SilentlyContinue | ForEach-Object { $_.ServerAddresses } | Where-Object { $_ -and $_ -notlike 'fec0:*' -and $_ -notlike '*%*' }); \
        [pscustomobject]@{ name=$_.Name; description=$_.InterfaceDescription; guid=$_.InterfaceGuid; current=$s; ipv6=[bool](Get-NetRoute -InterfaceIndex $i -DestinationPrefix '::/0' -ErrorAction SilentlyContinue); gateway=[bool](Get-NetRoute -InterfaceIndex $i -DestinationPrefix '0.0.0.0/0' -ErrorAction SilentlyContinue); router=(Get-NetRoute -InterfaceIndex $i -DestinationPrefix '0.0.0.0/0' -ErrorAction SilentlyContinue | Select-Object -First 1).NextHop } }); \
        ConvertTo-Json -InputObject $l -Compress -Depth 3";
    let out = crate::powershell_command().args(["-NoProfile", "-NonInteractive", "-Command", script]).output().map_err(|e| e.to_string())?;
    if !out.status.success() { return Err("Nie można odczytać kart sieciowych.".into()); }
    let mut v: Vec<Adapter> = serde_json::from_str(String::from_utf8_lossy(&out.stdout).trim().trim_start_matches('\u{feff}')).map_err(|e| format!("Nie można odczytać kart sieciowych: {e}"))?;
    v.sort_by_key(|a| !a.gateway);
    Ok(v)
}

/// Reads the manual DNS settings from the registry and changes them through `netsh`.
pub struct WindowsDns;

fn valid_guid(g: &str) -> bool {
    g.len() == 38 && g.starts_with('{') && g.ends_with('}') && g[1..37].chars().enumerate().all(|(i, c)| if [8, 13, 18, 23].contains(&i) { c == '-' } else { c.is_ascii_hexdigit() })
}

impl DnsSystem for WindowsDns {
    fn read_dns(&self, guid: &str) -> Result<DnsServers, String> {
        if !valid_guid(guid) { return Err("Nieprawidłowa karta sieciowa.".into()); }
        let read = |proto: &str| -> Result<String, String> {
            match Windows::default().read_raw(Hive::Hklm, &format!("SYSTEM\\CurrentControlSet\\Services\\{proto}\\Parameters\\Interfaces\\{guid}"), "NameServer")? {
                RegValue::String { value } => Ok(value),
                _ => Ok(String::new()),
            }
        };
        fn list<T: std::str::FromStr>(s: &str) -> Vec<T> { s.split([',', ' ']).filter_map(|a| a.trim().parse().ok()).collect() }
        Ok(DnsServers { ipv4: list::<Ipv4Addr>(&read("Tcpip")?), ipv6: list::<Ipv6Addr>(&read("Tcpip6")?) })
    }

    fn write_dns(&self, guid: &str, s: &DnsServers) -> Result<(), String> {
        let index = interface_index(guid).ok_or("Nie znaleziono karty sieciowej.")?;
        let old = self.read_dns(guid)?;
        if old.ipv4 != s.ipv4 { netsh_set("ipv4", index, &s.ipv4.iter().map(|a| a.to_string()).collect::<Vec<_>>())?; }
        if old.ipv6 != s.ipv6 { netsh_set("ipv6", index, &s.ipv6.iter().map(|a| a.to_string()).collect::<Vec<_>>())?; }
        let _ = flush();
        Ok(())
    }
}

fn netsh_set(family: &str, index: u32, servers: &[String]) -> Result<(), String> {
    let run = |args: &[&str]| -> Result<(), String> {
        let out = crate::hidden_command(system32("netsh.exe")).args(["interface", family]).args(args).output().map_err(|e| e.to_string())?;
        if out.status.success() { Ok(()) } else { Err("netsh nie zmienił ustawień DNS.".into()) }
    };
    let name = format!("name={index}");
    let Some((first, rest)) = servers.split_first() else { return run(&["set", "dnsservers", &name, "source=dhcp"]) };
    run(&["set", "dnsservers", &name, "source=static", &format!("address={first}"), "validate=no"])?;
    for (i, s) in rest.iter().enumerate() { run(&["add", "dnsservers", &name, &format!("address={s}"), &format!("index={}", i + 2), "validate=no"])?; }
    Ok(())
}

fn interface_index(guid: &str) -> Option<u32> {
    use windows_sys::{core::GUID, Win32::NetworkManagement::{IpHelper::{ConvertInterfaceGuidToLuid, ConvertInterfaceLuidToIndex}, Ndis::NET_LUID_LH}};
    if !valid_guid(guid) { return None; }
    let g = GUID::from_u128(u128::from_str_radix(&guid.replace(['{', '}', '-'], ""), 16).ok()?);
    let mut index = 0u32;
    // SAFETY: plain out-parameters; both calls report failure through their return value.
    unsafe {
        let mut luid: NET_LUID_LH = std::mem::zeroed();
        if ConvertInterfaceGuidToLuid(&g, &mut luid) != 0 || ConvertInterfaceLuidToIndex(&luid, &mut index) != 0 { return None; }
    }
    Some(index)
}

pub fn flush() -> Result<(), String> {
    let out = crate::hidden_command(system32("ipconfig.exe")).arg("/flushdns").output().map_err(|e| e.to_string())?;
    if out.status.success() { Ok(()) } else { Err("Nie udało się wyczyścić pamięci DNS.".into()) }
}

// ───────────────────────────── benchmark ─────────────────────────────
const NAMES: [&str; 4] = ["www.google.com", "www.microsoft.com", "www.wikipedia.org", "github.com"];
const ROUNDS: usize = 3;
const TIMEOUT: Duration = Duration::from_millis(900);

/// Timing of one server address. `median_ms: None` = it never answered.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Timing { pub median_ms: Option<f32>, pub timeouts: u32, pub queries: u32 }

#[derive(Clone, PartialEq, Debug)]
pub struct Bench { pub index: usize, pub ipv4: Option<Timing>, pub ipv6: Option<Timing> }
impl Bench {
    pub fn score(&self) -> Option<f32> { self.ipv4.and_then(|t| t.median_ms) }
    /// Fast and dependable: at most one lost query.
    pub fn reliable(&self) -> bool { self.score().is_some() && self.ipv4.is_some_and(|t| t.timeouts <= 1) }
}

fn query(id: u16, name: &str) -> Vec<u8> {
    let mut p = vec![(id >> 8) as u8, id as u8, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0]; // recursion desired, one question
    for label in name.split('.') { p.push(label.len() as u8); p.extend_from_slice(label.as_bytes()); }
    p.extend_from_slice(&[0, 0, 1, 0, 1]); // root, type A, class IN
    p
}
/// A genuine answer to our question: same id, response bit, no error, at least one record.
fn answers(id: u16, sent: &[u8], r: &[u8]) -> bool {
    r.len() >= sent.len() && r[..2] == id.to_be_bytes() && r[2] & 0x80 != 0 && r[3] & 0x0f == 0 && (r[6], r[7]) != (0, 0) && r[12..sent.len()].eq_ignore_ascii_case(&sent[12..])
}

/// Response time of one real query; `None` on timeout, error or a wrong answer.
fn ask(server: SocketAddr, name: &str, id: u16) -> Option<f32> {
    let s = UdpSocket::bind(if server.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" }).ok()?;
    s.connect(server).ok()?;
    let q = query(id, name);
    let t = Instant::now();
    s.send(&q).ok()?;
    let mut buf = [0u8; 1500];
    loop {
        let left = TIMEOUT.checked_sub(t.elapsed()).filter(|d| !d.is_zero())?;
        s.set_read_timeout(Some(left)).ok()?;
        let n = s.recv(&mut buf).ok()?;
        if n >= 2 && buf[..2] == id.to_be_bytes() { return answers(id, &q, &buf[..n]).then(|| t.elapsed().as_secs_f32() * 1000.0); }
    }
}

fn median(v: &mut [f32]) -> Option<f32> {
    v.sort_by(f32::total_cmp);
    let n = v.len();
    if n == 0 { None } else if n % 2 == 1 { Some(v[n / 2]) } else { Some((v[n / 2 - 1] + v[n / 2]) / 2.0) }
}

/// Asks `server` for several names a few times. A server that misses the first three queries is skipped.
pub fn measure(server: SocketAddr) -> Timing {
    let (mut ok, mut timeouts, mut queries) = (vec![], 0, 0);
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(7);
    for i in 0..ROUNDS * NAMES.len() {
        queries += 1;
        match ask(server, NAMES[i % NAMES.len()], (seed as u16).wrapping_add(i as u16 * 257)) { Some(ms) => ok.push(ms), None => timeouts += 1 }
        if ok.is_empty() && timeouts == 3 { break; }
    }
    Timing { median_ms: median(&mut ok), timeouts, queries }
}

/// Does any of these servers answer? Checked before switching to them.
pub fn answers_any<A: Copy + Into<IpAddr>>(servers: &[A]) -> bool {
    servers.iter().any(|a| (0..2).any(|i| ask(SocketAddr::new((*a).into(), 53), NAMES[i], 0x4e58 + i as u16).is_some()))
}

/// Measures every list entry on four threads and sends each result as soon as it is ready.
pub fn benchmark(list: Vec<DnsServers>, ipv6: bool, tx: Sender<Bench>) {
    let next = AtomicUsize::new(0);
    std::thread::scope(|sc| {
        for _ in 0..4 {
            let (next, list, tx) = (&next, &list, tx.clone());
            sc.spawn(move || loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some(s) = list.get(index) else { break };
                let v4 = s.ipv4.first().map(|a| measure(SocketAddr::new((*a).into(), 53)));
                let v6 = s.ipv6.first().filter(|_| ipv6).map(|a| measure(SocketAddr::new((*a).into(), 53)));
                if tx.send(Bench { index, ipv4: v4, ipv6: v6 }).is_err() { break; }
            });
        }
    });
}

/// Indexes from fastest to slowest; servers that lose queries come after dependable ones, silent ones last.
pub fn ranking(r: &[Bench]) -> Vec<usize> {
    let mut v: Vec<&Bench> = r.iter().collect();
    v.sort_by(|a, b| b.reliable().cmp(&a.reliable()).then(a.score().unwrap_or(f32::MAX).total_cmp(&b.score().unwrap_or(f32::MAX))));
    v.into_iter().map(|b| b.index).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presets_are_valid() {
        let p = presets();
        assert!(p.len() >= 16);
        let mut seen = std::collections::HashSet::new();
        for x in p {
            assert_eq!(x.servers.ipv4.len(), 2, "{}", x.name);
            assert!(["none", "security", "family", "ads"].contains(&x.filter.as_str()));
            assert!(seen.insert(x.servers.ipv4.clone()), "{} is listed twice", x.name);
        }
    }
    #[test]
    fn median_and_ranking() {
        assert_eq!(median(&mut [9.0, 1.0, 5.0]), Some(5.0));
        assert_eq!(median(&mut [4.0, 2.0]), Some(3.0));
        assert_eq!(median(&mut []), None);
        let b = |index, ms, timeouts| Bench { index, ipv4: Some(Timing { median_ms: ms, timeouts, queries: 12 }), ipv6: None };
        assert_eq!(ranking(&[b(0, Some(20.0), 0), b(1, None, 3), b(2, Some(5.0), 4), b(3, Some(12.0), 1)]), [3, 0, 2, 1]);
    }
    #[test]
    fn guid_check() {
        assert!(valid_guid("{6E1F4C2A-9B37-4D58-A0C4-3E2B7F91D5A8}"));
        assert!(!valid_guid("{6E1F4C2A-9B37-4D58-A0C4-3E2B7F91D5A8}\\..") && !valid_guid("ąąąąąąąąąąąąąąąąąąą"));
    }
    /// A local stand-in resolver: answers correctly, or stays silent.
    fn server(answer: bool) -> SocketAddr {
        let s = UdpSocket::bind("127.0.0.1:0").unwrap();
        let a = s.local_addr().unwrap();
        std::thread::spawn(move || {
            let mut b = [0u8; 600];
            while let Ok((n, from)) = s.recv_from(&mut b) {
                if answer { let mut r = b[..n].to_vec(); r[2] |= 0x80; r[7] = 1; r.extend_from_slice(&[0; 16]); let _ = s.send_to(&r, from); }
            }
        });
        a
    }
    #[test]
    fn measures_real_queries_and_skips_silent_servers() {
        let t = measure(server(true));
        assert_eq!((t.timeouts, t.queries), (0, 12));
        assert!(t.median_ms.unwrap() < 500.0);
        let t = measure(server(false));
        assert_eq!(t, Timing { median_ms: None, timeouts: 3, queries: 3 });
    }
}
