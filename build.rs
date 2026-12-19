//! Embeds the Windows resources (app icon + version info) into the EXE.
fn main() {
    println!("cargo:rerun-if-changed=assets/nexus.rc");
    println!("cargo:rerun-if-changed=assets/nexus.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let version = env!("CARGO_PKG_VERSION");
    let mut parts = version.split('.').map(|p| p.parse::<u16>().unwrap_or(0));
    let macros = [
        format!("NEXUS_VER_MAJOR={}", parts.next().unwrap_or(0)),
        format!("NEXUS_VER_MINOR={}", parts.next().unwrap_or(0)),
        format!("NEXUS_VER_PATCH={}", parts.next().unwrap_or(0)),
        format!("NEXUS_VER_STR=\\\"{version}\\\""),
    ];
    embed_resource::compile("assets/nexus.rc", &macros).manifest_optional().unwrap();
}
