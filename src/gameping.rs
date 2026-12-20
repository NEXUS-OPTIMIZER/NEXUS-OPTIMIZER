//! Game Ping Test: one measuring engine for every game in `game_servers.json`.
//!
//! Some publishers give addresses that can be measured (Valve, Epic). For the others this measures public hosts in the
//! same cities, which shows how the provider routes to each place, not the exact ping of a match. `Basis` says which.
use crate::nettest::{icmp, median, resolve, Cancel, Ping};
use serde::{Deserialize, Serialize};
use std::{
    net::{Ipv4Addr, SocketAddr, TcpStream},
    path::{Path, PathBuf},
    sync::{atomic::{AtomicUsize, Ordering}, Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};

const ATTEMPTS: usize = 5;
const PAUSE: Duration = Duration::from_millis(200);
const TIMEOUT: Duration = Duration::from_millis(1500);
const MAX_REGIONS: usize = 40;
const MAX_GAMES: usize = 20;
/// Places measured at the same time. More would compete with each other on a slow line and raise the results.
const WORKERS: usize = 8;
pub const MAX_OWN: usize = 20;
/// Id of the profile with the user's own addresses.
pub const CUSTOM: &str = "custom";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Method { Tcp, Http, Icmp }

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Endpoint { pub endpoint: String, #[serde(default = "https")] pub port: u16, pub method: Method }
fn https() -> u16 { 443 }

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Region {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub name_en: String,
    #[serde(default)]
    pub is_new: bool,
    /// Games that use this place, for a profile shared by several games.
    #[serde(default)]
    pub games: String,
    #[serde(flatten)]
    pub main: Endpoint,
    #[serde(default)]
    pub fallback: Vec<Endpoint>,
}
impl Region {
    pub fn title(&self, en: bool) -> &str { if en && !self.name_en.is_empty() { &self.name_en } else { &self.name } }
}

/// What the measured hosts have to do with the game.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Basis {
    /// The hosts belong to the game's publisher.
    Publisher,
    /// Other hosts in cities that the publisher names.
    #[default]
    City,
    /// Other hosts, and the cities aren't confirmed by the publisher.
    Unconfirmed,
}

#[derive(Clone, PartialEq, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    pub game_id: String,
    pub display_name: String,
    #[serde(default)]
    pub display_name_en: String,
    #[serde(default)]
    pub basis: Basis,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub note_en: String,
    pub regions: Vec<Region>,
}
impl Game {
    pub fn title(&self, en: bool) -> &str { if en && !self.display_name_en.is_empty() { &self.display_name_en } else { &self.display_name } }
    pub fn note(&self, en: bool) -> &str { if en && !self.note_en.is_empty() { &self.note_en } else { &self.note } }
}

#[derive(Deserialize)]
struct File { games: Vec<Game> }

const BUILT_IN: &str = include_str!("../assets/game_servers.json");
/// The user's copy. It exists only after "Edit list", so built-in updates reach everyone else.
pub fn user_file() -> PathBuf { crate::install::app_data_dir().join("game_servers.json") }
pub fn own_file() -> PathBuf { crate::install::app_data_dir().join("own_servers.json") }

fn valid_host(h: &str) -> bool { !h.is_empty() && h.len() <= 253 && h.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-') }

fn parse(text: &str) -> Result<Vec<Game>, String> {
    let f: File = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| format!("wiersz {}: {e}", e.line()))?;
    if f.games.is_empty() || f.games.len() > MAX_GAMES { return Err(format!("lista musi mieć od 1 do {MAX_GAMES} gier")); }
    for (i, g) in f.games.iter().enumerate() {
        if g.game_id.is_empty() || g.game_id == CUSTOM || f.games[..i].iter().any(|o| o.game_id == g.game_id) { return Err(format!("gameId „{}” jest puste, zajęte albo się powtarza", g.game_id)); }
        if g.regions.is_empty() || g.regions.len() > MAX_REGIONS { return Err(format!("{}: potrzeba od 1 do {MAX_REGIONS} regionów", g.display_name)); }
        if let Some(e) = g.regions.iter().flat_map(|r| std::iter::once(&r.main).chain(&r.fallback)).find(|e| !valid_host(&e.endpoint) || e.port == 0) { return Err(format!("{}: nieprawidłowy adres „{}:{}”", g.display_name, e.endpoint, e.port)); }
    }
    Ok(f.games)
}

/// The user's list if there is one, else the built-in list. A mistake in the user's file is reported, not hidden.
pub fn load(path: &Path) -> (Vec<Game>, Option<String>) {
    let built_in = || parse(BUILT_IN).expect("assets/game_servers.json is valid (covered by a test)");
    match std::fs::read_to_string(path) {
        Ok(t) => match parse(&t) { Ok(r) => (r, None), Err(e) => (built_in(), Some(e)) },
        Err(_) => (built_in(), None),
    }
}
/// Writes an editable copy unless there already is one.
pub fn create_user_file(path: &Path) -> Result<(), String> {
    if path.exists() { return Ok(()); }
    crate::tweaks::state::write_atomic(path, BUILT_IN)
}

pub fn load_own(path: &Path) -> Vec<String> { std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default() }
pub fn save_own(path: &Path, list: &[String]) -> Result<(), String> { crate::tweaks::state::write_atomic(path, &serde_json::to_string(list).map_err(|e| e.to_string())?) }
/// The user's addresses as one more game.
pub fn own_game(list: &[String]) -> Game {
    Game { game_id: CUSTOM.into(), display_name: "Własne IP".into(), display_name_en: "Own IP".into(), basis: Basis::Publisher, note: "Serwery gier często nie odpowiadają na takie próby. Brak odpowiedzi nie znaczy, że serwer nie działa.".into(), note_en: "Game servers often ignore such probes. No answer doesn't mean the server is down.".into(), regions: list.iter().filter_map(|t| custom(t)).collect() }
}

/// `1.2.3.4`, `1.2.3.4:27015`, `connect 1.2.3.4:27015; password x` or a host name. Returns the bare address.
pub fn clean_address(text: &str) -> Option<String> {
    let t = text.trim().trim_start_matches("connect ").split(';').next()?.trim();
    custom(t).map(|_| t.to_string())
}
fn custom(t: &str) -> Option<Region> {
    let (host, port) = match t.rsplit_once(':') { Some((h, p)) => (h, Some(p.parse::<u16>().ok().filter(|p| *p > 0)?)), None => (t, None) };
    if !valid_host(host) { return None; }
    let e = |method, port| Endpoint { endpoint: host.into(), port, method };
    // a game port speaks UDP, so echo goes first and TCP is only a second chance
    Some(Region { id: t.into(), name: t.into(), name_en: String::new(), is_new: false, games: String::new(), main: e(Method::Icmp, port.unwrap_or(443)), fallback: port.map(|p| e(Method::Tcp, p)).into_iter().collect() })
}

// ───────────────────────────── measuring ─────────────────────────────
/// Time to open a TCP connection: one round trip. A refused connection counts as no answer, because Windows
/// retries it several times and the measured time would be far too long.
pub fn tcp(addr: SocketAddr, timeout: Duration) -> Option<f32> {
    let t = Instant::now();
    TcpStream::connect_timeout(&addr, timeout).ok()?;
    Some(t.elapsed().as_secs_f32() * 1000.0)
}

/// HEAD over a connection that is already open, so only one round trip is measured.
fn http(host: &str, port: u16) -> Option<Ping> {
    let scheme = if port == 80 { "http" } else { "https" };
    let client = reqwest::blocking::Client::builder().user_agent("NEXUS-OPTIMIZER").connect_timeout(TIMEOUT).timeout(TIMEOUT * 2).redirect(reqwest::redirect::Policy::none()).build().ok()?;
    head(client, format!("{scheme}://{host}:{port}/"))
}
fn head(client: reqwest::blocking::Client, url: String) -> Option<Ping> {
    client.head(&url).send().ok()?;
    Some(Arc::new(move |timeout| { let t = Instant::now(); client.head(&url).timeout(timeout).send().ok()?; Some(t.elapsed().as_secs_f32() * 1000.0) }))
}

fn pinger(e: &Endpoint, ip: Ipv4Addr) -> Option<Ping> {
    let addr = SocketAddr::from((ip, e.port));
    match e.method {
        Method::Tcp => Some(Arc::new(move |t| tcp(addr, t))),
        Method::Icmp => Some(Arc::new(move |t| icmp(ip, t))),
        Method::Http => http(&e.endpoint, e.port),
    }
}

/// The main way to reach a region that hasn't been tested yet. The name is resolved on first use, outside the timing.
pub fn ping_to(r: &Region) -> Ping {
    let (e, found) = (r.main.clone(), OnceLock::new());
    Arc::new(move |t| found.get_or_init(|| resolve(&e.endpoint).and_then(|ip| pinger(&e, ip))).as_ref().and_then(|p: &Ping| p(t)))
}

#[derive(Clone, Default)]
pub struct Row {
    pub region: Option<Region>,
    pub samples: Vec<Option<f32>>,
    /// What finally answered; also used for the 60-second chart.
    pub used: Option<(Endpoint, Ping)>,
    pub finished: bool,
}
#[derive(Clone, Default)]
pub struct Progress { pub rows: Vec<Row>, pub done: bool }

/// Every way to reach the region, best first. A host that ignores echo is tried over TCP, and the other way round.
fn candidates(r: &Region) -> Vec<Endpoint> {
    let mut v = vec![r.main.clone()];
    v.extend(r.fallback.iter().take(4).cloned());
    let spare: &[(Method, u16)] = if r.main.method == Method::Icmp { &[(Method::Tcp, 443), (Method::Tcp, 80)] } else { &[(Method::Icmp, r.main.port)] };
    for (method, port) in spare.iter().copied() {
        let e = Endpoint { endpoint: r.main.endpoint.clone(), port, method };
        if !v.contains(&e) { v.push(e); }
    }
    v
}

/// Applies a change to the row that the screen shows.
type Publish<'a> = &'a dyn Fn(&dyn Fn(&mut Row));

/// `open` prepares a way of measuring (name lookup, connection) before any timing starts.
fn run_region(list: &[Endpoint], open: &dyn Fn(&Endpoint) -> Option<Ping>, cancel: &Cancel, publish: Publish) {
    let last = list.len().saturating_sub(1);
    for (n, e) in list.iter().enumerate() {
        if cancel.is_cancelled() { return; }
        let Some(ping) = open(e) else { continue };
        publish(&|r| { r.samples.clear(); r.used = Some((e.clone(), ping.clone())); });
        let mut replies = 0;
        for i in 0..ATTEMPTS {
            if i > 0 && !cancel.wait_until(Instant::now() + PAUSE) { return; }
            if cancel.is_cancelled() { return; }
            let ms = ping(TIMEOUT);
            if cancel.is_cancelled() { return; }
            replies += usize::from(ms.is_some());
            publish(&|r| r.samples.push(ms));
            // two misses in a row at the start: this way is closed, try the next one
            if i == 1 && replies == 0 && n < last { break; }
        }
        if replies > 0 { return; }
    }
}

/// Measures the regions in the background, several at a time. A place shared by more games is measured once.
pub fn start(regions: Vec<Region>, cancel: Cancel) -> Arc<Mutex<Progress>> {
    let out = Arc::new(Mutex::new(Progress { rows: regions.iter().map(|r| Row { region: Some(r.clone()), ..Row::default() }).collect(), done: false }));
    let mut places: Vec<(Vec<Endpoint>, Vec<usize>)> = vec![];
    for (i, r) in regions.iter().enumerate() {
        let c = candidates(r);
        match places.iter_mut().find(|p| p.0 == c) { Some(p) => p.1.push(i), None => places.push((c, vec![i])) }
    }
    let shared = out.clone();
    std::thread::spawn(move || {
        let next = AtomicUsize::new(0);
        std::thread::scope(|s| for _ in 0..WORKERS.min(places.len()) {
            s.spawn(|| while let Some((list, rows)) = places.get(next.fetch_add(1, Ordering::Relaxed)) {
                if cancel.is_cancelled() { return; }
                let publish = |f: &dyn Fn(&mut Row)| { let mut p = shared.lock().unwrap_or_else(|e| e.into_inner()); for i in rows { f(&mut p.rows[*i]); } };
                run_region(list, &|e| resolve(&e.endpoint).and_then(|ip| pinger(e, ip)), &cancel, &publish);
                publish(&|r| r.finished = true);
            });
        });
        shared.lock().unwrap_or_else(|e| e.into_inner()).done = true;
    });
    out
}

// ───────────────────────────── results ─────────────────────────────
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegionResult {
    pub id: String,
    pub name: String,
    pub median_ms: Option<f32>,
    pub min_ms: Option<f32>,
    pub max_ms: Option<f32>,
    pub jitter_ms: Option<f32>,
    pub loss_percent: f32,
    /// NEXUS' own estimate from ping, jitter and loss. FACEIT doesn't publish its formula.
    pub connection_score: Option<u8>,
    pub method: Option<Method>,
}

/// One game's part of a finished run, as kept in the history.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameResult { pub game_id: String, pub game: String, pub regions: Vec<RegionResult> }

pub fn result(row: &Row, en: bool) -> RegionResult {
    let ok: Vec<f32> = row.samples.iter().flatten().copied().collect();
    let diffs: Vec<f32> = row.samples.windows(2).filter_map(|w| Some((w[1]? - w[0]?).abs())).collect();
    let loss = if row.samples.is_empty() { 0.0 } else { 100.0 * (row.samples.len() - ok.len()) as f32 / row.samples.len() as f32 };
    let jitter = (!diffs.is_empty()).then(|| diffs.iter().sum::<f32>() / diffs.len() as f32);
    let med = median(&ok);
    RegionResult {
        id: row.region.as_ref().map_or(String::new(), |r| r.id.clone()),
        name: row.region.as_ref().map_or(String::new(), |r| r.title(en).to_string()),
        median_ms: med,
        min_ms: ok.iter().copied().reduce(f32::min),
        max_ms: ok.iter().copied().reduce(f32::max),
        jitter_ms: jitter,
        loss_percent: loss,
        connection_score: med.map(|m| score(m, jitter.unwrap_or(0.0), loss)),
        method: row.used.as_ref().filter(|_| med.is_some()).map(|u| u.0.method),
    }
}

/// 0–100. Ping above 20 ms costs up to 60 points, jitter up to 25, loss up to 60.
pub fn score(ping: f32, jitter: f32, loss: f32) -> u8 {
    (100.0 - ((ping - 20.0) * 0.6).clamp(0.0, 60.0) - (jitter * 1.5).clamp(0.0, 25.0) - (loss * 1.5).clamp(0.0, 60.0)).clamp(0.0, 100.0).round() as u8
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Rating { Excellent, Good, Fair, Bad }
pub fn rating(score: u8) -> Rating { match score { 80.. => Rating::Excellent, 60.. => Rating::Good, 40.. => Rating::Fair, _ => Rating::Bad } }

/// Lowest ping first; places that didn't answer last, in their original order.
pub fn order(r: &[RegionResult]) -> Vec<usize> {
    let mut v: Vec<usize> = (0..r.len()).collect();
    v.sort_by(|a, b| r[*a].median_ms.unwrap_or(f32::MAX).total_cmp(&r[*b].median_ms.unwrap_or(f32::MAX)));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_list() {
        let g = parse(BUILT_IN).unwrap();
        assert_eq!(g.iter().map(|g| (g.game_id.as_str(), g.regions.len())).collect::<Vec<_>>(), [("faceit", 10), ("cs2", 9), ("fortnite", 3), ("valorant", 8), ("lol", 4), ("other", 8)]);
        let new: Vec<&str> = g[0].regions.iter().filter(|r| r.is_new).map(|r| r.id.as_str()).collect();
        assert_eq!(new, ["warsaw", "bucharest", "madrid", "istanbul"]);
        assert!(g.iter().all(|g| !g.note.is_empty() && !g.note_en.is_empty() && g.regions.iter().all(|r| !r.title(true).is_empty())));
        assert!(g.iter().filter(|g| g.basis == Basis::Publisher).all(|g| g.regions.iter().all(|r| r.main.method == Method::Icmp)));
    }

    #[test]
    fn user_file_wins_and_mistakes_are_reported() {
        let p = std::env::temp_dir().join(format!("nexus-games-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&p);
        assert_eq!(load(&p).0.len(), 6);
        create_user_file(&p).unwrap();
        let one = |id: &str, host: &str| format!("{{\"gameId\":\"{id}\",\"displayName\":\"Gra\",\"regions\":[{{\"id\":\"x\",\"name\":\"Dom\",\"endpoint\":\"{host}\",\"method\":\"icmp\"}}]}}");
        std::fs::write(&p, format!("\u{feff}{{\"games\":[{}]}}", one("a", "127.0.0.1"))).unwrap();
        create_user_file(&p).unwrap(); // never overwrites an edited file
        let (g, e) = load(&p);
        assert!(e.is_none() && g.len() == 1 && g[0].title(true) == "Gra" && g[0].regions[0].main.port == 443 && g[0].basis == Basis::City);
        for (text, part) in [("{\"games\":[{\"gameId\":\"x\"}]}".to_string(), "wiersz 1"), ("{\"games\":[]}".into(), "od 1 do"), (format!("{{\"games\":[{},{}]}}", one("a", "h"), one("a", "h")), "powtarza"), (format!("{{\"games\":[{}]}}", one("custom", "h")), "zajęte"), (format!("{{\"games\":[{}]}}", one("a", "http://h")), "nieprawidłowy adres")] {
            std::fs::write(&p, &text).unwrap();
            let (g, e) = load(&p);
            assert!(g.len() == 6 && e.as_ref().is_some_and(|e| e.contains(part)), "{text}: {e:?}");
        }
        std::fs::remove_file(&p).unwrap();
    }

    #[test]
    fn own_addresses() {
        assert_eq!(clean_address(" connect 203.0.113.5:27015; password x").unwrap(), "203.0.113.5:27015");
        for bad in ["", "1.2.3.4:99999", "1.2.3.4:0", "a b", "x/y", "zażółć"] { assert!(clean_address(bad).is_none(), "{bad}"); }
        let g = own_game(&["203.0.113.5:27015".into(), "example.com".into()]);
        let ways = |i: usize| candidates(&g.regions[i]).iter().map(|e| (e.method, e.port)).collect::<Vec<_>>();
        assert_eq!(ways(0), [(Method::Icmp, 27015), (Method::Tcp, 27015), (Method::Tcp, 443), (Method::Tcp, 80)]);
        assert_eq!(ways(1), [(Method::Icmp, 443), (Method::Tcp, 443), (Method::Tcp, 80)]);
        let p = std::env::temp_dir().join(format!("nexus-own-{}.json", std::process::id()));
        save_own(&p, &["a.pl".into()]).unwrap();
        assert_eq!(load_own(&p), ["a.pl"]);
        std::fs::remove_file(&p).unwrap();
    }

    fn fixed(v: Option<f32>, calls: &Arc<AtomicUsize>) -> Ping { let c = calls.clone(); Arc::new(move |_| { c.fetch_add(1, Ordering::Relaxed); v }) }
    fn ep(method: Method) -> Endpoint { Endpoint { endpoint: "h".into(), port: 1, method } }

    #[test]
    fn silent_host_falls_back_after_two_tries() {
        let (dead, live, row) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)), Mutex::new(Row::default()));
        let open = |e: &Endpoint| match e.method { Method::Http => None, Method::Icmp => Some(fixed(None, &dead)), Method::Tcp => Some(fixed(Some(12.0), &live)) };
        run_region(&[ep(Method::Http), ep(Method::Icmp), ep(Method::Tcp)], &open, &Cancel::default(), &|f| f(&mut row.lock().unwrap()));
        assert_eq!((dead.load(Ordering::Relaxed), live.load(Ordering::Relaxed)), (2, 5));
        let r = result(&row.lock().unwrap(), false);
        assert_eq!((r.median_ms, r.loss_percent, r.method), (Some(12.0), 0.0, Some(Method::Tcp)));
    }

    #[test]
    fn results_scores_and_order() {
        let row = |s: &[Option<f32>]| result(&Row { samples: s.to_vec(), ..Row::default() }, false);
        let a = row(&[Some(40.0), Some(44.0), None, Some(50.0), Some(48.0)]);
        assert_eq!((a.median_ms, a.min_ms, a.max_ms, a.jitter_ms, a.loss_percent), (Some(46.0), Some(40.0), Some(50.0), Some(3.0), 20.0));
        let (b, none) = (row(&[Some(20.0); 5]), row(&[None; 5]));
        assert_eq!((b.connection_score, none.connection_score, none.loss_percent), (Some(100), None, 100.0));
        assert_eq!(order(&[none, a, b]), [2, 1, 0]);
        assert_eq!([score(25.0, 2.0, 0.0), score(50.0, 5.0, 0.0), score(90.0, 5.0, 0.0), score(150.0, 20.0, 20.0)].map(rating), [Rating::Excellent, Rating::Good, Rating::Fair, Rating::Bad]);
    }

    /// A local server that answers HEAD requests and counts connections.
    fn server() -> (u16, Arc<AtomicUsize>) {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let (port, n) = (l.local_addr().unwrap().port(), Arc::new(AtomicUsize::new(0)));
        let count = n.clone();
        std::thread::spawn(move || for c in l.incoming().flatten() {
            count.fetch_add(1, Ordering::Relaxed);
            std::thread::spawn(move || { let (mut c, mut b) = (c, [0u8; 2048]); while c.read(&mut b).is_ok_and(|n| n > 0) { let _ = c.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n"); } });
        });
        (port, n)
    }
    fn local(port: u16, method: Method) -> Region { Region { id: "t".into(), name: "T".into(), name_en: String::new(), is_new: false, games: String::new(), main: Endpoint { endpoint: "127.0.0.1".into(), port, method }, fallback: vec![] } }
    fn finish(out: &Arc<Mutex<Progress>>) -> Progress {
        let t = Instant::now();
        while !out.lock().unwrap().done && t.elapsed() < Duration::from_secs(8) { std::thread::sleep(Duration::from_millis(20)); }
        out.lock().unwrap().clone()
    }

    #[test]
    fn shared_place_is_measured_once_for_all_games() {
        let (port, connections) = server();
        let p = finish(&start(vec![local(port, Method::Tcp), local(port, Method::Tcp), local(port, Method::Tcp)], Cancel::default()));
        assert!(p.done && p.rows.iter().all(|r| r.finished && r.samples.len() == ATTEMPTS && r.samples.iter().all(Option::is_some)));
        assert_eq!(connections.load(Ordering::Relaxed), ATTEMPTS);
        assert!(ping_to(&local(port, Method::Tcp))(TIMEOUT).is_some());
    }

    #[test]
    fn head_requests_reuse_one_connection() {
        let (port, connections) = server();
        // ports other than 80 use https, so the plain test server is reached through a client of its own
        let client = reqwest::blocking::Client::new();
        let url = format!("http://127.0.0.1:{port}/");
        let ping = head(client, url).unwrap();
        assert!((0..3).all(|_| ping(TIMEOUT).is_some()));
        assert_eq!(connections.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn cancel_stops_between_tries() {
        let (calls, row, cancel) = (Arc::new(AtomicUsize::new(0)), Mutex::new(Row::default()), Cancel::default());
        let (c, stop) = (calls.clone(), cancel.clone());
        let ping: Ping = Arc::new(move |_| { if c.fetch_add(1, Ordering::Relaxed) == 1 { stop.cancel(); } Some(5.0) });
        run_region(&[ep(Method::Tcp), ep(Method::Icmp)], &|_| Some(ping.clone()), &cancel, &|f| f(&mut row.lock().unwrap()));
        assert_eq!((calls.load(Ordering::Relaxed), row.lock().unwrap().samples.len()), (2, 1));
        let p = finish(&start(vec![local(1, Method::Tcp)], cancel));
        assert!(p.done && !p.rows[0].finished);
    }
}
