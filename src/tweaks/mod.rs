//! Reversible system tweaks: detect → back up → apply → verify → revert.
//!
//! * `defs`    – tweak definitions, embedded from `assets/tweaks.json`
//! * `system`  – typed access to the registry (and `powercfg` for hibernation)
//! * `state`   – `state.json`: what NEXUS changed, values before/after, history
//! * `engine`  – the flow itself, independent of the real system so it can be tested
//! * `elevate` – the small UAC helper that performs the writes needing administrator rights
pub mod defs;
pub mod elevate;
pub mod engine;
pub mod state;
pub mod system;
