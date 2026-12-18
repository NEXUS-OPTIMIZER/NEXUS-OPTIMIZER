use eframe::egui;
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::thread;

const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const RELEASES_API: &str = "https://api.github.com/repos/jakiszjeb/NEXUS-OPTIMIZER/releases/latest";

#[derive(Default)]
struct NexusApp {
    scan: String,
    scanning: bool,
    scan_rx: Option<Receiver<String>>,
    update: String,
    checking_update: bool,
    update_rx: Option<Receiver<String>>,
    release_url: Option<String>,
}

impl NexusApp {
    fn start_scan(&mut self) {
        let (tx, rx) = mpsc::channel();
        self.scan_rx = Some(rx);
        self.scanning = true;
        thread::spawn(move || {
            let script = r#"$os=Get-CimInstance Win32_OperatingSystem; $cpu=Get-CimInstance Win32_Processor | Select-Object -First 1; $ram=[math]::Round($os.TotalVisibleMemorySize/1MB,1); $gpu=(Get-CimInstance Win32_VideoController | ForEach-Object {$_.Name}) -join ', '; @("Windows: $($os.Caption) (build $($os.BuildNumber))","CPU: $($cpu.Name)","RAM: $ram GB","GPU: $gpu","Last boot: $($os.LastBootUpTime)") -join [Environment]::NewLine"#;
            let output = Command::new("powershell")
                .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script])
                .output();
            let result = match output {
                Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_string(),
                Ok(o) => format!("Scan failed: {}", String::from_utf8_lossy(&o.stderr)),
                Err(e) => format!("Could not start PowerShell: {e}"),
            };
            let _ = tx.send(result);
        });
    }

    fn check_updates(&mut self) {
        let (tx, rx) = mpsc::channel();
        self.update_rx = Some(rx);
        self.checking_update = true;
        thread::spawn(move || {
            let result = (|| -> Result<(String, String), String> {
                let response = reqwest::blocking::Client::builder()
                    .user_agent("NEXUS-OPTIMIZER")
                    .build().map_err(|e| e.to_string())?
                    .get(RELEASES_API).send().map_err(|e| e.to_string())?
                    .error_for_status().map_err(|e| e.to_string())?;
                let json: serde_json::Value = response.json().map_err(|e| e.to_string())?;
                let tag = json["tag_name"].as_str().ok_or("Release has no tag_name")?.to_string();
                let url = json["html_url"].as_str().unwrap_or("https://github.com/jakiszjeb/NEXUS-OPTIMIZER/releases").to_string();
                Ok((tag, url))
            })();
            let message = match result {
                Ok((tag, url)) => format!("{tag}|{url}"),
                Err(e) => format!("ERROR|{e}"),
            };
            let _ = tx.send(message);
        });
    }
}

impl eframe::App for NexusApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(rx) = &self.scan_rx {
            if let Ok(result) = rx.try_recv() {
                self.scan = result;
                self.scanning = false;
                self.scan_rx = None;
            }
        }
        if let Some(rx) = &self.update_rx {
            if let Ok(result) = rx.try_recv() {
                self.checking_update = false;
                self.update_rx = None;
                if let Some(err) = result.strip_prefix("ERROR|") {
                    self.update = format!("Update check failed: {err}");
                    self.release_url = None;
                } else if let Some((tag, url)) = result.split_once('|') {
                    self.update = if tag.trim_start_matches('v') == CURRENT_VERSION {
                        format!("You're up to date ({tag}).")
                    } else {
                        format!("New release available: {tag} (current: v{CURRENT_VERSION}).")
                    };
                    self.release_url = Some(url.to_string());
                }
            }
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(250));

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(12.0);
            ui.heading("NEXUS OPTIMIZER");
            ui.label(format!("Version {CURRENT_VERSION} • Windows x64"));
            ui.separator();
            ui.heading("System Scanner");
            ui.label("Read-only hardware and Windows information. No settings are changed.");
            if ui.add_enabled(!self.scanning, egui::Button::new(if self.scanning { "Scanning..." } else { "Run system scan" })).clicked() {
                self.start_scan();
            }
            if !self.scan.is_empty() {
                ui.add_space(8.0);
                ui.group(|ui| { ui.label(egui::RichText::new(&self.scan).monospace()); });
            }
            ui.add_space(18.0);
            ui.heading("Updates");
            if ui.add_enabled(!self.checking_update, egui::Button::new(if self.checking_update { "Checking..." } else { "Check for updates" })).clicked() {
                self.check_updates();
            }
            if !self.update.is_empty() { ui.label(&self.update); }
            if let Some(url) = &self.release_url {
                if ui.link("Open GitHub Releases").clicked() {
                    let _ = webbrowser_open(url);
                }
            }
            ui.add_space(18.0);
            ui.separator();
            ui.label("Optimization features are not enabled yet. Future tweaks will be explained and require confirmation.");
        });
    }
}

fn webbrowser_open(url: &str) -> Result<(), std::io::Error> {
    #[cfg(target_os = "windows")]
    { Command::new("cmd").args(["/C", "start", "", url]).spawn().map(|_| ()) }
    #[cfg(not(target_os = "windows"))]
    { let _ = url; Ok(()) }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([760.0, 620.0]).with_min_inner_size([620.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native("NEXUS OPTIMIZER", options, Box::new(|_cc| { let mut app = NexusApp::default(); app.check_updates(); Ok(Box::new(app)) }))
}
