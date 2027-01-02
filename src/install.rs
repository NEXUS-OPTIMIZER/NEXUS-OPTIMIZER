//! Installation helpers and persistent app settings:
//! a stable install location, desktop / Start-menu shortcuts, starting with Windows (into the tray),
//! and a small key=value settings file. Every action here is started by the user from the UI.
use std::path::PathBuf;

/// Registry value name used for "start with Windows".
const RUN_VALUE: &str = "NEXUS Optimizer";
const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

pub fn app_data_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("NEXUS-OPTIMIZER")
}

/// `%LOCALAPPDATA%\Programs\NEXUS Optimizer` — per-user, no admin rights needed (like most modern apps).
pub fn install_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("Programs").join("NEXUS Optimizer")
}
pub fn installed_exe() -> PathBuf { install_dir().join("nexus-optimizer.exe") }

/// True when this process runs from the install location.
pub fn running_installed() -> bool {
    match (std::env::current_exe().ok().and_then(|p| p.canonicalize().ok()), installed_exe().canonicalize().ok()) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// The EXE shortcuts and autostart should point to: the installed copy if present, else this one.
pub fn launch_target() -> PathBuf {
    let installed = installed_exe();
    if installed.is_file() { installed } else { std::env::current_exe().unwrap_or(installed) }
}

/// Copies this EXE to the install location (overwrites an older copy). Returns the installed path.
pub fn install() -> Result<PathBuf, String> {
    let target = installed_exe();
    if running_installed() { return Ok(target); }
    let source = std::env::current_exe().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(install_dir()).map_err(|e| format!("Nie można utworzyć folderu instalacji: {e}"))?;
    std::fs::copy(&source, &target).map_err(|e| format!("Nie można skopiować programu (czy jest uruchomiony z folderu instalacji?): {e}"))?;
    Ok(target)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Shortcut { Desktop, StartMenu }

fn shortcut_path(kind: Shortcut) -> Option<PathBuf> {
    // Known-folder paths resolved by the shell (handles OneDrive-redirected desktops)
    let folder = match kind { Shortcut::Desktop => "Desktop", Shortcut::StartMenu => "Programs" };
    let out = crate::powershell_command()
        .args(["-NoProfile", "-NonInteractive", "-Command", &format!("[Environment]::GetFolderPath('{folder}')")])
        .output()
        .ok()?;
    let dir = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if dir.is_empty() { None } else { Some(PathBuf::from(dir).join("NEXUS Optimizer.lnk")) }
}

pub fn shortcut_exists(kind: Shortcut) -> bool { shortcut_path(kind).map(|p| p.is_file()).unwrap_or(false) }

/// Creates (or refreshes) a shortcut with the NEXUS icon pointing at [`launch_target`].
pub fn create_shortcut(kind: Shortcut) -> Result<PathBuf, String> {
    let lnk = shortcut_path(kind).ok_or("Nie można ustalić folderu skrótu.")?;
    let target = launch_target();
    // Paths go through environment variables, never into the script text.
    let script = "$ws = New-Object -ComObject WScript.Shell; $s = $ws.CreateShortcut($env:NX_LNK); \
                  $s.TargetPath = $env:NX_TARGET; $s.WorkingDirectory = $env:NX_DIR; \
                  $s.IconLocation = $env:NX_TARGET + ',0'; $s.Description = 'NEXUS Optimizer'; $s.Save()";
    let out = crate::powershell_command()
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("NX_LNK", &lnk)
        .env("NX_TARGET", &target)
        .env("NX_DIR", target.parent().unwrap_or(&target))
        .output()
        .map_err(|e| e.to_string())?;
    if lnk.is_file() { Ok(lnk) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
}

/// Shortcuts on the desktop that switch the graphics card: file name and the word after `--card`. The old ones go first,
/// whatever they are called, so an empty list removes them.
pub fn card_shortcuts(list: &[(String, &str)]) -> Result<(), String> {
    let script = "$ws = New-Object -ComObject WScript.Shell; $d = [Environment]::GetFolderPath('Desktop'); \
                  Get-ChildItem -LiteralPath $d -Filter '*.lnk' | ForEach-Object { $o = $ws.CreateShortcut($_.FullName); if ($o.Arguments -like '--card *' -and $o.TargetPath -like '*nexus*') { Remove-Item -LiteralPath $_.FullName } }; \
                  foreach ($l in ($env:NX_LIST -split '[|]' | Where-Object { $_ })) { $n, $w = $l -split '[*]'; $s = $ws.CreateShortcut((Join-Path $d ($n + '.lnk'))); \
                  $s.TargetPath = $env:NX_TARGET; $s.Arguments = '--card ' + $w; $s.WorkingDirectory = $env:NX_DIR; $s.IconLocation = $env:NX_TARGET + ',0'; $s.Description = 'NEXUS Optimizer'; $s.Save(); \
                  if (-not (Test-Path -LiteralPath (Join-Path $d ($n + '.lnk')))) { exit 1 } }";
    let target = std::env::current_exe().map_err(|e| e.to_string())?;
    let out = crate::powershell_command()
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("NX_LIST", list.iter().map(|(n, w)| format!("{n}*{w}")).collect::<Vec<_>>().join("|"))
        .env("NX_TARGET", &target)
        .env("NX_DIR", target.parent().unwrap_or(&target))
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() { Ok(()) } else { Err("Nie udało się utworzyć skrótów na pulpicie.".into()) }
}

pub fn autostart_enabled() -> bool {
    crate::hidden_command("reg").args(["query", RUN_KEY, "/v", RUN_VALUE]).output().map(|o| o.status.success()).unwrap_or(false)
}

/// Starts NEXUS minimised to the tray when Windows starts (current user only).
pub fn set_autostart(on: bool) -> Result<(), String> {
    let out = if on {
        let value = format!("\"{}\" --tray", launch_target().display());
        crate::hidden_command("reg").args(["add", RUN_KEY, "/v", RUN_VALUE, "/t", "REG_SZ", "/d", &value, "/f"]).output()
    } else {
        crate::hidden_command("reg").args(["delete", RUN_KEY, "/v", RUN_VALUE, "/f"]).output()
    }
    .map_err(|e| e.to_string())?;
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
}

/// What is currently set up on this PC (checked in the background — the shortcut checks start PowerShell).
#[derive(Clone, Copy, Default)]
pub struct Status { pub installed: bool, pub running_installed: bool, pub desktop: bool, pub start_menu: bool, pub autostart: bool }

static STATUS: std::sync::Mutex<Option<Status>> = std::sync::Mutex::new(None);
static STATUS_PENDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Latest known status (None until the first background check finishes).
pub fn status() -> Option<Status> { STATUS.lock().ok().and_then(|s| *s) }

/// Re-checks the status on a background thread and repaints when done.
pub fn refresh_status(ctx: &eframe::egui::Context) {
    use std::sync::atomic::Ordering;
    if STATUS_PENDING.swap(true, Ordering::Relaxed) { return; }
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let s = Status {
            installed: installed_exe().is_file(),
            running_installed: running_installed(),
            desktop: shortcut_exists(Shortcut::Desktop),
            start_menu: shortcut_exists(Shortcut::StartMenu),
            autostart: autostart_enabled(),
        };
        if let Ok(mut g) = STATUS.lock() { *g = Some(s); }
        STATUS_PENDING.store(false, Ordering::Relaxed);
        ctx.request_repaint();
    });
}

// ───────────────────────────── settings ─────────────────────────────
/// Small persistent settings (key=value lines in `%APPDATA%\NEXUS-OPTIMIZER\settings.txt`).
#[derive(Clone, Copy, PartialEq)]
pub struct Settings {
    /// Install verified updates automatically (on exit, or right away while NEXUS sits in the tray).
    pub auto_update: bool,
    /// Ask GitHub for a newer version at startup.
    pub check_updates: bool,
    /// Closing the window keeps NEXUS in the tray instead of quitting.
    pub close_to_tray: bool,
    pub overlay_tint: f32,
    pub overlay_refract: bool,
    /// Once a week the quick, read-only check-up runs by itself and speaks up only about problems.
    pub auto_checkup: bool,
    /// Write down which programs load the computer while nobody uses it. Only the user turns it on.
    pub watch_load: bool,
    pub look: crate::theme::Look,
}

impl Default for Settings {
    fn default() -> Self { Settings { auto_update: false, check_updates: true, close_to_tray: true, overlay_tint: 0.12, overlay_refract: true, auto_checkup: true, watch_load: false, look: Default::default() } }
}

fn settings_file() -> PathBuf { app_data_dir().join("settings.txt") }

impl Settings {
    pub fn load() -> Settings {
        let mut s = Settings::default();
        if let Ok(text) = std::fs::read_to_string(settings_file()) {
            for line in text.lines() {
                let Some((k, v)) = line.split_once('=') else { continue };
                let (k, v) = (k.trim(), v.trim());
                let b = v == "1" || v.eq_ignore_ascii_case("true");
                match k {
                    "auto_update" => s.auto_update = b,
                    "check_updates" => s.check_updates = b,
                    "close_to_tray" => s.close_to_tray = b,
                    "overlay_refract" => s.overlay_refract = b,
                    "auto_checkup" => s.auto_checkup = b,
                    "watch_load" => s.watch_load = b,
                    "theme" => s.look.theme = crate::theme::theme_at(v),
                    "accent" => s.look.accent = crate::theme::accent_at(v),
                    "glow" => s.look.glow = b,
                    "motion" => s.look.motion = b,
                    "overlay_tint" => if let Ok(f) = v.parse::<f32>() { s.overlay_tint = f.clamp(0.0, 1.0) },
                    _ => {}
                }
            }
        }
        s
    }
    pub fn save(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(app_data_dir())?;
        let b = |v: bool| if v { "1" } else { "0" };
        std::fs::write(
            settings_file(),
            format!(
                "auto_update={}\ncheck_updates={}\nclose_to_tray={}\noverlay_refract={}\noverlay_tint={:.3}\nauto_checkup={}\nwatch_load={}\ntheme={}\naccent={}\nglow={}\nmotion={}\n",
                b(self.auto_update), b(self.check_updates), b(self.close_to_tray), b(self.overlay_refract), self.overlay_tint, b(self.auto_checkup), b(self.watch_load),
                self.look.theme_id(), self.look.accent_id(), b(self.look.glow), b(self.look.motion)
            ),
        )
    }
}
