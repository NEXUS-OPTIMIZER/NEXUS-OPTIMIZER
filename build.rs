//! Embeds the Windows resources (app icon + version info) into the EXE.
//! `assets/nexus.rc` is a template: the version and the absolute icon path are filled in here and the
//! result is compiled from OUT_DIR, so neither MSVC rc.exe nor MinGW windres needs quoted macro arguments.
use std::path::PathBuf;

/// Compiles `sensors/Sensors.cs` with the C# compiler of Windows and puts its libraries inside.
/// The result is published next to NEXUS instead of being packed into it.
fn sensors(manifest: &std::path::Path, out: &std::path::Path) {
    let dir = manifest.join("sensors");
    println!("cargo:rerun-if-changed=sensors");
    let csc = PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into())).join("Microsoft.NET\\Framework64\\v4.0.30319\\csc.exe");
    let mut c = std::process::Command::new(&csc);
    c.current_dir(&dir).args(["-nologo", "-optimize", "-platform:x64", "-target:exe", "-r:lib\\LibreHardwareMonitorLib.dll"]);
    for lib in std::fs::read_dir(dir.join("lib")).expect("sensors/lib").flatten().filter(|f| f.path().extension().is_some_and(|e| e == "dll")) {
        let name = lib.file_name().to_string_lossy().into_owned();
        c.arg(format!("-resource:lib\\{name},{name}"));
    }
    let r = c.arg(format!("-out:{}", out.join("nexus-sensors.exe").display())).arg("Sensors.cs").output().unwrap_or_else(|e| panic!("{}: {e}", csc.display()));
    assert!(r.status.success(), "Sensors.cs: {}", String::from_utf8_lossy(&r.stdout));
    // NEXUS starts the reader only when it is exactly the file built here
    let built = out.join("nexus-sensors.exe");
    let hash = std::process::Command::new("certutil").arg("-hashfile").arg(&built).arg("SHA256").output().expect("certutil");
    let hash = String::from_utf8_lossy(&hash.stdout).lines().map(str::trim).find(|l| l.len() == 64 && l.chars().all(|c| c.is_ascii_hexdigit())).expect("SHA256").to_lowercase();
    println!("cargo:rustc-env=NEXUS_SENSORS_SHA256={hash}");
    // next to the finished EXE
    let profile = std::env::var("PROFILE").expect("PROFILE");
    if let Some(dir) = out.ancestors().find(|d| d.file_name().is_some_and(|n| n.to_string_lossy() == profile)) { std::fs::copy(&built, dir.join("nexus-sensors.exe")).expect("copy nexus-sensors.exe"); }
}

fn main() {
    println!("cargo:rerun-if-changed=assets/nexus.rc");
    println!("cargo:rerun-if-changed=assets/nexus.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    sensors(&manifest, &out);
    let version = env!("CARGO_PKG_VERSION");
    let mut parts = version.split('.').map(|p| p.parse::<u16>().unwrap_or(0));
    let (major, minor, patch) = (parts.next().unwrap_or(0), parts.next().unwrap_or(0), parts.next().unwrap_or(0));
    // forward slashes are accepted by both resource compilers and need no escaping
    let icon = manifest.join("assets").join("nexus.ico").to_string_lossy().replace('\\', "/");
    let template = std::fs::read_to_string(manifest.join("assets").join("nexus.rc")).expect("read assets/nexus.rc");
    let rc = template
        .replace("@ICON_PATH@", &icon)
        .replace("@VER_MAJOR@", &major.to_string())
        .replace("@VER_MINOR@", &minor.to_string())
        .replace("@VER_PATCH@", &patch.to_string())
        .replace("@VER_STR@", version);
    let generated = out.join("nexus.rc");
    std::fs::write(&generated, rc).expect("write generated nexus.rc");
    embed_resource::compile(&generated, embed_resource::NONE).manifest_optional().unwrap();
}
