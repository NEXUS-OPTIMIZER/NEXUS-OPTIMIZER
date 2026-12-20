//! Tweak definitions. They are compiled into the EXE, so the elevated helper never trusts a file on disk.
//! Never delete a shipped definition: entries in `state.json` need it to be reverted.
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Hive {
    #[serde(rename = "HKCU")]
    Hkcu,
    #[serde(rename = "HKLM")]
    Hklm,
}
impl Hive {
    pub fn label(self) -> &'static str { match self { Hive::Hkcu => "HKCU", Hive::Hklm => "HKLM" } }
}

/// A registry value as read from the system. `Absent` is a real state: reverting to it deletes the value.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum RegValue {
    Absent,
    Dword { value: u32 },
    String { value: String },
    /// Any other registry type, kept byte for byte.
    Raw { reg_type: u32, hex: String },
}
impl RegValue {
    pub fn show(&self) -> String {
        match self {
            RegValue::Absent => "—".into(),
            RegValue::Dword { value } => value.to_string(),
            RegValue::String { value } => format!("„{value}”"),
            RegValue::Raw { hex, .. } => format!("0x{hex}"),
        }
    }
}

/// Where a value lives. `flag` addresses one `name=value;` item inside a REG_SZ, leaving its neighbours alone.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct Location {
    pub hive: Hive,
    pub key: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flag: Option<String>,
    /// `powercfg`: read from the registry, changed through `powercfg /hibernate`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
}
impl Location {
    /// Policy keys are writable by administrators only, even under HKCU.
    pub fn needs_admin(&self) -> bool {
        let k = self.key.to_ascii_lowercase();
        self.hive == Hive::Hklm || k.starts_with("software\\policies") || k.contains("\\currentversion\\policies")
    }
    pub fn show(&self) -> String {
        if self.via.is_some() { return "powercfg /hibernate".into(); }
        let flag = self.flag.as_ref().map(|f| format!(" [{f}]")).unwrap_or_default();
        format!("{}\\{}\\{}{flag}", self.hive.label(), self.key, self.name)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Op {
    #[serde(flatten)]
    pub at: Location,
    pub target: RegValue,
    #[serde(default, rename = "maxOsBuild", skip_serializing_if = "Option::is_none")]
    pub max_os_build: Option<u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tweak {
    pub id: String,
    pub category: String,
    pub icon: String,
    title: String,
    title_en: String,
    description: String,
    description_en: String,
    pub supported_versions: Vec<String>,
    pub min_os_build: u32,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    warning: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    warning_en: Option<String>,
    ops: Vec<Op>,
}
impl Tweak {
    pub fn title(&self, en: bool) -> &str { if en { &self.title_en } else { &self.title } }
    pub fn description(&self, en: bool) -> &str { if en { &self.description_en } else { &self.description } }
    pub fn warning(&self, en: bool) -> Option<&str> { if en { self.warning_en.as_deref() } else { self.warning.as_deref() } }
    pub fn supports(&self, build: u32) -> bool {
        build >= self.min_os_build && self.supported_versions.iter().any(|v| v == os_name(build))
    }
    /// Operations that exist on this Windows build.
    pub fn ops(&self, build: u32) -> impl Iterator<Item = &Op> { self.ops.iter().filter(move |o| o.max_os_build.is_none_or(|m| build <= m)) }
    pub fn needs_admin(&self, build: u32) -> bool { self.ops(build).any(|o| o.at.needs_admin()) }
    pub fn owns(&self, at: &Location) -> bool { self.ops.iter().any(|o| o.at == *at) }
}

/// Windows 11 still reports major version 10; the build number tells them apart.
pub fn os_name(build: u32) -> &'static str { if build >= 22000 { "win11" } else { "win10" } }

#[derive(Deserialize)]
struct File { tweaks: Vec<Tweak> }

pub fn all() -> &'static [Tweak] {
    static T: OnceLock<Vec<Tweak>> = OnceLock::new();
    T.get_or_init(|| serde_json::from_str::<File>(include_str!("../../assets/tweaks.json")).expect("assets/tweaks.json is valid (covered by a test)").tweaks)
}
pub fn find(id: &str) -> Option<&'static Tweak> { all().iter().find(|t| t.id == id) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn definitions_are_consistent() {
        let mut ids = std::collections::HashSet::new();
        for t in all() {
            assert!(ids.insert(&t.id), "duplicate id {}", t.id);
            assert!(!t.ops.is_empty());
            assert_eq!(t.warning.is_some(), t.warning_en.is_some());
            assert!(["ai", "privacy", "gaming", "comfort", "system"].contains(&t.category.as_str()));
            assert!(t.tags.iter().all(|x| ["test", "restart", "signout", "power"].contains(&x.as_str())));
            for o in &t.ops { assert_ne!(o.target, RegValue::Absent); }
        }
    }
    #[test]
    fn windows_version_gates() {
        let recall = find("recall_off").unwrap();
        assert!(!recall.supports(19045) && !recall.supports(22631) && recall.supports(26100));
        assert!(find("telemetry_min").unwrap().supports(19045));
        let copilot = find("copilot_off").unwrap();
        assert_eq!((copilot.ops(22631).count(), copilot.ops(26100).count()), (2, 1));
    }
    #[test]
    fn user_policy_keys_need_admin() {
        assert!(find("bing_search_off").unwrap().needs_admin(26100));
        assert!(!find("advertising_id_off").unwrap().needs_admin(26100));
        assert!(!find("startup_delay_off").unwrap().needs_admin(26100));
    }
}
