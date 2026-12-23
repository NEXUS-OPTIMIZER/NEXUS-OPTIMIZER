//! detect → back up → apply → verify → revert, written against traits so every path is testable.
use super::{
    defs::{self, Location, RegValue, Tweak},
    state::{self, Action, Change, DnsEntry, DnsServers, Entry, State, Status},
    system::System,
};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// One value to change. `from` is what must be there right now; anything else aborts the job.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Write {
    pub id: String,
    #[serde(flatten)]
    pub at: Location,
    pub from: RegValue,
    pub to: RegValue,
}

/// Work for the elevated helper.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(tag = "job", rename_all = "lowercase")]
pub enum Job {
    /// `each`: every tweak is all or nothing by itself, so a refused one doesn't hold back the others.
    Registry { sid: String, writes: Vec<Write>, #[serde(default)] each: bool },
    Dns { guid: String, from: DnsServers, to: DnsServers },
}

/// `clean`: everything was put back, so nothing is left half-changed.
#[derive(Clone, PartialEq, Debug)]
pub struct Failure { pub msg: String, pub clean: bool }
impl Failure { pub fn clean(msg: impl Into<String>) -> Self { Failure { msg: msg.into(), clean: true } } }

pub trait DnsSystem {
    /// Manually configured servers; empty = automatic.
    fn read_dns(&self, guid: &str) -> Result<DnsServers, String>;
    fn write_dns(&self, guid: &str, s: &DnsServers) -> Result<(), String>;
}

/// Runs a job with administrator rights (UAC prompt) and waits for it.
pub trait Admin { fn run(&self, job: &Job) -> Result<(), Failure>; }

/// Live state of a tweak, always read from the system.
#[derive(Clone, PartialEq, Debug)]
pub enum Live { AppliedByNexus, Drifted, External, Inactive, Unsupported, Unknown(String) }

/// Applies all writes or none: each is checked, written and read back; a failure restores the earlier ones.
pub fn write_all(sys: &dyn System, writes: &[Write]) -> Result<(), Failure> {
    for w in writes {
        let now = sys.read(&w.at).map_err(Failure::clean)?;
        if now != w.from { return Err(Failure::clean(format!("Wartość zmieniła się w międzyczasie: {}", w.at.show()))); }
    }
    for (i, w) in writes.iter().enumerate() {
        let r = sys.write(&w.at, &w.to).and_then(|_| sys.read(&w.at)).and_then(|v| if v == w.to { Ok(()) } else { Err(format!("Windows nie przyjął zmiany: {}", w.at.show())) });
        if let Err(msg) = r {
            let mut clean = true;
            for u in writes[..=i].iter().rev() { clean &= sys.write(&u.at, &u.from).and_then(|_| sys.read(&u.at)).is_ok_and(|v| v == u.from); }
            return Err(Failure { msg, clean });
        }
    }
    Ok(())
}

/// Same all-or-nothing rule for DNS.
pub fn write_dns(sys: &dyn DnsSystem, guid: &str, from: &DnsServers, to: &DnsServers) -> Result<(), Failure> {
    if sys.read_dns(guid).map_err(Failure::clean)? != *from { return Err(Failure::clean("Ustawienia DNS zmieniły się w międzyczasie.")); }
    let r = sys.write_dns(guid, to).and_then(|_| sys.read_dns(guid)).and_then(|v| if v == *to { Ok(()) } else { Err("Windows nie przyjął nowych adresów DNS.".into()) });
    r.map_err(|msg| Failure { msg, clean: sys.write_dns(guid, from).and_then(|_| sys.read_dns(guid)).is_ok_and(|v| v == *from) })
}

pub fn live(sys: &dyn System, build: u32, t: &Tweak, state: &State) -> Live {
    if let Some(e) = state.tweaks.get(&t.id) {
        for c in &e.changes {
            match sys.read(&c.at) {
                Ok(v) if v == c.after => {}
                Ok(_) => return Live::Drifted,
                Err(e) => return Live::Unknown(e),
            }
        }
        return Live::AppliedByNexus;
    }
    if !t.supports(build) { return Live::Unsupported; }
    for o in t.ops(build) {
        match sys.read(&o.at) {
            Ok(v) if v == o.target => {}
            Ok(_) => return Live::Inactive,
            Err(e) => return Live::Unknown(e),
        }
    }
    Live::External
}

/// A tweak that wasn't applied, and why.
pub type Refused = (String, String);
/// Writes down how applying one tweak ended. After a clean failure everything is as it was before.
fn settle(st: &mut State, prior: &std::collections::BTreeMap<String, Entry>, id: &str, r: &Result<(), Failure>) {
    match r {
        Ok(()) => {
            if let Some(e) = st.tweaks.get_mut(id) { e.status = Status::Applied; }
            let n = st.tweaks.get(id).map_or(0, |e| e.changes.len());
            st.record(Action::Applied, id, format!("Wartości: {n}. Zapis sprawdzony."));
        }
        Err(f) => {
            if f.clean {
                match prior.get(id) { Some(e) => { st.tweaks.insert(id.into(), e.clone()); } None => { st.tweaks.remove(id); } }
            } else if let Some(e) = st.tweaks.get_mut(id) {
                (e.status, e.drift_detected) = (Status::Applied, true);
            }
            st.record(Action::Failed, id, &f.msg);
        }
    }
}

pub struct Engine<'a> {
    pub sys: &'a dyn System,
    pub dns: &'a dyn DnsSystem,
    pub admin: &'a dyn Admin,
    pub path: &'a Path,
    pub build: u32,
    pub sid: String,
}

impl Engine<'_> {
    /// Admin writes go first: if the UAC prompt is declined, nothing has been touched yet.
    fn transition(&self, writes: Vec<Write>) -> Result<(), Failure> {
        let (admin, user): (Vec<_>, Vec<_>) = writes.into_iter().partition(|w| w.at.needs_admin());
        if !admin.is_empty() { self.admin.run(&Job::Registry { sid: self.sid.clone(), writes: admin.clone(), each: false })?; }
        write_all(self.sys, &user).map_err(|mut f| {
            if !admin.is_empty() {
                let back = admin.into_iter().rev().map(|w| Write { from: w.to, to: w.from, ..w }).collect();
                f.clean &= self.admin.run(&Job::Registry { sid: self.sid.clone(), writes: back, each: false }).is_ok();
            }
            f
        })
    }

    pub fn apply(&self, ids: &[String]) -> Result<String, String> {
        let mut plans = vec![];
        for id in ids {
            let t = defs::find(id).ok_or_else(|| format!("Nieznana zmiana: {id}"))?;
            if !t.supports(self.build) { return Err(format!("„{}” nie działa na tej wersji Windows.", t.title(false))); }
            plans.push((id.clone(), t.ops(self.build).map(|o| (o.at.clone(), o.target.clone())).collect()));
        }
        self.apply_plans(plans)
    }

    /// Like `apply`, for values that depend on the user's choice (one game's EXE) and need no administrator.
    pub fn apply_values(&self, id: &str, values: Vec<(Location, RegValue)>) -> Result<String, String> { self.apply_plans(vec![(id.into(), values)]) }

    fn apply_plans(&self, plans: Vec<(String, Vec<(Location, RegValue)>)>) -> Result<String, String> {
        let _l = state::lock();
        let mut st = state::load(self.path)?;
        let prior = st.tweaks.clone();
        let (writes, todo) = self.plan(&plans, &mut st)?;
        if todo.is_empty() { return Ok("Te ustawienia są już aktywne, nic nie zmieniono.".into()); }
        state::save(self.path, &st)?; // the backup is on disk before anything changes
        let r = self.transition(writes);
        for id in &todo { settle(&mut st, &prior, id, &r); }
        state::save(self.path, &st)?;
        match r {
            Ok(()) => Ok(format!("Zastosowano i sprawdzono: {}.", todo.len())),
            Err(f) if f.clean => Err(format!("{} Nic nie zostało zmienione.", f.msg)),
            Err(f) => Err(format!("{} Część zmian mogła zostać, użyj „Cofnij”.", f.msg)),
        }
    }

    /// Applies every tweak by itself: one that Windows refuses doesn't hold back the others. Still at most one UAC
    /// prompt. Returns the applied ids, and the failed ones with the reason.
    pub fn apply_each(&self, ids: &[String]) -> Result<(Vec<String>, Vec<Refused>), String> {
        let (mut plans, mut failed) = (vec![], vec![]);
        for id in ids {
            let Some(t) = defs::find(id).filter(|t| t.supports(self.build)) else { failed.push((id.clone(), "Nie działa na tej wersji Windows.".to_string())); continue };
            let values: Vec<(Location, RegValue)> = t.ops(self.build).map(|o| (o.at.clone(), o.target.clone())).collect();
            match values.iter().find_map(|(at, _)| self.sys.read(at).err()) { Some(e) => failed.push((id.clone(), e)), None => plans.push((id.clone(), values)) }
        }
        let _l = state::lock();
        let mut st = state::load(self.path)?;
        let prior = st.tweaks.clone();
        let (writes, todo) = self.plan(&plans, &mut st)?;
        if todo.is_empty() { return Ok((vec![], failed)); }
        state::save(self.path, &st)?; // the backup is on disk before anything changes
        let of = |list: &[Write], id: &str| list.iter().filter(|w| w.id == id).cloned().collect::<Vec<_>>();
        let (admin, user): (Vec<_>, Vec<_>) = writes.into_iter().partition(|w| w.at.needs_admin());
        // this account's part goes first: it can be put back without another prompt
        let mut results: Vec<(String, Result<(), Failure>)> = todo.iter().map(|id| (id.clone(), write_all(self.sys, &of(&user, id)))).collect();
        let admin: Vec<Write> = admin.into_iter().filter(|w| results.iter().any(|(id, r)| *id == w.id && r.is_ok())).collect();
        if !admin.is_empty() {
            let said = self.admin.run(&Job::Registry { sid: self.sid.clone(), writes: admin.clone(), each: true });
            for (id, r) in results.iter_mut().filter(|(_, r)| r.is_ok()) {
                // what counts is what is really there now
                let own = of(&admin, id);
                if own.iter().all(|w| self.sys.read(&w.at).as_ref() == Ok(&w.to)) { continue; }
                let untouched = own.iter().all(|w| self.sys.read(&w.at).as_ref() == Ok(&w.from));
                let back: Vec<Write> = of(&user, id).into_iter().rev().map(|w| Write { from: w.to, to: w.from, ..w }).collect();
                let msg = match (&said, own.as_slice()) {
                    (Err(f), _) => f.msg.clone(),
                    (_, [one]) => format!("Windows nie przyjął zmiany: {}", one.at.show()),
                    // the whole tweak was put back, so nothing shows which value was refused
                    _ => "Windows nie przyjął zmiany.".into(),
                };
                *r = Err(Failure { msg, clean: write_all(self.sys, &back).is_ok() && untouched });
            }
        }
        let mut applied = vec![];
        for (id, r) in results {
            settle(&mut st, &prior, &id, &r);
            match r { Ok(()) => applied.push(id), Err(f) => failed.push((id, f.msg)) }
        }
        state::save(self.path, &st)?;
        Ok((applied, failed))
    }

    /// Works out what has to be written, and puts the original values into the state.
    fn plan(&self, plans: &[(String, Vec<(Location, RegValue)>)], st: &mut State) -> Result<(Vec<Write>, Vec<String>), String> {
        let prior = st.tweaks.clone();
        let (mut writes, mut todo) = (vec![], vec![]);
        for (id, values) in plans {
            let old = prior.get(id);
            let mut changes = vec![];
            let mut pending = vec![];
            for (at, target) in values {
                let now = self.sys.read(at)?;
                // re-applying after drift keeps the very first original value
                let before = old.and_then(|e| e.changes.iter().find(|c| c.at == *at)).map_or(now.clone(), |c| c.before.clone());
                changes.push(Change { at: at.clone(), before, after: target.clone() });
                if now != *target { pending.push(Write { id: id.clone(), at: at.clone(), from: now, to: target.clone() }); }
            }
            if pending.is_empty() { continue; } // already set; not ours to claim
            writes.extend(pending);
            todo.push(id.clone());
            st.tweaks.insert(id.clone(), Entry {
                status: Status::Pending, drift_detected: false, applied_at: state::now(), last_verified_at: state::now(),
                source: "NEXUS".into(), nexus_version: crate::VERSION.into(), os_build: self.build, changes,
            });
        }
        Ok((writes, todo))
    }

    /// Adds a line to the history for something that can't be undone.
    pub fn note(&self, id: &str, detail: &str) -> Result<(), String> { self.log(Action::Cleaned, id, detail) }
    /// Adds a line to the saved history.
    pub fn log(&self, action: Action, id: &str, detail: &str) -> Result<(), String> {
        let _l = state::lock();
        let mut st = state::load(self.path)?;
        st.record(action, id, detail);
        state::save(self.path, &st)
    }

    /// Restores the original values. A value someone else changed after NEXUS is left as it is.
    pub fn revert(&self, ids: &[String]) -> Result<String, String> {
        let _l = state::lock();
        let mut st = state::load(self.path)?;
        let (mut writes, mut foreign, mut done) = (vec![], 0, vec![]);
        for id in ids {
            let Some(e) = st.tweaks.get(id) else { continue };
            for c in &e.changes {
                let now = self.sys.read(&c.at)?;
                if now == c.before { continue; }
                if now == c.after { writes.push(Write { id: id.clone(), at: c.at.clone(), from: now, to: c.before.clone() }); } else { foreign += 1; }
            }
            done.push(id.clone());
        }
        if let Err(f) = self.transition(writes) {
            for id in &done {
                if !f.clean { if let Some(e) = st.tweaks.get_mut(id) { e.drift_detected = true; } }
                st.record(Action::Failed, id, format!("Cofanie: {}", f.msg));
            }
            state::save(self.path, &st)?;
            return Err(f.msg);
        }
        for id in &done {
            st.tweaks.remove(id);
            st.record(Action::Reverted, id, "Przywrócono poprzednie wartości.");
        }
        state::save(self.path, &st)?;
        let note = if foreign > 0 { format!(" Wartości zmienione później poza NEXUS zostawiono bez zmian: {foreign}.") } else { String::new() };
        Ok(format!("Cofnięto: {}.{note}", done.len()))
    }

    /// Quiet startup check. Returns the ids that newly differ from what NEXUS set.
    pub fn verify(&self) -> Result<Vec<String>, String> {
        let _l = state::lock();
        let mut st = state::load(self.path)?;
        if st.tweaks.is_empty() && st.dns.is_empty() { return Ok(vec![]); }
        let mut news: Vec<(String, &str)> = vec![];
        let mut gone = vec![];
        for (id, e) in st.tweaks.iter_mut() {
            let mut now = vec![];
            for c in &e.changes { now.push(self.sys.read(&c.at)?); }
            let intact = e.changes.iter().zip(&now).all(|(c, v)| c.after == *v);
            if e.status == Status::Pending {
                // interrupted run: nothing written → forget it; otherwise keep it so it can be undone
                if !intact && e.changes.iter().zip(&now).all(|(c, v)| c.before == *v) { gone.push(id.clone()); continue; }
                e.status = Status::Applied;
            }
            if !intact && !e.drift_detected { news.push((id.clone(), "Wartość zmieniono poza NEXUS.")); }
            e.drift_detected = !intact;
            e.last_verified_at = state::now();
        }
        for id in &gone { st.tweaks.remove(id); }
        let mut dns_gone = vec![];
        for (guid, e) in st.dns.iter_mut() {
            let now = self.dns.read_dns(guid)?;
            if e.status == Status::Pending {
                if now == e.before && now != e.after { dns_gone.push(guid.clone()); continue; }
                e.status = Status::Applied;
            }
            if now != e.after && !e.drift_detected { news.push((format!("dns:{}", e.adapter_name), "Adresy DNS zmieniono poza NEXUS.")); }
            e.drift_detected = now != e.after;
        }
        for g in &dns_gone { st.dns.remove(g); }
        for (id, why) in &news { st.record(Action::Drift, id, *why); }
        state::save(self.path, &st)?;
        Ok(news.into_iter().map(|(id, _)| id).collect())
    }

    pub fn apply_dns(&self, guid: &str, adapter: &str, preset: &str, to: &DnsServers) -> Result<String, String> {
        let _l = state::lock();
        let mut st = state::load(self.path)?;
        let now = self.dns.read_dns(guid)?;
        if now == *to { return Ok("Ta karta używa już tych adresów DNS.".into()); }
        let prior = st.dns.get(guid).cloned();
        let id = format!("dns:{adapter}");
        let before = prior.as_ref().map_or(now.clone(), |e| e.before.clone());
        st.dns.insert(guid.into(), DnsEntry { status: Status::Pending, drift_detected: false, applied_at: state::now(), adapter_name: adapter.into(), preset: preset.into(), before: before.clone(), after: to.clone() });
        state::save(self.path, &st)?;
        if let Err(f) = self.admin.run(&Job::Dns { guid: guid.into(), from: now.clone(), to: to.clone() }) {
            if f.clean {
                match prior { Some(e) => { st.dns.insert(guid.into(), e); } None => { st.dns.remove(guid); } }
            } else if let Some(e) = st.dns.get_mut(guid) {
                (e.status, e.drift_detected) = (Status::Applied, true);
            }
            st.record(Action::Failed, &id, &f.msg);
            state::save(self.path, &st)?;
            return Err(f.msg);
        }
        if before == *to {
            st.dns.remove(guid); // back at the original settings: nothing left to undo
            st.record(Action::Reverted, &id, format!("{} → {}", now.show(false), to.show(false)));
        } else {
            if let Some(e) = st.dns.get_mut(guid) { e.status = Status::Applied; }
            st.record(Action::Applied, &id, format!("{preset}: {} → {}", now.show(false), to.show(false)));
        }
        state::save(self.path, &st)?;
        Ok(format!("{adapter}: ustawiono {preset}."))
    }

    pub fn revert_dns(&self, guid: &str) -> Result<String, String> {
        let _l = state::lock();
        let mut st = state::load(self.path)?;
        let Some(e) = st.dns.get(guid).cloned() else { return Ok("Nie ma czego cofać.".into()) };
        let now = self.dns.read_dns(guid)?;
        let id = format!("dns:{}", e.adapter_name);
        let ours = now == e.after;
        if ours {
            if let Err(f) = self.admin.run(&Job::Dns { guid: guid.into(), from: now, to: e.before.clone() }) {
                st.record(Action::Failed, &id, format!("Cofanie: {}", f.msg));
                state::save(self.path, &st)?;
                return Err(f.msg);
            }
        }
        st.dns.remove(guid);
        st.record(Action::Reverted, &id, if ours { e.before.show(false) } else { "DNS zmieniono wcześniej poza NEXUS, zostawiono bez zmian.".into() });
        state::save(self.path, &st)?;
        Ok(if ours { format!("{}: przywrócono {}.", e.adapter_name, e.before.show(false)) } else { format!("{}: DNS zmieniono wcześniej poza NEXUS, zostawiono bez zmian.", e.adapter_name) })
    }

    pub fn revert_all(&self) -> Result<String, String> {
        let st = { let _l = state::lock(); state::load(self.path)? };
        let ids: Vec<String> = st.tweaks.keys().cloned().collect();
        let mut out = vec![];
        if !ids.is_empty() { out.push(self.revert(&ids)?); }
        for g in st.dns.keys() { out.push(self.revert_dns(g)?); }
        Ok(if out.is_empty() { "Nie ma czego cofać.".into() } else { out.join(" ") })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tweaks::defs::Hive;
    use std::{cell::{Cell, RefCell}, collections::HashMap};

    /// In-memory Windows: registry + DNS. `refuse` names a value whose writes are silently ignored.
    #[derive(Default)]
    struct Fake { reg: RefCell<HashMap<String, RegValue>>, dns: RefCell<DnsServers>, refuse: Cell<Option<&'static str>>, cancel: Cell<bool>, prompts: Cell<u32> }
    impl System for Fake {
        fn read_raw(&self, h: Hive, k: &str, n: &str) -> Result<RegValue, String> { Ok(self.reg.borrow().get(&format!("{}\\{k}\\{n}", h.label())).cloned().unwrap_or(RegValue::Absent)) }
        fn write_raw(&self, h: Hive, k: &str, n: &str, v: &RegValue) -> Result<(), String> {
            if self.refuse.get() == Some(n) { return Ok(()); }
            let key = format!("{}\\{k}\\{n}", h.label());
            if *v == RegValue::Absent { self.reg.borrow_mut().remove(&key); } else { self.reg.borrow_mut().insert(key, v.clone()); }
            Ok(())
        }
        fn hibernation(&self) -> Result<bool, String> { Ok(!self.reg.borrow().contains_key("hibernation off")) }
        fn set_hibernation(&self, on: bool) -> Result<(), String> {
            if on { self.reg.borrow_mut().remove("hibernation off"); } else { self.reg.borrow_mut().insert("hibernation off".into(), RegValue::Absent); }
            Ok(())
        }
    }
    impl DnsSystem for Fake {
        fn read_dns(&self, _: &str) -> Result<DnsServers, String> { Ok(self.dns.borrow().clone()) }
        fn write_dns(&self, _: &str, s: &DnsServers) -> Result<(), String> { *self.dns.borrow_mut() = s.clone(); Ok(()) }
    }
    impl Admin for Fake {
        fn run(&self, job: &Job) -> Result<(), Failure> {
            self.prompts.set(self.prompts.get() + 1);
            if self.cancel.get() { return Err(Failure::clean("Anulowano.")); }
            // the job crosses a process boundary as JSON
            let job: Job = serde_json::from_str(&serde_json::to_string(job).unwrap()).unwrap();
            crate::tweaks::elevate::perform(&job, self, self)
        }
    }
    struct Bench { f: Fake, path: std::path::PathBuf }
    impl Bench {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("nexus-engine-{name}-{}.json", std::process::id()));
            let _ = std::fs::remove_file(&path);
            Bench { f: Fake::default(), path }
        }
        fn e(&self) -> Engine<'_> { Engine { sys: &self.f, dns: &self.f, admin: &self.f, path: &self.path, build: 26100, sid: "S-1-5-21-1-2-3-1001".into() } }
        fn st(&self) -> State { state::load(&self.path).unwrap() }
        fn live(&self, id: &str) -> Live { live(&self.f, 26100, defs::find(id).unwrap(), &self.st()) }
    }
    impl Drop for Bench { fn drop(&mut self) { let _ = std::fs::remove_file(&self.path); } }
    fn ids(l: &[&str]) -> Vec<String> { l.iter().map(|s| s.to_string()).collect() }

    #[test]
    fn every_tweak_applies_verifies_and_reverts_exactly() {
        for t in defs::all().iter().filter(|t| t.supports(26100)) {
            let b = Bench::new(&t.id);
            // a pre-existing value must come back, not just disappear
            let first = t.ops(26100).next().unwrap().at.clone();
            let odd = if first.flag.is_some() { RegValue::String { value: "0".into() } } else { RegValue::Dword { value: 1 + u32::from(t.ops(26100).next().unwrap().target == RegValue::Dword { value: 1 }) } };
            b.f.write(&first, &odd).unwrap();
            if first.via.is_some() { assert_eq!(b.f.read(&first).unwrap(), RegValue::Dword { value: 1 }); }
            let original = b.f.reg.borrow().clone();
            assert_eq!(b.live(&t.id), Live::Inactive, "{}", t.id);
            b.e().apply(&ids(&[&t.id])).unwrap();
            assert_eq!(b.live(&t.id), Live::AppliedByNexus, "{}", t.id);
            assert_eq!(b.st().tweaks[&t.id].status, Status::Applied);
            b.e().revert(&ids(&[&t.id])).unwrap();
            assert_eq!(*b.f.reg.borrow(), original, "{}", t.id);
            assert!(b.st().tweaks.is_empty());
            assert_eq!(b.st().history.len(), 2);
        }
    }

    #[test]
    fn refused_write_rolls_everything_back() {
        let b = Bench::new("refused");
        b.f.refuse.set(Some("AllowRecallEnablement"));
        assert!(b.e().apply(&ids(&["recall_off"])).is_err());
        assert!(b.f.reg.borrow().is_empty() && b.st().tweaks.is_empty());
        assert_eq!(b.st().history[0].action, Action::Failed);
    }

    #[test]
    fn a_refused_tweak_does_not_hold_back_the_others() {
        let ids = ["recall_off", "copilot_off", "game_mode_on", "menu_delay_short"].map(String::from);
        let values = |b: &Bench| b.f.reg.borrow().len();
        // one that needs the administrator, then one that doesn't
        for (refused, id) in [("AllowRecallEnablement", "recall_off"), ("MenuShowDelay", "menu_delay_short")] {
            let b = Bench::new(&format!("each-{id}"));
            b.f.refuse.set(Some(refused));
            let (on, failed) = b.e().apply_each(&ids).unwrap();
            assert_eq!((on.len(), failed.len(), failed[0].0.as_str(), b.f.prompts.get()), (3, 1, id, 1));
            assert!(failed[0].1.starts_with("Windows nie przyjął zmiany"), "{failed:?}");
            let st = state::load(&b.path).unwrap();
            assert!(!st.tweaks.contains_key(id) && st.tweaks.len() == 3 && st.tweaks.values().all(|e| e.status == Status::Applied && !e.drift_detected));
            b.f.refuse.set(None);
            b.e().revert(&ids).unwrap();
            assert_eq!(values(&b), 0);
        }
        // without the administrator the rest still goes in
        let b = Bench::new("each-declined");
        b.f.cancel.set(true);
        let (on, failed) = b.e().apply_each(&ids).unwrap();
        assert_eq!((on, failed.len()), (vec!["game_mode_on".to_string(), "menu_delay_short".into()], 2));
        assert!(failed.iter().all(|f| f.1 == "Anulowano."));
    }

    #[test]
    fn failing_user_write_also_undoes_the_admin_part() {
        let b = Bench::new("mixed");
        b.f.refuse.set(Some("AppCaptureEnabled"));
        assert!(b.e().apply(&ids(&["telemetry_min", "gamebar_capture_off"])).is_err());
        assert!(b.f.reg.borrow().is_empty() && b.st().tweaks.is_empty());
    }

    #[test]
    fn declined_uac_changes_nothing() {
        let b = Bench::new("uac");
        b.f.cancel.set(true);
        assert!(b.e().apply(&ids(&["telemetry_min", "advertising_id_off"])).is_err());
        assert!(b.f.reg.borrow().is_empty() && b.st().tweaks.is_empty());
    }

    #[test]
    fn one_prompt_for_many_and_none_for_user_tweaks() {
        let b = Bench::new("prompts");
        b.e().apply(&ids(&["telemetry_min", "recall_off", "advertising_id_off"])).unwrap();
        assert_eq!(b.f.prompts.get(), 1);
        b.e().apply(&ids(&["startup_delay_off"])).unwrap();
        assert_eq!(b.f.prompts.get(), 1);
        b.e().revert_all().unwrap();
        assert!(b.f.reg.borrow().is_empty());
    }

    #[test]
    fn drift_is_reported_once_and_foreign_values_survive_revert() {
        let b = Bench::new("drift");
        let at = &defs::find("advertising_id_off").unwrap().ops(26100).next().unwrap().at;
        b.f.write(at, &RegValue::Dword { value: 1 }).unwrap();
        b.e().apply(&ids(&["advertising_id_off"])).unwrap();
        assert!(b.e().verify().unwrap().is_empty());
        b.f.write(at, &RegValue::Dword { value: 7 }).unwrap();
        assert_eq!(b.e().verify().unwrap(), ["advertising_id_off"]);
        assert!(b.e().verify().unwrap().is_empty());
        assert_eq!(b.live("advertising_id_off"), Live::Drifted);
        // re-applying keeps the first original (1), not the drifted 7
        b.e().apply(&ids(&["advertising_id_off"])).unwrap();
        assert_eq!(b.st().tweaks["advertising_id_off"].changes[0].before, RegValue::Dword { value: 1 });
        b.f.write(at, &RegValue::Dword { value: 9 }).unwrap();
        b.e().revert(&ids(&["advertising_id_off"])).unwrap();
        assert_eq!(b.f.read(at).unwrap(), RegValue::Dword { value: 9 });
    }

    #[test]
    fn external_setting_is_not_claimed() {
        let b = Bench::new("external");
        let o = defs::find("gamebar_capture_off").unwrap().ops(26100).next().unwrap().clone();
        b.f.write(&o.at, &o.target).unwrap();
        assert_eq!(b.live("gamebar_capture_off"), Live::External);
        b.e().apply(&ids(&["gamebar_capture_off"])).unwrap();
        assert!(b.st().tweaks.is_empty());
    }

    #[test]
    fn interrupted_runs_are_resolved_at_startup() {
        let b = Bench::new("crash");
        b.e().apply(&ids(&["advertising_id_off", "telemetry_min"])).unwrap();
        let mut st = b.st();
        for e in st.tweaks.values_mut() { e.status = Status::Pending; }
        state::save(&b.path, &st).unwrap();
        // one was never written, the other was
        b.f.write(&st.tweaks["telemetry_min"].changes[0].at, &RegValue::Absent).unwrap();
        b.e().verify().unwrap();
        let st = b.st();
        assert!(!st.tweaks.contains_key("telemetry_min"));
        assert_eq!(st.tweaks["advertising_id_off"].status, Status::Applied);
    }

    #[test]
    fn unsupported_windows_is_refused() {
        let b = Bench::new("old");
        let mut e = b.e();
        e.build = 19045;
        assert!(e.apply(&ids(&["recall_off"])).is_err());
        assert!(b.f.reg.borrow().is_empty());
    }

    #[test]
    fn dns_keeps_the_first_original_and_restores_it() {
        let b = Bench::new("dns");
        let s = |v4: &[&str]| DnsServers { ipv4: v4.iter().map(|a| a.parse().unwrap()).collect(), ipv6: vec![] };
        *b.f.dns.borrow_mut() = s(&["192.168.1.1"]);
        b.e().apply_dns("{g}", "Ethernet", "Quad9", &s(&["9.9.9.9"])).unwrap();
        b.e().apply_dns("{g}", "Ethernet", "Cloudflare", &s(&["1.1.1.1", "1.0.0.1"])).unwrap();
        assert_eq!(b.st().dns["{g}"].before, s(&["192.168.1.1"]));
        b.e().revert_dns("{g}").unwrap();
        assert_eq!(*b.f.dns.borrow(), s(&["192.168.1.1"]));
        assert!(b.st().dns.is_empty());
    }

    #[test]
    fn game_gpu_choice_keeps_other_settings_of_that_game() {
        let b = Bench::new("gpu");
        let path = "D:\\Gry\\gra.exe";
        let v = crate::games::gpu_values(path);
        let whole = Location { flag: None, ..v[0].0.clone() };
        b.f.write(&whole, &RegValue::String { value: "AutoHDREnable=1;".into() }).unwrap();
        b.e().apply_values(&crate::games::gpu_id(path), v).unwrap();
        assert_eq!(b.f.read(&whole).unwrap(), RegValue::String { value: "AutoHDREnable=1;GpuPreference=2;".into() });
        b.e().revert_all().unwrap();
        assert_eq!(b.f.read(&whole).unwrap(), RegValue::String { value: "AutoHDREnable=1;".into() });
        assert_eq!(b.f.prompts.get(), 0);
    }

    #[test]
    fn quiet_mode_is_undone_after_a_crash() {
        let b = Bench::new("session");
        crate::games::start_session(&b.e()).unwrap();
        assert_eq!(b.f.reg.borrow().len(), 1);
        // NEXUS dies here; the next start finds the entry and undoes it
        assert!(b.st().tweaks.contains_key(crate::games::SESSION));
        crate::games::end_session(&b.e()).unwrap();
        assert!(b.f.reg.borrow().is_empty() && b.st().tweaks.is_empty());
        // notifications were already off before the game: nothing to claim, nothing to undo
        let at = &crate::games::tests_session_location();
        b.f.write(at, &RegValue::Dword { value: 0 }).unwrap();
        crate::games::start_session(&b.e()).unwrap();
        crate::games::end_session(&b.e()).unwrap();
        assert_eq!(b.f.read(at).unwrap(), RegValue::Dword { value: 0 });
    }

    #[test]
    fn helper_accepts_only_known_locations() {
        let f = Fake::default();
        let at = Location { hive: Hive::Hklm, key: "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run".into(), name: "evil".into(), flag: None, via: None };
        let w = Write { id: "recall_off".into(), at, from: RegValue::Absent, to: RegValue::String { value: "x".into() } };
        assert!(crate::tweaks::elevate::perform(&Job::Registry { sid: "S-1-5-21-1".into(), writes: vec![w], each: false }, &f, &f).is_err());
        assert!(f.reg.borrow().is_empty());
    }
}
