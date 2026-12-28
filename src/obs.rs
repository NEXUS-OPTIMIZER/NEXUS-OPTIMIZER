//! Recordings and streams made with OBS: did they lose frames, and what was too slow.
//! OBS counts this by itself and writes it at the end of every recording. NEXUS only reads the newest logs,
//! takes out the numbers below and keeps nothing.
use crate::tweaks::state;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cause { /** The graphics card had no time to draw the picture for OBS. */ Card, /** Encoding took longer than a frame lasts. */ Encoder, /** The connection didn't take the stream. */ Network }

/// How the picture was compressed, as far as the log tells.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Encoder { /** The processor does it (x264), not the graphics card. */ pub software: bool, pub codec: String, pub preset: String, /** Two passes or looking ahead: extra work for the card. */ pub extras: bool }

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Session {
    pub stream: bool,
    /// Local time, `18.12.2026 19:40`.
    pub at: String,
    pub seconds: i64,
    pub size: (u32, u32),
    pub fps: f32,
    pub encoder: Option<Encoder>,
    /// Lost frames of all frames.
    pub lagged: (u32, u32),
    pub skipped: (u32, u32),
    pub dropped: (u32, u32),
}
/// OBS itself colours its counters above 1 % and above 5 %.
pub const SOME: f32 = 1.0;
pub const MANY: f32 = 5.0;
fn share((lost, all): (u32, u32)) -> f32 { if all > 0 { 100.0 * lost as f32 / all as f32 } else { 0.0 } }
impl Session {
    /// The biggest loss in percent, and what caused it.
    pub fn worst(&self) -> (f32, Cause) {
        [(share(self.lagged), Cause::Card), (share(self.skipped), Cause::Encoder), (share(self.dropped), Cause::Network)].into_iter().fold((0.0, Cause::Card), |a, b| if b.0 > a.0 { b } else { a })
    }
}

/// Number right after `key`.
fn number(line: &str, key: &str) -> Option<u32> {
    let rest = &line[line.find(key)? + key.len()..];
    rest[..rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len())].parse().ok()
}
/// A short word from the log that is safe to show.
fn word(v: &str) -> String { v.split_whitespace().next().unwrap_or_default().chars().filter(|c| c.is_ascii_alphanumeric()).take(10).collect() }

#[derive(Default)]
struct Reader {
    /// Seconds of the day the log started on, and of its last line.
    day: i64,
    last: i64,
    size: (u32, u32),
    fps: f32,
    /// Encoders of the next recording and stream, and which one the lines belong to.
    encoders: [Option<Encoder>; 2],
    current: Option<usize>,
    /// Start in seconds, the end if the log has it, and whether OBS wrote the summary.
    list: Vec<(i64, Option<i64>, bool, Session)>,
    /// Sessions before this one already have their encoder counter.
    counted: usize,
}
impl Reader {
    fn line(&mut self, line: &str) {
        let Some((clock, text)) = line.split_once(": ") else { return };
        let mut c = clock.splitn(3, ':').map(|p| p.split('.').next().and_then(|v| v.parse::<i64>().ok()));
        let (Some(Some(h)), Some(Some(m)), Some(Some(s))) = (c.next(), c.next(), c.next()) else { return };
        let mut now = self.day + h * 3600 + m * 60 + s;
        // the log has only the time, so going back means that a day has passed
        if now + 43_200 < self.last { self.day += 86_400; now += 86_400; }
        self.last = now;
        self.text(now, text);
    }
    fn text(&mut self, now: i64, text: &str) {
        if let Some((key, value)) = text.trim_start().split_once(':').filter(|_| text.starts_with(['\t', ' '])) {
            let value = value.trim();
            match key {
                "output resolution" => if let Some((w, h)) = value.split_once('x') { self.size = (w.parse().unwrap_or(0), h.parse().unwrap_or(0)); },
                "fps" => if let Some((a, b)) = value.split_once('/') { self.fps = a.parse::<f32>().unwrap_or(0.0) / b.parse::<f32>().unwrap_or(1.0).max(1.0); },
                _ => if let Some(e) = self.current.and_then(|i| self.encoders[i].as_mut()) {
                    match key {
                        "codec" => e.codec = word(value),
                        "preset" => e.preset = word(value),
                        "multipass" => e.extras |= !matches!(value, "disabled" | "0" | ""),
                        "lookahead" => e.extras |= value.starts_with("true"),
                        _ => {}
                    }
                },
            }
            return;
        }
        if let Some((name, rest)) = text.strip_prefix('[').and_then(|t| t.split_once(']')) {
            // the sound encoders are logged the same way
            let video = ["nvenc", "x264", "amf", "qsv", "NVENC"].iter().any(|k| name.contains(k));
            if !video { self.current = None; return; }
            let i = usize::from(name.contains("stream"));
            if self.current != Some(i) { self.encoders[i] = Some(Encoder { software: name.starts_with("x264"), codec: if name.starts_with("x264") { "x264".into() } else { String::new() }, ..Encoder::default() }); }
            self.current = Some(i);
            if let (Some(p), Some(e)) = (rest.trim_start().strip_prefix("preset: "), self.encoders[i].as_mut()) { e.preset = word(p); }
            return;
        }
        if text.trim().is_empty() { return; }
        self.current = None;
        if let Some(t) = text.strip_prefix("==== ") {
            let stream = t.starts_with("Streaming");
            if !stream && !t.starts_with("Recording") { return; }
            if t.contains(" Start ") {
                let encoder = self.encoders[usize::from(stream)].clone().or_else(|| self.encoders[1].clone());
                let l = state::iso_utc(now);
                self.list.push((now, None, false, Session { stream, at: format!("{}.{}.{} {}", &l[8..10], &l[5..7], &l[..4], &l[11..16]), size: self.size, fps: self.fps, encoder, ..Session::default() }));
            } else if let Some(s) = self.list.iter_mut().rev().find(|s| s.3.stream == stream) { s.1 = s.1.or(Some(now)); }
            return;
        }
        if text.starts_with("Video stopped") {
            // one counter for everything that was on at the same time
            if let Some((a, b)) = text.rsplit_once("lag: ").and_then(|(_, t)| t.split_once('/')) {
                let lost = (a.parse().unwrap_or(0), number(b, "").unwrap_or(0));
                // earlier ones without a counter of their own lost nothing: OBS leaves the line out then
                let new = &mut self.list[self.counted..];
                let mut from = new.iter().max_by_key(|s| s.1.unwrap_or(now)).map_or(now, |s| s.0);
                while let Some(s) = new.iter().find(|s| s.0 < from && s.1.unwrap_or(now) > from) { from = s.0; }
                for s in new.iter_mut().filter(|s| s.1.unwrap_or(now) > from) { s.3.skipped = lost; }
            }
            self.counted = self.list.len();
            return;
        }
        let Some((name, rest)) = text.strip_prefix("Output '").and_then(|t| t.split_once("': ")) else { return };
        let stream = name.contains("stream");
        if !stream && !name.contains("file_output") && !name.contains("ffmpeg_output") { return; }
        let Some(s) = self.list.iter_mut().rev().find(|s| s.3.stream == stream) else { return };
        let attempted = |all: &str| number(rest, " (").or_else(|| number(rest, all));
        if rest.starts_with("stopping") { s.1 = s.1.or(Some(now)); }
        else if rest.starts_with("Total frames output") { s.3.dropped.1 = attempted("output: ").unwrap_or(0); }
        else if rest.starts_with("Total drawn frames") { s.2 = true; s.3.lagged.1 = attempted("frames: ").unwrap_or(0); }
        else if rest.starts_with("Number of lagged") { s.3.lagged.0 = number(rest, "stalls: ").unwrap_or(0); }
        else if rest.starts_with("Number of dropped") { s.3.dropped.0 = number(rest, "stalls: ").unwrap_or(0); }
    }
}
/// Finished recordings and streams of one log, oldest first. `date` is the start of the log, `2026-12-18`.
fn parse(date: &str, text: &str) -> Vec<Session> {
    let Some(day) = state::parse_utc(&format!("{date}T00:00:00Z")) else { return vec![] };
    let mut r = Reader { day, ..Reader::default() };
    text.lines().for_each(|l| r.line(l));
    // a few seconds say nothing: the first frames are always uneven
    r.list.into_iter().filter_map(|(from, to, summary, mut s)| { s.seconds = to? - from; (summary && s.seconds >= 10).then_some(s) }).collect()
}

fn folder() -> Option<PathBuf> { Some(PathBuf::from(std::env::var_os("APPDATA")?).join("obs-studio").join("logs")) }
/// The newest `n` recordings and streams, newest first. Empty without OBS.
pub fn latest(n: usize) -> Vec<Session> { folder().map(|f| read(&f, n)).unwrap_or_default() }
fn read(folder: &Path, n: usize) -> Vec<Session> {
    let Ok(dir) = std::fs::read_dir(folder) else { return vec![] };
    let mut files: Vec<(String, PathBuf)> = dir.flatten().map(|f| (f.file_name().to_string_lossy().into_owned(), f.path())).filter(|f| f.0.ends_with(".txt")).collect();
    files.sort();
    let mut out = vec![];
    for (name, path) in files.iter().rev().take(12) {
        if out.len() >= n { break; }
        // a normal log has some hundred kilobytes
        if std::fs::metadata(path).map_or(true, |m| m.len() > 8 << 20) { continue; }
        let Some((date, _)) = name.split_once(' ') else { continue };
        if let Ok(b) = std::fs::read(path) { out.extend(parse(date, &String::from_utf8_lossy(&b)).into_iter().rev()); }
    }
    out.truncate(n);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Lines as OBS 32 writes them; the network and x264 lines are from its source.
    const LOG: &str = "19:31:21.242: video settings reset:\n19:31:21.242: \tbase resolution:   2560x1440\n19:31:21.242: \toutput resolution: 2560x1440\n19:31:21.242: \tfps:               120/1\n\
19:40:04.134: [obs-nvenc: 'simple_video_recording'] settings:\n19:40:04.134: \tcodec:        H264\n19:40:04.134: \tpreset:       p5\n19:40:04.134: \tmultipass:    qres\n19:40:04.134: \tlookahead:    true (8 frames)\n19:40:04.134: \n\
19:40:04.197: [FFmpeg aac encoder: 'simple_aac_recording3'] bitrate: 192, channels: 2, channel_layout: stereo, track: 4\n\
19:40:04.216: ==== Recording Start ===============================================\n\
19:50:17.901: Output 'simple_file_output': stopping\n19:50:17.901: Output 'simple_file_output': Total frames output: 67919\n19:50:17.901: Output 'simple_file_output': Total drawn frames: 73642\n\
19:50:17.905: ==== Recording Stop ================================================\n\
19:50:17.931: Video stopped, number of skipped frames due to encoding lag: 66936/67936 (98.5%)\n\
23:50:00.000: ==== Recording Start ===============================================\n\
00:10:00.000: Output 'simple_file_output': Total frames output: 143000\n00:10:00.000: Output 'simple_file_output': Total drawn frames: 135000 (144000 attempted)\n\
00:10:00.000: Output 'simple_file_output': Number of lagged frames due to rendering lag/stalls: 9000 (6.2%)\n\
00:10:00.100: Video stopped, number of skipped frames due to encoding lag: 1/143000 (0.0%)\n00:10:00.200: ==== Recording Stop ================================================\n";
    #[test]
    fn a_log_gives_numbers_and_causes() {
        let s = parse("2026-12-18", LOG);
        assert_eq!(s.len(), 2);
        assert_eq!((s[0].at.as_str(), s[0].seconds, s[0].size, s[0].fps, s[0].stream), ("18.12.2026 19:40", 613, (2560, 1440), 120.0, false));
        assert_eq!(s[0].encoder, Some(Encoder { software: false, codec: "H264".into(), preset: "p5".into(), extras: true }));
        assert_eq!((s[0].skipped, s[0].lagged, s[0].dropped), ((66936, 67936), (0, 73642), (0, 67919)));
        let (p, cause) = s[0].worst();
        assert!((p - 98.5).abs() < 0.1 && cause == Cause::Encoder);
        // the second one went past midnight, and its encoder counter came before the end
        assert_eq!((s[1].at.as_str(), s[1].seconds, s[1].skipped), ("18.12.2026 23:50", 1200, (1, 143000)));
        let (p, cause) = s[1].worst();
        assert!((p - 6.25).abs() < 0.01 && cause == Cause::Card);
    }
    #[test]
    fn a_stream_and_a_recording_at_once() {
        let log = "20:00:00.000: \tfps:               60/1\n20:00:00.000: [x264 encoder: 'simple_video_stream'] preset: veryfast\n20:00:00.000: [x264 encoder: 'simple_video_stream'] settings:\n20:00:00.000: \trate_control: CBR\n\
20:00:00.100: ==== Streaming Start ===============================================\n20:01:00.000: ==== Recording Start ===============================================\n\
20:01:05.000: ==== Recording Stop ================================================\n20:01:10.000: ==== Recording Start ===============================================\n\
20:30:00.000: Output 'simple_file_output': Total frames output: 103800\n20:30:00.000: Output 'simple_file_output': Total drawn frames: 103800\n20:30:00.000: ==== Recording Stop ================================================\n\
20:40:00.000: Output 'simple_stream': Total frames output: 135000 (144000 attempted)\n20:40:00.000: Output 'simple_stream': Total drawn frames: 144000\n\
20:40:00.000: Output 'simple_stream': Number of dropped frames due to insufficient bandwidth/connection stalls: 9000 (6.3%)\n\
20:40:00.000: ==== Streaming Stop ================================================\n20:40:00.100: Video stopped, number of skipped frames due to encoding lag: 144/144000 (0.1%)\n";
        let s = parse("2026-12-18", log);
        assert_eq!(s.iter().map(|s| (s.stream, s.skipped.0)).collect::<Vec<_>>(), [(true, 144), (false, 144)]);
        assert_eq!((s[0].worst().1, s[0].dropped), (Cause::Network, (9000, 144_000)));
        // the recording uses the encoder of the stream
        assert_eq!(s[1].encoder, Some(Encoder { software: true, codec: "x264".into(), preset: "veryfast".into(), extras: false }));
        assert!(s[1].worst().0 < SOME);
    }
    #[test]
    fn a_counter_belongs_only_to_what_was_on() {
        let one = |from: &str, to: &str, more: &str| format!("{from}: ==== Recording Start ====\n{to}: Output 'simple_file_output': Total drawn frames: 6000\n{to}: ==== Recording Stop ====\n{more}");
        let log = one("20:00:00.000", "20:01:40.000", "") + &one("20:01:41.000", "20:03:21.000", "20:03:21.100: Video stopped, number of skipped frames due to encoding lag: 600/6000 (10.0%)\n");
        assert_eq!(parse("2026-12-18", &log).iter().map(|s| s.skipped).collect::<Vec<_>>(), [(0, 0), (600, 6000)]);
    }
    #[test]
    fn broken_logs_give_nothing() {
        for t in ["", ": : :", "19:40", "19:40:04.216: ==== Recording Start ====", "xx:yy:zz: Output 'simple_file_output': stopping", "19:40:04.2: Video stopped, number of skipped frames due to encoding lag: a/b", "19:40:04.2: Output 'simple_file_output': Total drawn frames: "] { assert!(parse("2026-12-18", t).is_empty(), "{t}"); }
        assert!(parse("last", LOG).is_empty());
        assert!(read(Path::new("Z:/does/not/exist"), 5).is_empty());
    }
    #[test]
    #[ignore = "reads the OBS logs of this computer"]
    fn live_logs() { for s in latest(12) { println!("{} {} {}s {:?} {} {:?} lagged {:?} skipped {:?} dropped {:?} -> {:?}", s.at, if s.stream { "stream" } else { "recording" }, s.seconds, s.size, s.fps, s.encoder, s.lagged, s.skipped, s.dropped, s.worst()); } }
}
