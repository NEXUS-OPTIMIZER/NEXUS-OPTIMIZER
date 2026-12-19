#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod optimization_catalog;
use eframe::egui;
use std::{process::Command,sync::{Arc,atomic::{AtomicBool,Ordering},mpsc::{self,Receiver,Sender}},thread};
use sysinfo::System;
use sha2::Digest;
const VERSION:&str=env!("CARGO_PKG_VERSION");
const RELEASES:&str="https://api.github.com/repos/jakiszjeb/NEXUS-OPTIMIZER/releases/latest";
#[derive(Clone,Copy,PartialEq)] enum Kind{System,Hardware,Drivers,DriverUpdates,Monitor,Gaming,Privacy,Apps,Network,Benchmark}
#[derive(Clone,Default)] struct OverlayMetrics{cpu:f32,cpu_clock_mhz:Option<u64>,ram_used_gb:f32,ram_total_gb:f32,gpu:Option<f32>,gpu_temp:Option<f32>,gpu_clock:Option<u32>,vram_used_gb:Option<f32>,vram_total_gb:Option<f32>,fps:Option<f32>,frametime_ms:Option<f32>,one_percent_low:Option<f32>,game:String,frame_status:String}
struct Check{name:&'static str,cmd:&'static str}
enum Event{Progress(f32,String,String),Done(Vec<(String,String)>)}
#[derive(Clone,Copy,PartialEq)] enum ChangeKind{Standard,Registry,Wifi}
struct Change{name:String,description:String,kind:ChangeKind,selected:bool}
struct App{busy:bool,expanded:bool,p:f32,now:String,next:String,rows:Vec<(String,String)>,system_rows:Vec<(String,String)>,hardware_rows:Vec<(String,String)>,driver_rows:Vec<(String,String)>,driver_update_rows:Vec<(String,String)>,monitor_rows:Vec<(String,String)>,gaming_rows:Vec<(String,String)>,privacy_rows:Vec<(String,String)>,app_rows:Vec<(String,String)>,network_rows:Vec<(String,String)>,benchmark_rows:Vec<(String,String)>,lang_en:bool,rx:Option<Receiver<Event>>,update:String,urx:Option<Receiver<String>>,url:Option<String>,update_asset:Option<String>,update_checksum:Option<String>,download_rx:Option<Receiver<Result<std::path::PathBuf,String>>>,downloading_update:bool,downloaded_update:Option<std::path::PathBuf>,update_status:String,update_install_dialog:bool,update_rollback_dialog:bool,previous_update:Option<std::path::PathBuf>,changes:Vec<Change>,tab:usize,backup_dialog:bool,backup_choice:bool,rollback_note:String,agreement_accepted:bool,agreement_checked:bool,active_kind:Option<Kind>,monitor_started:bool,last_monitor_refresh:std::time::Instant,export_note:String,gaming_dialog:bool,restore_dialog:bool,restore_gaming_only:bool,install_dialog:bool,driver_restore_dialog:bool,installing:bool,install_rx:Option<Receiver<String>>,install_status:String,driver_updates_checked:bool,driver_update_count:usize,profile:String,catalog_search:String,catalog_category:String,maintenance_dialog:bool,maintenance_status:String,maintenance_preview:String,power_dialog:bool,power_rollback_dialog:bool,power_status:String,mouse_dialog:bool,mouse_status:String,startup_dialog:bool,startup_status:String,startup_entries:Vec<(String,String,String,String)>,startup_selected:Vec<bool>,apply_selected_dialog:bool,apply_selected_status:String,catalog_selected:Vec<bool>,catalog_apply_dialog:bool,catalog_detail:Option<usize>,overlay_enabled:bool,overlay_metrics:OverlayMetrics,overlay_history:Vec<OverlayMetrics>,overlay_rx:Option<Receiver<OverlayMetrics>>,overlay_stop:Option<Arc<AtomicBool>>}
impl Default for App{fn default()->Self{Self{busy:false,expanded:true,p:0.0,now:String::new(),next:String::new(),rows:vec![],system_rows:vec![],hardware_rows:vec![],driver_rows:vec![],driver_update_rows:vec![],monitor_rows:vec![],gaming_rows:vec![],privacy_rows:vec![],app_rows:vec![],network_rows:vec![],benchmark_rows:vec![],lang_en:load_language(),rx:None,update:String::new(),urx:None,url:None,update_asset:None,update_checksum:None,download_rx:None,downloading_update:false,downloaded_update:None,update_status:String::new(),update_install_dialog:false,update_rollback_dialog:false,previous_update:load_previous_update(),changes:vec![],tab:0,backup_dialog:false,backup_choice:true,rollback_note:String::from("Brak zapisanych kopii ustawień."),agreement_accepted:agreement_was_accepted(),agreement_checked:false,active_kind:None,monitor_started:false,last_monitor_refresh:std::time::Instant::now(),export_note:String::new(),gaming_dialog:false,restore_dialog:false,restore_gaming_only:false,install_dialog:false,driver_restore_dialog:false,installing:false,install_rx:None,install_status:String::new(),driver_updates_checked:false,driver_update_count:0,profile:load_profile(),catalog_search:String::new(),catalog_category:"Wszystkie".into(),maintenance_dialog:false,maintenance_status:String::new(),maintenance_preview:String::new(),power_dialog:false,power_rollback_dialog:false,power_status:String::new(),mouse_dialog:false,mouse_status:String::new(),startup_dialog:false,startup_status:String::new(),startup_entries:vec![],startup_selected:vec![],apply_selected_dialog:false,apply_selected_status:String::new(),catalog_selected:vec![],catalog_apply_dialog:false,catalog_detail:None,overlay_enabled:false,overlay_metrics:OverlayMetrics::default(),overlay_history:Vec::new(),overlay_rx:None,overlay_stop:None}}}
fn checks(k:Kind)->Vec<Check>{
let raw:Vec<(&'static str,&'static str)>=match k{
Kind::System=>vec![
("Windows: wersja i build",r#"$o=Get-CimInstance Win32_OperatingSystem; "OS: $($o.Caption), wersja $($o.Version), build $($o.BuildNumber), $($o.OSArchitecture)""#),
("Czas pracy i rozruch",r#"$o=Get-CimInstance Win32_OperatingSystem; "Start: $($o.LastBootUpTime); uptime: $((Get-Date)-$o.LastBootUpTime)""#),
("CPU i obciążenie",r#"$c=Get-CimInstance Win32_Processor|select -First 1; "CPU: $($c.Name); rdzenie: $($c.NumberOfCores); wątki: $($c.NumberOfLogicalProcessors); load: $($c.LoadPercentage)%""#),
("RAM i dostępna pamięć",r#"$o=Get-CimInstance Win32_OperatingSystem; "RAM: $([math]::Round($o.TotalVisibleMemorySize/1MB,2)) GB; wolne: $([math]::Round($o.FreePhysicalMemory/1MB,2)) GB""#),
("Wolne miejsce na dyskach",r#"Get-CimInstance Win32_LogicalDisk -Filter 'DriveType=3'|%{"$($_.DeviceID): $([math]::Round($_.FreeSpace/1GB,1)) GB wolne z $([math]::Round($_.Size/1GB,1)) GB"}"#),
("Autostart",r#"$x=Get-CimInstance Win32_StartupCommand; "Wpisy autostartu: $($x.Count)"; $x|select -First 20 Name,Location|Format-Table -AutoSize|Out-String"#),
("Plan zasilania",r#"(powercfg /getactivescheme) -join '; '"#),
("Usługi systemowe",r#"$s=Get-Service; "Wszystkie: $($s.Count); uruchomione: $(($s|? Status -eq Running).Count); zatrzymane: $(($s|? Status -eq Stopped).Count)""#),
("Defender i Windows Update",r#"$p=Get-MpComputerStatus -ErrorAction SilentlyContinue; if($p){"Defender: $($p.AntivirusEnabled); realtime: $($p.RealTimeProtectionEnabled)"}else{'Status Defendera niedostępny'}; (Get-Service wuauserv -ErrorAction SilentlyContinue).Status"#),
("Game Mode i Game DVR",r#"$a=Get-ItemProperty 'HKCU:\Software\Microsoft\GameBar' -ErrorAction SilentlyContinue; $b=Get-ItemProperty 'HKCU:\System\GameConfigStore' -ErrorAction SilentlyContinue; "AutoGameModeEnabled=$($a.AutoGameModeEnabled); AllowAutoGameMode=$($a.AllowAutoGameMode); GameDVR_Enabled=$($b.GameDVR_Enabled)""#)
],
Kind::Drivers=>vec![
("Wszystkie wykryte sterowniki PnP",r#"$d=Get-CimInstance Win32_PnPSignedDriver -ErrorAction SilentlyContinue | Sort-Object DeviceName; if($d){$d|%{$date=if($_.DriverDate){try{([Management.ManagementDateTimeConverter]::ToDateTime($_.DriverDate)).ToString('yyyy-MM-dd')}catch{'nieznana'}}else{'nieznana'}; "Urządzenie: $($_.DeviceName); producent: $($_.Manufacturer); wersja: $($_.DriverVersion); data: $date; INF: $($_.InfName); podpis: $($_.IsSigned)"}}}else{'Brak danych o sterownikach PnP'}"#),
("Akceleracja myszy",r#"$m=Get-ItemProperty 'HKCU:\Control Panel\Mouse' -ErrorAction SilentlyContinue; "MouseSpeed=$($m.MouseSpeed); MouseThreshold1=$($m.MouseThreshold1); MouseThreshold2=$($m.MouseThreshold2)""#),
("Opóźnienie menu Windows",r#"$m=Get-ItemProperty 'HKCU:\Control Panel\Desktop' -ErrorAction SilentlyContinue; "MenuShowDelay=$($m.MenuShowDelay)""#),
("Urządzenia z błędami i brakującymi sterownikami",r#"$e=Get-CimInstance Win32_PnPEntity -ErrorAction SilentlyContinue | Where-Object {$_.ConfigManagerErrorCode -ne 0}; if($e){$e|%{"Urządzenie: $($_.Name); kod problemu: $($_.ConfigManagerErrorCode); PNP: $($_.PNPDeviceID)"}}else{'Nie wykryto urządzeń zgłaszających błędy'}"#),
("Pakiety w Driver Store",r#"pnputil /enum-drivers"#)
],
Kind::DriverUpdates=>vec![
("Dostępne aktualizacje sterowników — Windows Update",r#"$session=New-Object -ComObject Microsoft.Update.Session; $searcher=$session.CreateUpdateSearcher(); $result=$searcher.Search("IsInstalled=0 and Type='Driver'"); if($result.Updates.Count -gt 0){for($i=0;$i -lt $result.Updates.Count;$i++){$u=$result.Updates.Item($i); "Sterownik: $($u.Title); UpdateID: $($u.Identity.UpdateID); rewizja: $($u.Identity.RevisionNumber); pobrano: $($u.IsDownloaded)"}}else{'Windows Update nie zgłasza dostępnych aktualizacji sterowników'}"#)
],
Kind::Gaming=>vec![("Uruchomione gry",r#"$names=@('cs2','csgo','valorant','FortniteClient-Win64-Shipping','GTA5','League of Legends','r5apex','Overwatch','RocketLeague','RobloxPlayerBeta','Minecraft.Windows','javaw'); $p=Get-Process -ErrorAction SilentlyContinue | Where-Object {$names -contains $_.ProcessName}; if($p){$p|Sort-Object ProcessName -Unique|ForEach-Object {"Gra/proces: $($_.ProcessName); PID: $($_.Id)"}}else{'Nie wykryto gry z listy rozpoznawanych procesów. Możesz nadal ręcznie włączyć profil Gaming.'}"#)],
Kind::Privacy=>vec![("Ustawienia prywatności",r#"$a=Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo' -ErrorAction SilentlyContinue; $d=Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Diagnostics\DiagTrack' -ErrorAction SilentlyContinue; "AdvertisingIdEnabled=$($a.Enabled); AllowTelemetry=$($d.AllowTelemetry)"; Get-Service DiagTrack -ErrorAction SilentlyContinue|%{"DiagTrack service: $($_.Status); start type: $($_.StartType)"}"#),("Uprawnienia aplikacji",r#"$base='HKCU:\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore'; foreach($name in 'location','microphone','webcam'){ $p=Join-Path $base $name; if(Test-Path $p){$v=Get-ItemProperty $p -ErrorAction SilentlyContinue; "$name default: $($v.Value)"}}"#)],
Kind::Apps=>vec![("Zainstalowane aplikacje",r#"$paths=@('HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*','HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*','HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*'); Get-ItemProperty $paths -ErrorAction SilentlyContinue|Where-Object DisplayName|Sort-Object DisplayName|Select-Object -First 100 DisplayName,DisplayVersion,Publisher|Format-Table -AutoSize|Out-String -Width 220"#),("Autostart użytkownika",r#"$p=@('HKCU:\Software\Microsoft\Windows\CurrentVersion\Run','HKCU:\Software\Microsoft\Windows\CurrentVersion\RunOnce'); foreach($k in $p){if(Test-Path $k){Get-ItemProperty $k|Format-List|Out-String}}"#)],
Kind::Network=>vec![("Stan kart sieciowych",r#"Get-NetAdapter -Physical -ErrorAction SilentlyContinue|Select-Object Name,Status,LinkSpeed,InterfaceDescription|Format-Table -AutoSize|Out-String"#),("Opóźnienie i utrata pakietów",r#"$g=(Get-NetRoute -DestinationPrefix '0.0.0.0/0' -ErrorAction SilentlyContinue|Sort-Object RouteMetric|Select-Object -First 1).NextHop; if($g){"Brama: $g"; Test-Connection -ComputerName $g -Count 5 -ErrorAction SilentlyContinue|Measure-Object -Property ResponseTime -Average|%{"Średni ping do routera: $([math]::Round($_.Average,1)) ms"}}else{'Brama domyślna niedostępna'}; Test-Connection -ComputerName '1.1.1.1' -Count 5 -ErrorAction SilentlyContinue|Measure-Object -Property ResponseTime -Average|%{"Średni ping do internetu: $([math]::Round($_.Average,1)) ms"}"#)],
Kind::Benchmark=>vec![("Test CPU jednowątkowy",r#"$sw=[Diagnostics.Stopwatch]::StartNew(); $x=0.0; for($i=1;$i -le 350000;$i++){$x += [math]::Sqrt($i)}; $sw.Stop(); "PowerShell CPU micro-test: $([math]::Round($sw.Elapsed.TotalMilliseconds,1)) ms; checksum=$([math]::Round($x,2)); porównuj tylko na tej samej wersji systemu i zasilania.""#)],
Kind::Monitor=>vec![
("CPU load",r#"$c=Get-CimInstance Win32_PerfFormattedData_PerfOS_Processor -Filter "Name='_Total'" -ErrorAction SilentlyContinue; if($c){"Obciążenie CPU: $([math]::Round($c.PercentProcessorTime,1))%"}else{'Brak odczytu obciążenia CPU'}"#),
("RAM",r#"$o=Get-CimInstance Win32_OperatingSystem; $total=$o.TotalVisibleMemorySize; $free=$o.FreePhysicalMemory; $used=$total-$free; "RAM użyta: $([math]::Round($used/1MB,2)) GB / $([math]::Round($total/1MB,2)) GB ($([math]::Round(100*$used/$total,1))%); wolna: $([math]::Round($free/1MB,2)) GB""#),
("Dyski",r#"Get-CimInstance Win32_LogicalDisk -Filter 'DriveType=3'|%{$used=$_.Size-$_.FreeSpace; "$($_.DeviceID): zajęte $([math]::Round($used/1GB,1)) GB / $([math]::Round($_.Size/1GB,1)) GB; wolne $([math]::Round($_.FreeSpace/1GB,1)) GB"}"#),
("GPU i sterownik",r#"Get-CimInstance Win32_VideoController|%{"$($_.Name); sterownik: $($_.DriverVersion)"}"#),
("Sieć",r#"Get-NetAdapter -Physical -ErrorAction SilentlyContinue|%{"$($_.Name): $($_.Status); $($_.LinkSpeed)"}"#)
],
Kind::Hardware=>vec![
("CPU — parametry",r#"Get-CimInstance Win32_Processor|%{"$($_.Name); cores=$($_.NumberOfCores); threads=$($_.NumberOfLogicalProcessors); maxMHz=$($_.MaxClockSpeed)"}"#),
("GPU — karty i sterowniki",r#"Get-CimInstance Win32_VideoController|%{"$($_.Name); driver=$($_.DriverVersion); VRAM raportowany=$([math]::Round($_.AdapterRAM/1GB,2)) GB"}"#),
("Płyta główna i BIOS",r#"$b=Get-CimInstance Win32_BaseBoard;$z=Get-CimInstance Win32_BIOS;"Płyta: $($b.Manufacturer) $($b.Product); BIOS: $($z.SMBIOSBIOSVersion); data: $($z.ReleaseDate)""#),
("Moduły RAM",r#"Get-CimInstance Win32_PhysicalMemory|%{"$([math]::Round($_.Capacity/1GB,2)) GB; $($_.Speed) MHz; $($_.Manufacturer); $($_.PartNumber)"}"#),
("Dyski fizyczne i stan",r#"Get-PhysicalDisk -ErrorAction SilentlyContinue|%{"$($_.FriendlyName); $($_.MediaType); health=$($_.HealthStatus); $([math]::Round($_.Size/1GB,1)) GB; $($_.BusType)"}"#),
("Karty sieciowe",r#"Get-NetAdapter -ErrorAction SilentlyContinue|%{"$($_.Name); $($_.InterfaceDescription); $($_.Status); $($_.LinkSpeed)"}"#),
("Wi-Fi — interfejs i połączenie",r#"Get-NetAdapter -Physical -ErrorAction SilentlyContinue|? Name -Match 'Wi-Fi|Wireless'|%{"$($_.Name); $($_.Status); $($_.LinkSpeed)"}; netsh wlan show interfaces"#),
("Urządzenia ze błędami sterowników",r#"$e=Get-CimInstance Win32_PnPEntity|? ConfigManagerErrorCode -ne 0;if($e){$e|select -First 25 Name,ConfigManagerErrorCode|Format-Table -AutoSize|Out-String}else{'Nie wykryto błędów urządzeń'}"#),
("Temperatury ACPI (jeśli dostępne)",r#"$t=Get-CimInstance -Namespace root/wmi -ClassName MSAcpi_ThermalZoneTemperature -ErrorAction SilentlyContinue;if($t){$t|%{"ACPI: $([math]::Round($_.CurrentTemperature/10-273.15,1)) C"}}else{'Firmware nie udostępnia temperatur przez ACPI'}"#)
]};
raw.into_iter().map(|(name,cmd)|Check{name,cmd}).collect()}
impl App{
fn begin_driver_install(&mut self){
 if self.installing{return;}let(tx,rx)=mpsc::channel();self.install_rx=Some(rx);self.installing=true;self.install_status="Przygotowywanie kopii sterowników i punktu przywracania…".into();
 thread::spawn(move||{let result=install_windows_update_drivers();let _=tx.send(result);});
}
fn begin_driver_restore(&mut self){
 if self.installing{return;}let(tx,rx)=mpsc::channel();self.install_rx=Some(rx);self.installing=true;self.install_status="Przywracanie wyeksportowanych pakietów sterowników…".into();
 thread::spawn(move||{let result=restore_driver_packages();let _=tx.send(result);});
}
fn set_overlay(&mut self,enabled:bool){if enabled==self.overlay_enabled{return;}self.overlay_enabled=enabled;if enabled{let(tx,rx)=mpsc::channel();let stop=Arc::new(AtomicBool::new(true));let worker_stop=stop.clone();thread::spawn(move||overlay_worker(tx,worker_stop));self.overlay_rx=Some(rx);self.overlay_stop=Some(stop);}else{if let Some(stop)=self.overlay_stop.take(){stop.store(false,Ordering::Relaxed);}self.overlay_rx=None;}}
fn poll_overlay(&mut self){let mut latest=None;if let Some(rx)=&self.overlay_rx{while let Ok(m)=rx.try_recv(){latest=Some(m);}}if let Some(m)=latest{self.overlay_metrics=m;self.overlay_history.push(self.overlay_metrics.clone());if self.overlay_history.len()>120{self.overlay_history.remove(0);}}if self.overlay_stop.as_ref().map(|s|!s.load(Ordering::Relaxed)).unwrap_or(false){self.overlay_enabled=false;self.overlay_stop=None;self.overlay_rx=None;}}
fn start(&mut self,k:Kind){let list=checks(k);self.export_note.clear();self.active_kind=Some(k);self.driver_updates_checked=false;self.driver_update_count=0;if matches!(k,Kind::Monitor){self.last_monitor_refresh=std::time::Instant::now();}else{self.rows.clear();}let(tx,rx)=mpsc::channel();self.rx=Some(rx);self.busy=true;self.p=0.0;self.now.clear();self.next.clear();thread::spawn(move||worker(list,tx));}
fn updates(&mut self){self.downloaded_update=None;self.update_asset=None;self.update_checksum=None;let(tx,rx)=mpsc::channel();self.urx=Some(rx);self.update_status="Sprawdzanie najnowszego wydania…".into();thread::spawn(move||{let r=(||->Result<String,String>{let x=reqwest::blocking::Client::builder().user_agent("NEXUS-OPTIMIZER").timeout(std::time::Duration::from_secs(20)).build().map_err(|e|e.to_string())?.get(RELEASES).send().map_err(|e|e.to_string())?.error_for_status().map_err(|e|e.to_string())?;let j:serde_json::Value=x.json().map_err(|e|e.to_string())?;let assets=j["assets"].as_array();let asset=assets.and_then(|a|a.iter().find(|x|x["name"].as_str()==Some("nexus-optimizer.exe"))).and_then(|x|x["browser_download_url"].as_str()).unwrap_or("");let checksum=assets.and_then(|a|a.iter().find(|x|x["name"].as_str()==Some("SHA256SUMS.txt"))).and_then(|x|x["browser_download_url"].as_str()).unwrap_or("");Ok(format!("{}|{}|{}|{}",j["tag_name"].as_str().ok_or("Brak tag_name")?,j["html_url"].as_str().unwrap_or("https://github.com/jakiszjeb/NEXUS-OPTIMIZER/releases"),asset,checksum))})();let _=tx.send(r.unwrap_or_else(|e|format!("ERROR|{e}")));});}
fn begin_update_download(&mut self,tag:String){
 if self.downloading_update{return;}self.downloaded_update=None;let (Some(asset),Some(checksum))=(self.update_asset.clone(),self.update_checksum.clone())else{return};
 let(tx,rx)=mpsc::channel();self.download_rx=Some(rx);self.downloading_update=true;self.update_status=format!("Pobieranie i weryfikacja wydania {tag}…");
 thread::spawn(move||{let result=download_verified_update(&tag,&asset,&checksum);let _=tx.send(result);});
}
fn poll(&mut self){
 let mut install_done=None;
 if let Some(rx)=&self.install_rx{if let Ok(result)=rx.try_recv(){install_done=Some(result);}}
 if let Some(result)=install_done{self.install_status=format_driver_install_result(&result);self.installing=false;self.driver_updates_checked=false;self.driver_update_count=0;self.install_rx=None;}
 let mut done=false;
 if let Some(rx)=&self.rx{
  while let Ok(e)=rx.try_recv(){
   match e{
    Event::Progress(p,a,b)=>{self.p=p;self.now=a;self.next=b;}
    Event::Done(r)=>{
     match self.active_kind{
      Some(Kind::Monitor)=>self.monitor_rows=r,
      Some(Kind::Gaming)=>self.gaming_rows=r,
      Some(Kind::Privacy)=>self.privacy_rows=r,
      Some(Kind::Apps)=>self.app_rows=r,
      Some(Kind::Network)=>self.network_rows=r,
      Some(Kind::Benchmark)=>self.benchmark_rows=r,
      Some(Kind::System)=>{self.system_rows=r.clone();self.rows=r.clone();self.changes=recommendations_from_scan(&r);self.tab=2;},
      Some(Kind::Hardware)=>{self.hardware_rows=r.clone();self.rows=r.clone();self.changes=recommendations_from_scan(&r);if self.tab!=10{self.tab=2;}},
      Some(Kind::Drivers)=>{self.driver_rows=r.clone();self.rows=r;self.changes.clear();},
      Some(Kind::DriverUpdates)=>{self.driver_update_rows=r.clone();self.rows=r.clone();self.driver_updates_checked=true;self.driver_update_count=r.iter().map(|(_,d)|d.matches("Sterownik:").count()).sum();},
      None=>{}
     }
     self.active_kind=None;self.p=1.0;self.busy=false;done=true;
    }
   }
  }
 }
 if done{self.rx=None;}
 let mut update_result=None;
 if let Some(rx)=&self.urx{if let Ok(result)=rx.try_recv(){update_result=Some(result);}}
 let mut start_download=None;
 if let Some(result)=update_result{
  let mut p=result.splitn(4,'|');
  let tag=p.next().unwrap_or("");
  let url=p.next();
  let asset=p.next().unwrap_or("");
  let checksum=p.next().unwrap_or("");
  if tag=="ERROR"{
   self.update=format!("Nie udało się sprawdzić aktualizacji: {}",url.unwrap_or("nieznany błąd"));
   self.update_status.clear();self.update_asset=None;self.update_checksum=None;self.downloaded_update=None;
  }else{
   self.url=url.filter(|u|u.starts_with("https://github.com/jakiszjeb/NEXUS-OPTIMIZER/releases")).map(str::to_string);
   if tag.trim_start_matches('v')==VERSION{
    self.update=format!("Masz najnowszą wersję: {tag}");self.update_status="Program jest aktualny.".into();self.update_asset=None;self.update_checksum=None;self.downloaded_update=None;
   }else if is_newer_version(tag,VERSION){
    self.update=format!("Dostępna wersja: {tag} (zainstalowana: v{VERSION})");
    let asset_ok=asset.starts_with("https://github.com/jakiszjeb/NEXUS-OPTIMIZER/releases/download/");
    let checksum_ok=checksum.starts_with("https://github.com/jakiszjeb/NEXUS-OPTIMIZER/releases/download/");
    if asset_ok&&checksum_ok{
     self.update_asset=Some(asset.to_string());self.update_checksum=Some(checksum.to_string());start_download=Some(tag.to_string());
    }else{
     self.update_asset=None;self.update_checksum=None;self.update_status="Wydanie istnieje, ale nie zawiera wymaganych plików EXE i SHA256SUMS.".into();
    }
   }else{
    self.update=format!("Masz wersję nowszą lub równą wydaniu GitHub ({tag}).");self.update_status="Nie znaleziono nowszej wersji.".into();
   }
  }
  self.urx=None;
 }
 if let Some(tag)=start_download{self.begin_update_download(tag);}
 let mut download_done=None;
 if let Some(rx)=&self.download_rx{if let Ok(result)=rx.try_recv(){download_done=Some(result);}}
 if let Some(result)=download_done{
  self.downloading_update=false;self.download_rx=None;
  match result{
   Ok(path)=>{self.update_status=format!("Pobrano i zweryfikowano aktualizację: {}",path.display());self.downloaded_update=Some(path);}
   Err(e)=>{self.update_status=format!("Nie udało się pobrać lub zweryfikować aktualizacji: {e}");self.downloaded_update=None;}
  }
 }
}
}
fn nvidia_smi_command()->Command{
 let mut command=if let Some(path)=std::env::var_os("ProgramFiles").map(std::path::PathBuf::from).map(|p|p.join("NVIDIA Corporation").join("NVSMI").join("nvidia-smi.exe")).filter(|p|p.is_file()){
  Command::new(path)
 }else if std::path::Path::new(r"C:\Windows\System32\nvidia-smi.exe").is_file(){
  Command::new(r"C:\Windows\System32\nvidia-smi.exe")
 }else{
  Command::new("nvidia-smi")
 };
 #[cfg(windows)]{
  use std::os::windows::process::CommandExt;
  command.creation_flags(0x08000000); // CREATE_NO_WINDOW
 }
 command
}
struct PresentCapture{child:std::process::Child,path:std::path::PathBuf,pid:u32,processed_rows:usize,samples:std::collections::VecDeque<f32>,started:std::time::Instant}
const PRESENTMON_URL:&str="https://github.com/GameTechDev/PresentMon/releases/download/v2.6.1/PresentMon-2.6.1-x64.exe";
const PRESENTMON_SHA256:&str="809c339627136cb618b1c702a330045614d90bed42a9a4c74f0d817d8142845a";
fn presentmon_executable()->Result<std::path::PathBuf,String>{
 let base=std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from).ok_or("LOCALAPPDATA is unavailable")?.join("NEXUS-Optimizer").join("tools");
 std::fs::create_dir_all(&base).map_err(|e|format!("Cannot create PresentMon folder: {e}"))?;
 let exe=base.join("PresentMon-2.6.1-x64.exe");
 if exe.is_file(){let bytes=std::fs::read(&exe).map_err(|e|e.to_string())?;let hash=format!("{:x}",sha2::Sha256::digest(&bytes));if hash==PRESENTMON_SHA256{return Ok(exe);}let _=std::fs::remove_file(&exe);}
 let client=reqwest::blocking::Client::builder().user_agent("NEXUS-OPTIMIZER").timeout(std::time::Duration::from_secs(90)).build().map_err(|e|e.to_string())?;
 let response=client.get(PRESENTMON_URL).send().map_err(|e|format!("PresentMon download failed: {e}"))?.error_for_status().map_err(|e|e.to_string())?;
 let bytes=response.bytes().map_err(|e|e.to_string())?;
 let hash=format!("{:x}",sha2::Sha256::digest(&bytes));
 if hash!=PRESENTMON_SHA256{return Err("PresentMon SHA-256 verification failed; executable was rejected.".into());}
 let temp=base.join("PresentMon-2.6.1-x64.exe.download");
 std::fs::write(&temp,&bytes).map_err(|e|e.to_string())?;
 std::fs::rename(&temp,&exe).map_err(|e|{let _=std::fs::remove_file(&temp);e.to_string()})?;
 Ok(exe)
}
#[cfg(windows)]
fn foreground_process_id()->Option<u32>{
 use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow,GetWindowThreadProcessId};
 unsafe{let hwnd=GetForegroundWindow();if hwnd.is_null(){return None;}let mut pid=0u32;GetWindowThreadProcessId(hwnd,&mut pid);if pid==0{None}else{Some(pid)}}
}
#[cfg(not(windows))]
fn foreground_process_id()->Option<u32>{None}
fn start_present_capture(pid:u32,exe:&std::path::Path)->Result<PresentCapture,String>{
 let dir=std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from).ok_or("LOCALAPPDATA is unavailable")?.join("NEXUS-Optimizer").join("telemetry");
 std::fs::create_dir_all(&dir).map_err(|e|e.to_string())?;
 let path=dir.join(format!("presentmon-{pid}.csv"));let _=std::fs::remove_file(&path);
 let mut command=Command::new(exe);command.args(["--output_file"]).arg(&path).args(["--process_id",&pid.to_string(),"--no_console_stats","--track_app_timing"]);
 #[cfg(windows)]{use std::os::windows::process::CommandExt;command.creation_flags(0x08000000);}
 let child=command.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().map_err(|e|format!("PresentMon could not start: {e}"))?;
 Ok(PresentCapture{child,path,pid,processed_rows:0,samples:std::collections::VecDeque::with_capacity(180),started:std::time::Instant::now()})
}
fn update_present_capture(capture:&mut PresentCapture,m:&mut OverlayMetrics){
 if let Ok(text)=std::fs::read_to_string(&capture.path){
  let complete=if text.ends_with('\n'){text.as_str()}else{text.rsplit_once('\n').map(|x|x.0).unwrap_or("")};
  let mut lines=complete.lines();
  if let Some(header)=lines.next(){
   let columns:Vec<String>=header.split(',').map(|v|v.trim().trim_matches('"').to_string()).collect();
   let display=columns.iter().position(|v|v=="MsBetweenDisplayChange");
   let present=columns.iter().position(|v|v=="MsBetweenPresents");
   if let Some(index)=display.or(present){
    for (row_index,line) in lines.enumerate(){
     if row_index<capture.processed_rows{continue;}
     let fields:Vec<&str>=line.split(',').collect();
     if let Some(value)=fields.get(index).and_then(|v|v.trim().trim_matches('"').parse::<f32>().ok()).filter(|v|v.is_finite()&&*v>0.1&&*v<1000.0){
      capture.samples.push_back(value);while capture.samples.len()>180{capture.samples.pop_front();}
     }
    }
    capture.processed_rows=complete.lines().count().saturating_sub(1);
   }
  }
 }
 if !capture.samples.is_empty(){
  let mut sorted:Vec<f32>=capture.samples.iter().copied().collect();sorted.sort_by(|a,b|a.total_cmp(b));
  let avg=sorted.iter().sum::<f32>()/sorted.len()as f32;
  let p99=sorted[((sorted.len()-1)*99)/100];
  m.frametime_ms=Some(avg);m.fps=Some(1000.0/avg);m.one_percent_low=Some(1000.0/p99);
 }
 m.game=system.process(sysinfo::Pid::from_u32(capture.pid)).map(|p|p.name().to_string_lossy().into_owned()).unwrap_or_else(||format!("PID {}",capture.pid));
}
fn stop_present_capture(capture:&mut Option<PresentCapture>){
 if let Some(mut c)=capture.take(){let _=c.child.kill();let _=c.child.wait();let _=std::fs::remove_file(c.path);}
}
fn overlay_worker(tx:Sender<OverlayMetrics>,stop:Arc<AtomicBool>){
 let mut system=System::new();system.refresh_cpu_all();thread::sleep(std::time::Duration::from_millis(250));
 let mut capture:Option<PresentCapture>=None;let mut presentmon:Option<std::path::PathBuf>=None;let mut init_error:Option<String>=None;let mut last_target:Option<u32>=None;
 while stop.load(Ordering::Relaxed){
  system.refresh_cpu_all();system.refresh_memory();system.refresh_processes(sysinfo::ProcessesToUpdate::All,true);
  let frequencies=system.cpus().iter().map(|c|c.frequency()).filter(|f|*f>0).collect::<Vec<_>>();
  let cpu_clock_mhz=if frequencies.is_empty(){None}else{Some(frequencies.iter().sum::<u64>()/frequencies.len()as u64)};
  let mut m=OverlayMetrics{cpu:system.global_cpu_usage(),cpu_clock_mhz,ram_used_gb:system.used_memory()as f32/1_073_741_824.0,ram_total_gb:system.total_memory()as f32/1_073_741_824.0,..Default::default()};
  let output=nvidia_smi_command().args(["--query-gpu=utilization.gpu,temperature.gpu,clocks.gr,memory.used,memory.total","--format=csv,noheader,nounits"]).output();
  if let Ok(o)=output{if o.status.success(){let line=String::from_utf8_lossy(&o.stdout).lines().next().unwrap_or("").trim().to_string();let p:Vec<&str>=line.split(',').map(str::trim).collect();if p.len()>=5{m.gpu=p[0].parse().ok();m.gpu_temp=p[1].parse().ok();m.gpu_clock=p[2].parse().ok();m.vram_used_gb=p[3].parse::<f32>().ok().map(|v|v/1024.0);m.vram_total_gb=p[4].parse::<f32>().ok().map(|v|v/1024.0);}}}
  if presentmon.is_none()&&init_error.is_none(){match presentmon_executable(){Ok(path)=>presentmon=Some(path),Err(e)=>init_error=Some(e)}}
  let foreground=foreground_process_id().filter(|pid|*pid!=std::process::id());
  if let Some(pid)=foreground{last_target=Some(pid);}
  let target=last_target.filter(|pid|system.process(sysinfo::Pid::from_u32(*pid)).is_some());
  if capture.as_ref().map(|c|Some(c.pid)!=target||c.started.elapsed()>std::time::Duration::from_secs(60)).unwrap_or(false){stop_present_capture(&mut capture);}\n  if capture.as_mut().map(|c|c.child.try_wait().ok().flatten().is_some()).unwrap_or(false){init_error=Some("PresentMon stopped unexpectedly. Restart the overlay to retry.".into());stop_present_capture(&mut capture);}
  if capture.is_none(){
   if let (Some(pid),Some(exe))=(target,presentmon.as_ref()){match start_present_capture(pid,exe){Ok(c)=>capture=Some(c),Err(e)=>init_error=Some(e)}}
  }
  if let Some(c)=capture.as_mut(){update_present_capture(c,&mut m);m.frame_status=if m.fps.is_some(){"Live frame telemetry".into()}else{"Waiting for frame samples…".into()};}
  else{m.frame_status=init_error.clone().unwrap_or_else(||if target.is_some(){"Starting PresentMon…".into()}else{"Focus a game or 3D application".into()});}
  if tx.send(m).is_err(){break;}thread::sleep(std::time::Duration::from_millis(500));
 }
 stop_present_capture(&mut capture);
}
fn hidden_command(program:impl AsRef<std::ffi::OsStr>)->Command{
 let mut command=Command::new(program);
 #[cfg(windows)]{
  use std::os::windows::process::CommandExt;
  command.creation_flags(0x08000000);
 }
 command
}
fn draw_overlay_history(ui:&mut egui::Ui,history:&[OverlayMetrics]){
 let width=ui.available_width();
 let (rect,_)=ui.allocate_exact_size(egui::vec2(width,58.0),egui::Sense::hover());
 let painter=ui.painter_at(rect);
 painter.rect_filled(rect,egui::Rounding::same(6),egui::Color32::from_rgba_unmultiplied(255,255,255,9));
 for step in 1..4{
  let y=rect.top()+rect.height()*step as f32/4.0;
  painter.line_segment([egui::pos2(rect.left()+4.0,y),egui::pos2(rect.right()-4.0,y)],egui::Stroke::new(0.6,egui::Color32::from_gray(55)));
 }
 if history.len()>1{
  let last=(history.len()-1) as f32;
  for i in 1..history.len(){
   let x0=rect.left()+4.0+(rect.width()-8.0)*(i-1) as f32/last;
   let x1=rect.left()+4.0+(rect.width()-8.0)*i as f32/last;
   let y0=rect.bottom()-4.0-(rect.height()-8.0)*history[i-1].cpu.clamp(0.0,100.0)/100.0;
   let y1=rect.bottom()-4.0-(rect.height()-8.0)*history[i].cpu.clamp(0.0,100.0)/100.0;
   painter.line_segment([egui::pos2(x0,y0),egui::pos2(x1,y1)],egui::Stroke::new(1.8,egui::Color32::from_rgb(72,211,247)));
   if let (Some(a),Some(b))=(history[i-1].gpu,history[i].gpu){
    let gy0=rect.bottom()-4.0-(rect.height()-8.0)*a.clamp(0.0,100.0)/100.0;
    let gy1=rect.bottom()-4.0-(rect.height()-8.0)*b.clamp(0.0,100.0)/100.0;
    painter.line_segment([egui::pos2(x0,gy0),egui::pos2(x1,gy1)],egui::Stroke::new(1.6,egui::Color32::from_rgb(112,220,150)));
   }
  }
 }
 ui.horizontal(|ui|{
  ui.small(egui::RichText::new("CPU").color(egui::Color32::from_rgb(72,211,247)));
  ui.small(egui::RichText::new("GPU").color(egui::Color32::from_rgb(112,220,150)));
 });
}
fn powershell_command()->Command{
 let mut command=Command::new("powershell.exe");
 #[cfg(windows)]{
  use std::os::windows::process::CommandExt;
  command.creation_flags(0x08000000); // CREATE_NO_WINDOW
 }
 command
}
fn worker(list:Vec<Check>,tx:Sender<Event>){let n=list.len();let mut out=vec![];for(i,c)in list.iter().enumerate(){let next=list.get(i+1).map(|x|x.name).unwrap_or("Zakończenie");let _=tx.send(Event::Progress(i as f32/n as f32,c.name.into(),next.into()));let ps_command=format!("[Console]::OutputEncoding=[System.Text.Encoding]::UTF8; $OutputEncoding=[System.Text.Encoding]::UTF8; {}",c.cmd);let r=powershell_command().args(["-NoProfile","-NonInteractive","-ExecutionPolicy","Bypass","-Command",&ps_command]).output();let detail=match r{Ok(o)if o.status.success()=>{let s=String::from_utf8_lossy(&o.stdout).trim().to_string();if s.is_empty(){"Brak danych".into()}else{s}},Ok(o)=>format!("Błąd odczytu: {}",String::from_utf8_lossy(&o.stderr).trim()),Err(e)=>format!("Nie można uruchomić PowerShell: {e}")};out.push((c.name.into(),detail));let _=tx.send(Event::Progress((i+1)as f32/n as f32,c.name.into(),next.into()));}let _=tx.send(Event::Done(out));}
impl eframe::App for App{fn update(&mut self,ctx:&egui::Context,_:&mut eframe::Frame){
ctx.set_visuals(egui::Visuals::dark());
let mut style=(*ctx.style()).clone();
style.spacing.item_spacing=egui::vec2(14.0,12.0);
style.spacing.button_padding=egui::vec2(18.0,13.0);
style.spacing.interact_size=egui::vec2(46.0,42.0);
style.spacing.window_margin=egui::Margin::same(18);
style.visuals.window_fill=egui::Color32::from_rgb(13,19,32);
style.visuals.panel_fill=egui::Color32::from_rgb(9,15,27);
style.visuals.extreme_bg_color=egui::Color32::from_rgb(6,10,19);
style.visuals.faint_bg_color=egui::Color32::from_rgb(22,33,51);
style.visuals.widgets.inactive.bg_fill=egui::Color32::from_rgb(25,39,59);
style.visuals.widgets.inactive.fg_stroke.color=egui::Color32::from_rgb(215,228,244);
style.visuals.widgets.hovered.bg_fill=egui::Color32::from_rgb(22,103,139);
style.visuals.widgets.hovered.fg_stroke.color=egui::Color32::WHITE;
style.visuals.widgets.active.bg_fill=egui::Color32::from_rgb(0,153,198);
style.visuals.selection.bg_fill=egui::Color32::from_rgb(0,135,180);
style.visuals.hyperlink_color=egui::Color32::from_rgb(72,211,247);
style.visuals.window_shadow=egui::epaint::Shadow::NONE;
style.text_styles.insert(egui::TextStyle::Heading,egui::FontId::proportional(34.0));
style.text_styles.insert(egui::TextStyle::Body,egui::FontId::proportional(17.0));
style.text_styles.insert(egui::TextStyle::Button,egui::FontId::proportional(16.0));
style.text_styles.insert(egui::TextStyle::Small,egui::FontId::proportional(13.0));
ctx.set_style(style);
self.poll();self.poll_overlay();if self.tab==5&&!self.busy&&(!self.monitor_started||self.last_monitor_refresh.elapsed()>=std::time::Duration::from_secs(5)){self.monitor_started=true;self.start(Kind::Monitor);}ctx.request_repaint_after(std::time::Duration::from_millis(150));if self.overlay_enabled{let m=self.overlay_metrics.clone();let history=self.overlay_history.clone();let stop=self.overlay_stop.as_ref().cloned().unwrap_or_else(||Arc::new(AtomicBool::new(false)));ctx.show_viewport_deferred(egui::ViewportId::from_hash_of("nexus_performance_overlay"),egui::ViewportBuilder::default().with_title("NEXUS Performance Overlay").with_inner_size([350.0,320.0]).with_position([24.0,24.0]).with_decorations(false).with_transparent(true).with_always_on_top(),move|ctx,_class|{egui::CentralPanel::default().frame(egui::Frame::group(&egui::Style::default()).fill(egui::Color32::from_rgba_unmultiplied(8,15,28,225)).rounding(egui::Rounding::same(14)).inner_margin(egui::Margin::same(12))).show(ctx,|ui|{ui.horizontal(|ui|{ui.label(egui::RichText::new("NEXUS  /  LIVE PERFORMANCE").strong().color(egui::Color32::from_rgb(72,211,247)));if ui.small_button("×").clicked(){stop.store(false,Ordering::Relaxed);}});ui.separator();ui.horizontal(|ui|{ui.label(egui::RichText::new(format!("FPS  {}",m.fps.map(|v|format!("{v:.0}")).unwrap_or_else(||"—".into()))).size(23.0).strong());ui.label(egui::RichText::new(format!("Frametime  {}",m.frametime_ms.map(|v|format!("{v:.2} ms")).unwrap_or_else(||"—".into()))).size(14.0));});ui.horizontal(|ui|{ui.small(format!("1% low  {}",m.one_percent_low.map(|v|format!("{v:.0} FPS")).unwrap_or_else(||"—".into())));ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{ui.small(&m.game);});});ui.small(&m.frame_status);ui.add_space(4.0);ui.label(format!("CPU   {:>5.1}%  •  {} MHz",m.cpu,m.cpu_clock_mhz.map(|v|v.to_string()).unwrap_or_else(||"—".into())));ui.add(egui::ProgressBar::new((m.cpu/100.0).clamp(0.0,1.0)).show_percentage());ui.label(format!("RAM   {:.1} / {:.1} GB",m.ram_used_gb,m.ram_total_gb));ui.add(egui::ProgressBar::new(if m.ram_total_gb>0.0{(m.ram_used_gb/m.ram_total_gb).clamp(0.0,1.0)}else{0.0}).show_percentage());if let Some(g)=m.gpu{ui.label(format!("GPU   {g:.0}%  •  {}°C  •  {} MHz",m.gpu_temp.map(|v|v.to_string()).unwrap_or_else(||"—".into()),m.gpu_clock.map(|v|v.to_string()).unwrap_or_else(||"—".into())));ui.add(egui::ProgressBar::new((g/100.0).clamp(0.0,1.0)).show_percentage());}else{ui.label("GPU   NVIDIA telemetry unavailable (nvidia-smi)");}if let(Some(u),Some(t))=(m.vram_used_gb,m.vram_total_gb){ui.label(format!("VRAM  {u:.1} / {t:.1} GB"));ui.add(egui::ProgressBar::new(if t>0.0{(u/t).clamp(0.0,1.0)}else{0.0}).show_percentage());}ui.add_space(6.0);ui.label(egui::RichText::new("HISTORY  /  LAST 60 SECONDS").small().strong());draw_overlay_history(ui,&history);});ctx.request_repaint_after(std::time::Duration::from_millis(250));});}
if self.agreement_accepted{
 egui::SidePanel::right("nexus_navigation").resizable(false).default_width(294.0).show(ctx,|ui|{
  ui.add_space(10.0);
  egui::Frame::group(ui.style()).fill(egui::Color32::from_rgb(15,29,47)).rounding(egui::Rounding::same(16)).inner_margin(egui::Margin::same(16)).show(ui,|ui|{
   ui.label(egui::RichText::new("NEXUS").size(38.0).strong().color(egui::Color32::from_rgb(72,211,247)));
   ui.label(egui::RichText::new("OPTIMIZER  /  CONTROL CENTER").size(10.0).strong().color(egui::Color32::from_rgb(145,183,211)));
   ui.add_space(4.0);
   ui.label(egui::RichText::new(format!("GAMING EDITION  •  v{VERSION}")).small().color(egui::Color32::from_rgb(105,220,190)));
  });
  ui.add_space(14.0);ui.separator();
  let items=if self.lang_en{[(0,"▣  System Scan"),(1,"▦  Hardware Scan"),(2,"✦  Recommendations"),(3,"↶  Recovery"),(4,"⚙  Driver Center"),(5,"◉  Live Monitor"),(6,"♜  Gaming Mode"),(7,"▤  Profiles"),(8,"↻  Updates"),(9,"▦  Library"),(10,"◈  Hardware Intelligence"),(11,"🎮  Smart Gaming"),(12,"◉  Privacy Center"),(13,"▣  App Manager"),(14,"⌁  Network Optimizer"),(15,"▤  Storage Cleaner"),(16,"◴  Benchmark"),(17,"↶  Recovery Center"),(18,"▣  Performance Overlay")]}else{[(0,"▣  Skan systemu"),(1,"▦  Skan sprzętu"),(2,"✦  Zalecenia"),(3,"↶  Rollback"),(4,"⚙  Sterowniki"),(5,"◉  Live Monitor"),(6,"♜  Gaming Mode"),(7,"▤  Profile"),(8,"↻  Aktualizacje"),(9,"▦  Biblioteka"),(10,"◈  Hardware Intelligence"),(11,"🎮  Smart Gaming"),(12,"◉  Centrum prywatności"),(13,"▣  Menedżer aplikacji"),(14,"⌁  Optymalizacja sieci"),(15,"▤  Czyszczenie dysku"),(16,"◴  Benchmark"),(17,"↶  Centrum odzyskiwania"),(18,"▣  Performance Overlay")]};
  egui::ScrollArea::vertical().max_height((ui.available_height()-95.0).max(160.0)).show(ui,|ui|{for (tab,label) in items{
   let selected=self.tab==tab;
   let fill=if selected{egui::Color32::from_rgb(0,105,145)}else{egui::Color32::from_rgb(21,30,46)};
   let text=egui::RichText::new(label).size(16.0).strong().color(if selected{egui::Color32::WHITE}else{egui::Color32::from_rgb(185,202,222)});
   if ui.add_sized([ui.available_width(),48.0],egui::Button::new(text).fill(fill).rounding(egui::Rounding::same(13))).clicked(){self.tab=tab;}
   ui.add_space(4.0);
  }});
  ui.horizontal(|ui|{ui.label("Language / Język");if ui.button(if self.lang_en{"English ✓"}else{"Polski ✓"}).clicked(){self.lang_en=!self.lang_en;let _=save_language(self.lang_en);}});
  ui.with_layout(egui::Layout::bottom_up(egui::Align::Min),|ui|{
   ui.separator();ui.label(egui::RichText::new("NEXUS OPTIMIZER").strong().color(egui::Color32::from_rgb(65,205,245)));
   ui.small(format!("GAMING EDITION  •  v{VERSION}"));
  });
 });
 egui::TopBottomPanel::bottom("nexus_scan_progress").resizable(false).show(ctx,|ui|{
  ui.add_space(7.0);
  ui.horizontal(|ui|{
   ui.label(if self.busy{"Postęp skanowania"}else if self.p>=1.0{"Ostatni skan ukończony"}else{"Gotowy do skanowania"});
   ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{ui.label(format!("{:.0}%",self.p*100.0));});
  });
  ui.add(egui::ProgressBar::new(self.p).show_percentage());
  if self.busy{
   ui.horizontal(|ui|{
    ui.small(format!("Teraz: {}",if self.now.is_empty(){"Przygotowanie"}else{&self.now}));
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{ui.small(format!("Następne: {}",if self.next.is_empty(){"—"}else{&self.next}));});
   });
  }
  ui.add_space(3.0);
 });
}
egui::CentralPanel::default().show(ctx,|ui|{
if !self.agreement_accepted {
 ui.heading("NEXUS OPTIMIZER — User Agreement");
 ui.label("Przeczytaj warunki przed pierwszym użyciem aplikacji.");
 egui::ScrollArea::vertical().max_height(430.0).show(ui,|ui|{
  ui.heading("1. Charakter aplikacji");
  ui.label("NEXUS OPTIMIZER jest narzędziem diagnostycznym i pomocniczym. Wyniki oraz rekomendacje mogą być niepełne lub niedokładne. Aplikacja nie gwarantuje wzrostu wydajności ani stabilności.");
  ui.heading("2. Zgoda na zmiany");
  ui.label("Samo skanowanie jest odczytowe. Żadna optymalizacja nie powinna być wykonywana bez osobnego, świadomego zatwierdzenia. Zmiany rejestru i Wi-Fi wymagają dodatkowego potwierdzenia i kopii zapasowej.");
  ui.heading("3. Sterowniki i aktualizacje");
  ui.label("Driver Center skanuje sterowniki i sprawdza aktualizacje przez Windows Update. Instalacja wszystkich dostępnych aktualizacji wymaga osobnego, wyraźnego potwierdzenia użytkownika. Przed instalacją aplikacja wymaga utworzenia punktu przywracania Windows oraz eksportu obecnych pakietów sterowników; jeśli kopie nie powstaną, instalacja zostaje przerwana. Aktualizacje z niezaakceptowaną licencją są pomijane. Pobieranie i instalacja odbywa się przez usługę Windows Update. Proces może wymagać uprawnień administratora i restartu. Eksport pakietów nie jest pełnym obrazem systemu i nie gwarantuje cofnięcia każdej aktualizacji.");
  ui.heading("4. Kopie zapasowe i odpowiedzialność");
  ui.label("Użytkownik powinien mieć aktualną kopię ważnych danych. Rollback obejmuje obecnie wyłącznie kopię kluczy rejestru Gaming Mode. Eksport sterowników może zostać ponownie dodany przez pnputil z poziomu Rollback, ale nie jest pełnym obrazem systemu i nie gwarantuje cofnięcia każdej aktualizacji. Rollback może nie obejmować wszystkich ustawień, sterowników, aplikacji ani zmian zewnętrznych. Nie zastępuje pełnej kopii systemu.");
  ui.heading("5. Ryzyko");
  ui.label("Zmiana ustawień systemu, sieci, usług, rejestru lub planu zasilania może powodować utratę funkcji, problemy z łącznością albo niestabilność. Nie zatwierdzaj zmian, których skutków nie rozumiesz.");
  ui.heading("6. Uprawnienia i kompatybilność");
  ui.label("Użytkownik odpowiada za legalne korzystanie z aplikacji i posiadanie uprawnień do zarządzania komputerem. Obsługa zależy od wersji Windows, sterowników i sprzętu. Nie wymagaj uprawnień administratora, jeśli funkcja ich nie potrzebuje.");
  ui.heading("7. Prywatność");
  ui.label("Diagnostyka jest wykonywana lokalnie. Moduł aktualizacji łączy się z GitHub, aby sprawdzić wydanie. Jeśli jest nowsza wersja, program automatycznie pobiera EXE i sumę SHA-256 do lokalnego katalogu oraz weryfikuje plik; instalacja wymaga osobnego potwierdzenia. Kopia poprzedniego EXE jest zachowywana do rollbacku. Wyniki skanowania nie są wysyłane do twórcy. Każda przyszła telemetria wymaga osobnej, dobrowolnej zgody.");
  ui.heading("8. Brak gwarancji");
  ui.label("Oprogramowanie jest udostępniane w stanie takim, w jakim jest, bez gwarancji nieprzerwanego działania, przydatności do określonego celu ani bezbłędności. Ograniczenia odpowiedzialności obowiązują wyłącznie w zakresie dozwolonym przez prawo.");
  ui.heading("9. Aktualizacje warunków");
  ui.label("Istotne zmiany warunków powinny być przedstawione użytkownikowi przed dalszym korzystaniem z odpowiedniej wersji aplikacji.");
 });
 ui.checkbox(&mut self.agreement_checked,"Przeczytałem(-am) i akceptuję User Agreement.");
 if ui.add_enabled(self.agreement_checked,egui::Button::new("Akceptuję i przechodzę dalej")).clicked(){
  match save_agreement_acceptance(){Ok(())=>{self.agreement_accepted=true;self.updates();},Err(e)=>self.rollback_note=format!("Nie udało się zapisać akceptacji: {e}")};
 }
 ui.label("Jeśli nie akceptujesz warunków, zamknij aplikację.");
 return;
}
if self.tab!=9 {
egui::Frame::group(ui.style()).fill(egui::Color32::from_rgb(13,25,42)).stroke(egui::Stroke::new(1.2,egui::Color32::from_rgb(0,145,190))).rounding(egui::Rounding::same(18)).inner_margin(egui::Margin::symmetric(24,20)).show(ui,|ui|{
 ui.horizontal(|ui|{
  ui.vertical(|ui|{
   ui.label(egui::RichText::new("NEXUS").size(42.0).strong().color(egui::Color32::from_rgb(75,220,255)));
   ui.label(egui::RichText::new("PERFORMANCE  •  SYSTEM CONTROL").size(12.0).strong().color(egui::Color32::from_rgb(145,190,220)));
   ui.add_space(8.0);
   ui.label(egui::RichText::new("Twój komputer. Twoje ustawienia. Pełna kontrola.").size(16.0).color(egui::Color32::from_rgb(205,220,238)));
  });
  ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
   egui::Frame::group(ui.style()).fill(egui::Color32::from_rgb(20,43,61)).rounding(egui::Rounding::same(12)).inner_margin(egui::Margin::symmetric(14,10)).show(ui,|ui|{
    ui.vertical_centered(|ui|{
     ui.label(egui::RichText::new("WINDOWS x64").size(11.0).strong().color(egui::Color32::from_rgb(100,205,235)));
     ui.label(egui::RichText::new(format!("v{VERSION}")).size(20.0).strong().color(egui::Color32::WHITE));
     ui.label(egui::RichText::new(if self.busy{"SCANNING"}else{"READY"}).size(11.0).strong().color(if self.busy{egui::Color32::from_rgb(245,190,90)}else{egui::Color32::from_rgb(100,220,165)}));
    });
   });
  });
 });
});
ui.add_space(14.0);
ui.horizontal(|ui|{
 let cards=[("SYSTEM",if self.system_rows.is_empty(){"Not scanned".to_string()}else{format!("{} checks",self.system_rows.len())},egui::Color32::from_rgb(65,195,235)),("HARDWARE",if self.hardware_rows.is_empty(){"Not scanned".to_string()}else{format!("{} components",self.hardware_rows.len())},egui::Color32::from_rgb(125,170,245)),("DRIVERS",if self.driver_rows.is_empty(){"Not scanned".to_string()}else{format!("{} entries",self.driver_rows.len())},egui::Color32::from_rgb(100,210,175)),("PROFILE",self.profile.clone(),egui::Color32::from_rgb(210,165,245))];
 for (name,value,color) in cards{
  egui::Frame::group(ui.style()).fill(egui::Color32::from_rgb(18,29,45)).stroke(egui::Stroke::new(1.0,egui::Color32::from_rgb(38,57,79))).rounding(egui::Rounding::same(13)).inner_margin(egui::Margin::symmetric(12,11)).show(ui,|ui|{
   ui.set_min_width((ui.available_width()/4.0).max(105.0));
   ui.label(egui::RichText::new(name).size(10.0).strong().color(color));
   ui.label(egui::RichText::new(value).size(16.0).strong().color(egui::Color32::WHITE));
  });
 }
});
}
ui.add_space(12.0);
if self.tab==0 {
 ui.heading(if self.lang_en{"System Scan"}else{"Skan systemu"});
 ui.label(if self.lang_en{"Checks Windows, memory, startup, services and security status. This scan is read-only."}else{"Sprawdza podstawowe informacje o Windows, pamięci, autostarcie, usługach i zabezpieczeniach. Skan jest tylko do odczytu."});
 if ui.add_enabled(!self.busy,egui::Button::new(if self.lang_en{"Start system scan"}else{"Rozpocznij skan systemu"})).clicked(){self.start(Kind::System);}
 if matches!(self.active_kind,Some(Kind::System)){ui.label(if self.lang_en{"System scan running — progress details are shown at the bottom."}else{"Trwa skan systemu — szczegóły postępu znajdziesz na dole okna."});}
 if !self.system_rows.is_empty(){ui.heading(if self.lang_en{"Latest scan results"}else{"Wyniki ostatniego skanu"});egui::ScrollArea::vertical().max_height(510.0).show(ui,|ui|{for(n,d)in &self.system_rows{egui::CollapsingHeader::new(n).show(ui,|ui|{ui.label(egui::RichText::new(d).monospace());});}});if !self.busy{ui.small(if self.lang_en{"This scan does not change system settings."}else{"Skan nie zmienia ustawień komputera."});if ui.button(if self.lang_en{"Export system report (.txt)"}else{"Eksportuj raport systemu (.txt)"}).clicked(){self.export_note=match export_report(&self.system_rows){Ok(p)=>format!("Raport zapisany: {}",p.display()),Err(e)=>format!("Nie udało się zapisać raportu: {e}")};}if !self.export_note.is_empty(){ui.small(&self.export_note);}}}
}else if self.tab==1 {
 ui.heading(if self.lang_en{"Hardware Scan"}else{"Skan sprzętu"});
 ui.label(if self.lang_en{"Detects the CPU, graphics cards, motherboard, RAM modules, drives, network and devices reporting errors."}else{"Wykrywa procesor, karty graficzne, płytę główną, moduły RAM, dyski, sieć i urządzenia z błędami."});
 if ui.add_enabled(!self.busy,egui::Button::new(if self.lang_en{"Start hardware scan"}else{"Rozpocznij skan sprzętu"})).clicked(){self.start(Kind::Hardware);}
 if matches!(self.active_kind,Some(Kind::Hardware)){ui.label(if self.lang_en{"Hardware scan running — progress details are shown at the bottom."}else{"Trwa skan sprzętu — szczegóły postępu znajdziesz na dole okna."});}
 if !self.hardware_rows.is_empty(){ui.heading("Wyniki ostatniego skanu");egui::ScrollArea::vertical().max_height(510.0).show(ui,|ui|{for(n,d)in &self.hardware_rows{egui::CollapsingHeader::new(n).show(ui,|ui|{ui.label(egui::RichText::new(d).monospace());});}});if !self.busy{ui.small(if self.lang_en{"This scan is read-only."}else{"Skan jest tylko do odczytu."});if ui.button(if self.lang_en{"Export hardware report (.txt)"}else{"Eksportuj raport sprzętu (.txt)"}).clicked(){self.export_note=match export_report(&self.hardware_rows){Ok(p)=>format!("Raport zapisany: {}",p.display()),Err(e)=>format!("Nie udało się zapisać raportu: {e}")};}if !self.export_note.is_empty(){ui.small(&self.export_note);}}}
}else if self.tab==2 {
 if !self.changes.is_empty(){
  ui.heading(if self.lang_en{"Scan findings and recommendations"}else{"Wnioski i zalecenia ze skanu"});
  ui.label(if self.lang_en{"Select recommendations. NEXUS only applies supported, reversible changes after separate confirmation. Other entries are diagnostic guidance."}else{"Wybierz zalecenia. NEXUS stosuje wyłącznie obsługiwane, odwracalne zmiany po osobnym potwierdzeniu. Pozostałe pozycje są instrukcjami diagnostycznymi."});
  ui.horizontal(|ui|{
   if ui.button(if self.lang_en{"Select all"}else{"Zaznacz wszystko"}).clicked(){for c in &mut self.changes{c.selected=true}}
   if ui.button(if self.lang_en{"Unselect all"}else{"Odznacz wszystko"}).clicked(){for c in &mut self.changes{c.selected=false}}
  });
  egui::ScrollArea::vertical().max_height(240.0).show(ui,|ui|{
   for c in &mut self.changes{
    ui.horizontal(|ui|{
     ui.checkbox(&mut c.selected,"");
     ui.vertical(|ui|{
      ui.label(egui::RichText::new(&c.name).strong());
      ui.label(&c.description);
      let label=match c.kind{ChangeKind::Standard=>"STANDARD",ChangeKind::Registry=>"REJESTR",ChangeKind::Wifi=>"WI-FI"};
      ui.small(label);
     });
    });
    ui.separator();
   }
  });
  let selected=self.changes.iter().filter(|c|c.selected).count();
  ui.label(format!("Zaznaczone: {selected}/{}",self.changes.len()));
  if !self.power_status.is_empty(){ui.label(egui::RichText::new(&self.power_status).color(egui::Color32::from_rgb(100,210,160)));}
 if !self.startup_status.is_empty(){ui.label(egui::RichText::new(&self.startup_status).color(egui::Color32::from_rgb(100,210,160)));}
  if !self.mouse_status.is_empty(){ui.label(egui::RichText::new(&self.mouse_status).color(egui::Color32::from_rgb(100,210,160)));}
  let supported=self.changes.iter().filter(|c|c.selected&&matches!(c.name.as_str(),"Włącz Gaming Mode"|"Włącz plan wysokiej wydajności"|"Wyłącz akcelerację myszy"|"Skróć opóźnienie menu Windows"|"Zwolnij miejsce na dysku")).count();
  if ui.add_enabled(supported>0&&!self.busy&&!self.installing,egui::Button::new(format!("Zastosuj wybrane tweaki ({supported})"))).clicked(){self.apply_selected_dialog=true;}
  if selected>supported{ui.colored_label(egui::Color32::from_rgb(235,185,90),format!("{} zaznaczonych pozycji jest diagnostycznych lub wymaga ręcznego działania — zostaną pominięte.",selected-supported));}
  if !self.apply_selected_status.is_empty(){ui.label(egui::RichText::new(&self.apply_selected_status).color(egui::Color32::from_rgb(100,210,160)));}
 }
}else if self.tab==3 {
 ui.heading(if self.lang_en{"Recovery / Rollback"}else{"Rollback"});
 ui.label("NEXUS przechowuje kopie ustawień Gaming Mode oraz planu zasilania. Każdy rollback dotyczy wyłącznie wskazanego typu ustawienia.");
 ui.label(&self.rollback_note);
 if latest_backup().is_some(){if ui.button("Przywróć ostatnią kopię rejestru").clicked(){self.restore_gaming_only=false;self.restore_dialog=true;}}
 if let Some(path)=latest_driver_backup(){ui.label(format!("Ostatni eksport sterowników: {}",path.display()));if ui.button("Przywróć pakiety z ostatniego eksportu…").clicked(){self.driver_restore_dialog=true;}}
 ui.label("Przywracanie pakietów może wymagać UAC i restartu. Nie zastępuje punktu przywracania Windows.");
 if latest_power_backup().is_some(){if ui.button("Przywróć poprzedni plan zasilania").clicked(){self.power_rollback_dialog=true;}}
 if ui.button("Przywróć ostatnią kopię autostartu").clicked(){self.startup_status=match restore_latest_startup(){Ok(p)=>format!("Przywrócono wpisy autostartu z kopii: {}",p.display()),Err(e)=>format!("Rollback autostartu nie powiódł się: {e}")};}
 ui.label("Ustawienia Wi-Fi nie są modyfikowane przez aplikację.");
}else if self.tab==4 {
 ui.heading("Driver Center");
 if let Some((_,detail))=self.driver_rows.iter().find(|(n,_)|n=="Wszystkie wykryte sterowniki PnP"){ui.label(format!("Wpisy sterowników PnP w raporcie: {}",detail.matches("Urządzenie:").count()));}
 ui.label("Skan obejmuje sterowniki PnP widoczne dla Windows, urządzenia z kodami błędów oraz pakiety Driver Store.");
 ui.label("Moduł skanuje wszystkie urządzenia PnP i pakiety Driver Store. Dostępne aktualizacje są wyszukiwane przez Windows Update.");
 ui.label("Instalacja wszystkich znalezionych aktualizacji wymaga osobnego potwierdzenia, punktu przywracania Windows, eksportu pakietów i zgody UAC.");
 ui.horizontal(|ui|{if ui.add_enabled(!self.busy,egui::Button::new("Skanuj wszystkie sterowniki")).clicked(){self.start(Kind::Drivers)}if ui.add_enabled(!self.busy,egui::Button::new("Sprawdź aktualizacje sterowników")).clicked(){self.start(Kind::DriverUpdates)}});
 if self.driver_updates_checked{ui.label(format!("Znalezione aktualizacje sterowników: {}",self.driver_update_count));if self.driver_update_count>0&&ui.add_enabled(!self.busy&&!self.installing,egui::Button::new("Zainstaluj aktualizacje sterowników…")).clicked(){self.install_dialog=true;}}
 if self.installing{ui.label("Trwa przygotowanie i instalacja sterowników…");}
 if !self.install_status.is_empty(){ui.label(&self.install_status);}
}else if self.tab==5 {
 ui.heading("Live Monitor");
 ui.label("Podgląd odświeża się automatycznie co 5 sekund. Odczyty zależą od danych udostępnianych przez Windows; temperatury i użycie GPU nie są raportowane, jeśli sterownik nie udostępnia wiarygodnego źródła.");
 ui.label(if self.busy&&matches!(self.active_kind,Some(Kind::Monitor)){"Aktualizuję pomiary…"}else{"Monitor gotowy"});
 if ui.button("Odśwież teraz").clicked()&&!self.busy{self.start(Kind::Monitor)}
 egui::ScrollArea::vertical().max_height(380.0).show(ui,|ui|{for(name,value)in &self.monitor_rows{ui.group(|ui|{ui.label(egui::RichText::new(name).strong());ui.label(egui::RichText::new(value).monospace());});}});
}else if self.tab==6 {
 ui.heading("Gaming Mode");
 ui.label("Włącza ustawienia Game Mode bieżącego konta Windows i wyłącza Game DVR. Przed zmianą tworzona jest kopia dwóch kluczy rejestru HKCU. Nie zmienia BIOS-u, sterowników, usług ani ustawień Wi-Fi.");
 if ui.add_enabled(self.profile!="Gaming",egui::Button::new("Włącz Gaming Mode")).clicked(){self.gaming_dialog=true;}else if self.profile=="Gaming"{ui.label("Gaming Mode jest już aktywny według profilu NEXUS.");}
 if latest_gaming_backup().is_some()&&ui.button("Przywróć poprzednie ustawienia").clicked(){self.restore_gaming_only=true;self.restore_dialog=true;}
 ui.small("Zmiana dotyczy wyłącznie bieżącego użytkownika Windows. Może wymagać ponownego uruchomienia gry lub komputera.");
}else if self.tab==7 {
 ui.heading(if self.lang_en{"User Profiles"}else{"Profile użytkownika"});
 ui.label(format!("Aktywny profil: {}",self.profile));
 ui.label("Balanced przywraca ostatnią kopię ustawień Gaming Mode. Gaming używa tych samych ustawień co zakładka Gaming Mode. Oba działania wymagają osobnego potwierdzenia.");
 ui.horizontal(|ui|{if ui.add_enabled(!self.installing&&!self.busy,egui::Button::new("Balanced — przywróć")).clicked(){if latest_gaming_backup().is_some(){self.restore_gaming_only=true;self.restore_dialog=true;}else{self.profile="Balanced".into();let _=save_profile(&self.profile);self.rollback_note="Brak kopii Gaming Mode — nie było zmian do cofnięcia.".into();}}if ui.add_enabled(!self.installing&&!self.busy&&self.profile!="Gaming",egui::Button::new("Gaming — włącz")).clicked(){self.gaming_dialog=true;}});
 ui.small("Performance i Custom zostają wyłączone, dopóki nie będą miały osobnych, przetestowanych i odwracalnych ustawień.");
}else if self.tab==9 {
 let items=optimization_catalog::catalog();
 let actionable=items.iter().filter(|item|catalog_action(item.title).is_some()).count();
 let diagnostic=items.iter().filter(|item|catalog_action(item.title).map(|a|a.starts_with("DIAG: ")).unwrap_or(false)).count();
 egui::Frame::group(ui.style()).fill(egui::Color32::from_rgb(14,27,44)).rounding(egui::Rounding::same(18)).inner_margin(egui::Margin::same(18)).show(ui,|ui|{
  ui.horizontal(|ui|{
   ui.vertical(|ui|{
    ui.label(egui::RichText::new("NEXUS  /  OPTIMIZATION LIBRARY").size(12.0).strong().color(egui::Color32::from_rgb(72,211,247)));
    ui.heading(egui::RichText::new("Centrum narzędzi").size(30.0).strong());
    ui.label(egui::RichText::new("Diagnostyka, kontrolowane zmiany i pełna przejrzystość działań.").color(egui::Color32::from_rgb(155,179,204)));
   });
   ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
    ui.label(egui::RichText::new(format!("v{VERSION}")).strong().color(egui::Color32::from_rgb(100,220,190)));
   });
  });
 });
 ui.add_space(10.0);
 ui.horizontal(|ui|{
  for (label,value,color) in [("POZYCJE",items.len().to_string(),egui::Color32::from_rgb(76,207,244)),("ZMIANY AUTO",actionable.saturating_sub(diagnostic).to_string(),egui::Color32::from_rgb(100,220,170)),("DIAGNOSTYKA",diagnostic.to_string(),egui::Color32::from_rgb(230,190,100))] {
   egui::Frame::group(ui.style()).fill(egui::Color32::from_rgb(17,29,46)).rounding(egui::Rounding::same(13)).inner_margin(egui::Margin::symmetric(14,10)).show(ui,|ui|{
    ui.label(egui::RichText::new(value).size(23.0).strong().color(color));
    ui.label(egui::RichText::new(label).size(10.0).strong().color(egui::Color32::from_rgb(145,169,194)));
   });
  }
 });
 ui.add_space(8.0);
 ui.label("Wybierz pozycje i uruchom je po potwierdzeniu. Diagnostyka niczego nie zmienia; akcje systemowe mają osobne zabezpieczenia.");
 ui.horizontal(|ui|{if ui.add_enabled(!self.busy&&!self.installing,egui::Button::new("⚡ Bezpieczna konserwacja")).clicked(){self.maintenance_preview=preview_safe_maintenance(self.lang_en);self.maintenance_dialog=true;}if ui.add_enabled(!self.busy&&!self.installing,egui::Button::new("🎮 Włącz Gaming Mode")).clicked(){self.gaming_dialog=true;}if ui.add_enabled(!self.busy&&!self.installing,egui::Button::new("🚀 Autostart")).clicked(){match list_user_startup(){Ok(e)=>{self.startup_selected=vec![false;e.len()];self.startup_entries=e;self.startup_dialog=true;self.startup_status.clear();},Err(e)=>self.startup_status=format!("Błąd odczytu autostartu: {e}")}}});
 if !self.maintenance_status.is_empty(){ui.label(egui::RichText::new(&self.maintenance_status).color(egui::Color32::from_rgb(100,210,160)));}
 if !self.power_status.is_empty(){ui.label(egui::RichText::new(&self.power_status).color(egui::Color32::from_rgb(100,210,160)));}
 if !self.startup_status.is_empty(){ui.label(egui::RichText::new(&self.startup_status).color(egui::Color32::from_rgb(100,210,160)));}
 ui.separator();
egui::ScrollArea::vertical().id_salt("nexus_library_full_content").max_height(ui.available_height()).auto_shrink([false,false]).show(ui,|ui|{
 ui.set_width(ui.available_width());
 ui.horizontal(|ui|{ui.label("Szukaj");ui.add_sized([ui.available_width()*0.86,38.0],egui::TextEdit::singleline(&mut self.catalog_search).hint_text("np. RAM, ping, GPU, autostart"));});
egui::ComboBox::from_label("Kategoria").selected_text(&self.catalog_category).show_ui(ui,|ui|{ui.selectable_value(&mut self.catalog_category,"Wszystkie".into(),"Wszystkie");for category in ["Windows i system","Gaming i opóźnienia","Grafika i GPU","CPU i procesor","RAM i pamięć","Dyski i pliki","Sieć i ping","Sterowniki","Bezpieczeństwo","Prywatność","Zasilanie i temperatury","Monitor i obraz","Audio","Aplikacje i autostart","Diagnostyka i stabilność"]{ui.selectable_value(&mut self.catalog_category,category.into(),category);}});
if self.catalog_selected.len()!=items.len(){self.catalog_selected.resize(items.len(),false);}
let query=self.catalog_search.to_lowercase();
let filtered:Vec<_>=items.iter().enumerate().filter(|(_,item)|(self.catalog_category=="Wszystkie"||item.category==self.catalog_category)&&(query.is_empty()||item.title.to_lowercase().contains(&query)||item.category.to_lowercase().contains(&query))).collect();
let actionable=items.iter().filter(|item|catalog_action(item.title).is_some()).count();
let selected_actionable=items.iter().enumerate().filter(|(i,item)|self.catalog_selected[*i]&&catalog_action(item.title).is_some()).count();
ui.horizontal_wrapped(|ui|{
 if ui.button("☑ Zaznacz wszystko").clicked(){for (i,item) in items.iter().enumerate(){self.catalog_selected[i]=catalog_action(item.title).is_some();}}
 if ui.button("✦ Zaznacz zalecane").clicked(){for (i,item) in items.iter().enumerate(){self.catalog_selected[i]=catalog_action(item.title).map(|a|!a.starts_with("DIAG: ")).unwrap_or(false);}}
 if ui.button("Odznacz wszystko").clicked(){self.catalog_selected.fill(false);}
});
ui.horizontal(|ui|{ui.label(egui::RichText::new(format!("{} / {} pozycji",filtered.len(),items.len())).strong().color(egui::Color32::from_rgb(70,205,245)));ui.label(format!("•  {} zmian automatycznych  •  {} diagnostyk",actionable.saturating_sub(diagnostic),diagnostic));});
ui.horizontal(|ui|{if ui.add_enabled(selected_actionable>0&&!self.busy&&!self.installing,egui::Button::new(format!("Zastosuj wybrane ({selected_actionable})"))).clicked(){self.catalog_apply_dialog=true;}});
 ui.columns(2,|columns|{
  for (visible_idx,(idx,item)) in filtered.iter().enumerate(){
   let col=visible_idx%2;
   columns[col].vertical(|ui|{
    let action=catalog_action(item.title);
    let (status,color)=if action.map(|a|a.starts_with("DIAG: ")).unwrap_or(false){("DIAGNOSTYKA AUTO",egui::Color32::from_rgb(230,190,100))}else if action.is_some(){("AUTOMATYCZNY",egui::Color32::from_rgb(100,220,170))}else{("RĘCZNIE",egui::Color32::from_rgb(220,180,100))};
    egui::Frame::group(ui.style()).fill(egui::Color32::from_rgb(18,30,48)).stroke(egui::Stroke::new(1.0,egui::Color32::from_rgb(39,65,88))).rounding(egui::Rounding::same(14)).inner_margin(egui::Margin::same(15)).show(ui,|ui|{
     ui.set_min_height(168.0);ui.set_width(ui.available_width());
     ui.horizontal(|ui|{ui.add_enabled_ui(action.is_some(),|ui|{ui.checkbox(&mut self.catalog_selected[*idx],"");});ui.label(egui::RichText::new(status).small().strong().color(color));});
     ui.add_space(4.0);ui.label(egui::RichText::new(item.title).strong().size(18.0));
     ui.label(egui::RichText::new(item.category).small().color(egui::Color32::from_rgb(110,190,220)));
     ui.add_space(5.0);ui.add_sized([ui.available_width(),42.0],egui::Label::new(item.detail).wrap());
     if ui.button("Zobacz więcej  →").clicked(){self.catalog_detail=Some(*idx);}
    });
   });
  }
 });
});
if let Some(index)=self.catalog_detail {
 if let Some(item)=items.get(index) {
  let action=catalog_action(item.title);
  let screen=ctx.screen_rect();
  let dialog_width=(screen.width()-32.0).min(900.0).max(360.0);
  let dialog_height=(screen.height()*0.84).max(360.0);
  egui::Window::new(format!("Szczegóły: {}",item.title))
   .id(egui::Id::new("nexus_catalog_detail"))
   .anchor(egui::Align2::CENTER_TOP,egui::vec2(0.0,42.0))
   .collapsible(false).resizable(true)
   .default_size(egui::vec2(dialog_width,dialog_height))
   .max_size(egui::vec2(dialog_width,dialog_height))
   .show(ctx,|ui|{
    ui.set_min_width(dialog_width-24.0);
    ui.label(egui::RichText::new(item.category).small().color(egui::Color32::from_rgb(110,190,220)));
    ui.heading(item.title);
    egui::ScrollArea::vertical().id_salt("nexus_catalog_detail_scroll").max_height(dialog_height-112.0).auto_shrink([false,false]).show(ui,|ui|{
     if let Some(action)=action {
      if action.starts_with("DIAG: "){ui.colored_label(egui::Color32::from_rgb(230,190,100),"DIAGNOSTYKA AUTOMATYCZNA — tylko odczyt");ui.label("NEXUS uruchomi kontrolę systemu i pokaże wynik po zatwierdzeniu. Skrypt nie zmienia ustawień Windows.");}
      else{ui.colored_label(egui::Color32::from_rgb(100,220,170),"AUTOMATYCZNA ZMIANA");ui.label(catalog_auto_description(item.title));ui.label("Przed wykonaniem NEXUS pokaże podsumowanie i poprosi o potwierdzenie.");}
     }else{
      ui.colored_label(egui::Color32::from_rgb(220,180,90),"INSTRUKCJA RĘCZNA");
      ui.label("Ta pozycja nie jest wykonywana automatycznie. Wykonaj ją samodzielnie:");
      for (step,text) in catalog_manual_steps(item.title,item.category).iter().enumerate(){ui.horizontal_wrapped(|ui|{ui.label(egui::RichText::new(format!("{}.",step+1)).strong().color(egui::Color32::from_rgb(72,211,247)));ui.label(*text);});}
     }
     ui.separator();ui.label(egui::RichText::new("Dodatkowe informacje").strong());ui.label(item.detail);
    });
    ui.separator();
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{if ui.button("Zamknij").clicked(){self.catalog_detail=None;}});
   });
 }else{self.catalog_detail=None;}
}
}else if self.tab==10 {
 ui.heading(if self.lang_en{"Hardware Intelligence"}else{"Hardware Intelligence"});
 ui.label(if self.lang_en{"A clear overview of your CPU, GPU, memory, motherboard, storage and connected devices. The scan is read-only."}else{"Czytelny przegląd CPU, GPU, pamięci, płyty głównej, dysków i podłączonych urządzeń. Skan jest tylko do odczytu."});
 if ui.add_enabled(!self.busy,egui::Button::new(if self.lang_en{"Scan hardware"}else{"Skanuj sprzęt"})).clicked(){self.start(Kind::Hardware);}
 if !self.hardware_rows.is_empty(){ui.add_space(8.0);ui.columns(2,|cols|{for(i,(name,value))in self.hardware_rows.iter().enumerate(){cols[i%2].group(|ui|{ui.label(egui::RichText::new(name).strong().color(egui::Color32::from_rgb(72,211,247)));ui.label(egui::RichText::new(value).monospace());});}});}
}else if self.tab==11 {
 ui.heading(if self.lang_en{"Smart Gaming Mode"}else{"Smart Gaming Mode"});
 ui.label(if self.lang_en{"Detects selected running games and gives you control over the Gaming profile. It never kills processes or changes settings without confirmation."}else{"Wykrywa wybrane uruchomione gry i daje kontrolę nad profilem Gaming. Nie zamyka procesów ani nie zmienia ustawień bez potwierdzenia."});
 ui.horizontal(|ui|{if ui.add_enabled(!self.busy,egui::Button::new(if self.lang_en{"Detect running games"}else{"Wykryj uruchomione gry"})).clicked(){self.start(Kind::Gaming);}if ui.button(if self.lang_en{"Enable Gaming profile…"}else{"Włącz profil Gaming…"}).clicked(){self.gaming_dialog=true;}});
 egui::Frame::group(ui.style()).fill(egui::Color32::from_rgb(18,30,48)).rounding(egui::Rounding::same(14)).inner_margin(egui::Margin::same(16)).show(ui,|ui|{ui.label(egui::RichText::new(if self.lang_en{"CURRENT PROFILE"}else{"AKTYWNY PROFIL"}).small().strong().color(egui::Color32::from_rgb(72,211,247)));ui.heading(&self.profile);ui.label(if self.lang_en{"Gaming profile only applies the existing reversible Game Mode settings. No guaranteed FPS increase."}else{"Profil Gaming stosuje istniejące, odwracalne ustawienia Game Mode. Nie gwarantuje wzrostu FPS."});});
 if !self.gaming_rows.is_empty(){ui.heading(if self.lang_en{"Detection results"}else{"Wyniki wykrywania"});for(n,d)in &self.gaming_rows{ui.group(|ui|{ui.label(egui::RichText::new(n).strong());ui.label(egui::RichText::new(d).monospace());});}}
}else if self.tab==12 {
 ui.heading(if self.lang_en{"Privacy Center"}else{"Centrum prywatności"});
 ui.label(if self.lang_en{"Read-only audit of selected per-user privacy settings. Review each setting before changing it in Windows. Core security services are never disabled."}else{"Odczytowy przegląd wybranych ustawień prywatności bieżącego użytkownika. Przed zmianą sprawdź każde ustawienie w Windows. Usługi zabezpieczeń nie są wyłączane."});
 if ui.add_enabled(!self.busy,egui::Button::new(if self.lang_en{"Audit privacy settings"}else{"Sprawdź ustawienia prywatności"})).clicked(){self.start(Kind::Privacy);}
 if !self.privacy_rows.is_empty(){for(n,d)in &self.privacy_rows{ui.group(|ui|{ui.label(egui::RichText::new(n).strong());ui.label(egui::RichText::new(d).monospace());});}}
 if ui.button(if self.lang_en{"Open Windows privacy settings"}else{"Otwórz ustawienia prywatności Windows"}).clicked(){let _=open_url("ms-settings:privacy");}
}else if self.tab==13 {
 ui.heading(if self.lang_en{"App Manager"}else{"Menedżer aplikacji"});
 ui.label(if self.lang_en{"Inventory installed desktop apps and review your current-user startup entries. Uninstall actions are intentionally not automated."}else{"Przeglądaj zainstalowane aplikacje i wpisy autostartu bieżącego użytkownika. Odinstalowanie nie jest wykonywane automatycznie."});
 ui.horizontal(|ui|{if ui.add_enabled(!self.busy,egui::Button::new(if self.lang_en{"Scan installed apps"}else{"Skanuj zainstalowane aplikacje"})).clicked(){self.start(Kind::Apps);}if ui.button(if self.lang_en{"Manage startup…"}else{"Zarządzaj autostartem…"}).clicked(){match list_user_startup(){Ok(e)=>{self.startup_selected=vec![false;e.len()];self.startup_entries=e;self.startup_dialog=true;self.startup_status.clear();},Err(e)=>self.startup_status=format!("Startup scan failed: {e}")}}});
 if !self.app_rows.is_empty(){for(n,d)in &self.app_rows{ui.group(|ui|{ui.label(egui::RichText::new(n).strong());ui.label(egui::RichText::new(d).monospace());});}}
}else if self.tab==14 {
 ui.heading(if self.lang_en{"Network Optimizer"}else{"Optymalizacja sieci"});
 ui.label(if self.lang_en{"Read-only checks for network adapters and basic latency. Results vary with router load, Wi-Fi quality and internet routing."}else{"Odczytowe testy kart sieciowych i podstawowych opóźnień. Wyniki zależą od obciążenia routera, jakości Wi-Fi i trasy internetowej."});
 if ui.add_enabled(!self.busy,egui::Button::new(if self.lang_en{"Run network checks"}else{"Uruchom testy sieci"})).clicked(){self.start(Kind::Network);}
 if !self.network_rows.is_empty(){for(n,d)in &self.network_rows{ui.group(|ui|{ui.label(egui::RichText::new(n).strong());ui.label(egui::RichText::new(d).monospace());});}}
}else if self.tab==15 {
 ui.heading(if self.lang_en{"Storage Cleaner"}else{"Czyszczenie dysku"});
 ui.label(if self.lang_en{"Safe maintenance removes only user TEMP files older than seven days and flushes DNS. Deleted files cannot be restored."}else{"Bezpieczna konserwacja usuwa tylko pliki TEMP użytkownika starsze niż siedem dni i czyści DNS. Usuniętych plików nie można przywrócić."});
 if ui.button(if self.lang_en{"Review and run maintenance…"}else{"Sprawdź i uruchom konserwację…"}).clicked(){self.maintenance_preview=preview_safe_maintenance(self.lang_en);self.maintenance_dialog=true;}
 if !self.maintenance_status.is_empty(){ui.label(&self.maintenance_status);}
}else if self.tab==16 {
 ui.heading(if self.lang_en{"Benchmark Center"}else{"Centrum benchmarków"});
 ui.label(if self.lang_en{"Runs a small CPU micro-test, not an in-game FPS benchmark. Compare only on the same PC under similar power and background-load conditions."}else{"Uruchamia krótki test CPU, a nie benchmark FPS w grze. Porównuj wyniki tylko na tym samym komputerze, przy podobnym zasilaniu i obciążeniu w tle."});
 if ui.add_enabled(!self.busy,egui::Button::new(if self.lang_en{"Run CPU micro-test"}else{"Uruchom test CPU"})).clicked(){self.start(Kind::Benchmark);}
 if !self.benchmark_rows.is_empty(){for(n,d)in &self.benchmark_rows{ui.group(|ui|{ui.label(egui::RichText::new(n).strong());ui.label(egui::RichText::new(d).monospace());});}}
}else if self.tab==18 {
 ui.heading("Performance Overlay");
 ui.label(if self.lang_en{"A compact always-on-top overlay. CPU and RAM are read locally; NVIDIA GPU telemetry uses nvidia-smi when available. FPS and frametime need game graphics API integration."}else{"Kompaktowy overlay zawsze na wierzchu. CPU i RAM są odczytywane lokalnie; telemetria GPU NVIDIA korzysta z nvidia-smi, jeśli jest dostępne. FPS i frametime wymagają integracji z API graficznym."});
 if ui.button(if self.overlay_enabled{if self.lang_en{"Hide overlay"}else{"Ukryj overlay"}}else{if self.lang_en{"Show overlay"}else{"Pokaż overlay"}}).clicked(){self.set_overlay(!self.overlay_enabled);}
 ui.separator();ui.heading(if self.lang_en{"Live preview"}else{"Podgląd na żywo"});
 ui.label(format!("CPU: {:.1}%   |   {} MHz   |   RAM: {:.1}/{:.1} GB",self.overlay_metrics.cpu,self.overlay_metrics.cpu_clock_mhz.map(|v|v.to_string()).unwrap_or_else(||"—".into()),self.overlay_metrics.ram_used_gb,self.overlay_metrics.ram_total_gb));
 if let Some(g)=self.overlay_metrics.gpu{ui.label(format!("GPU: {g:.0}%   |   Temp: {}°C   |   Clock: {} MHz",self.overlay_metrics.gpu_temp.map(|v|v.to_string()).unwrap_or_else(||"—".into()),self.overlay_metrics.gpu_clock.map(|v|v.to_string()).unwrap_or_else(||"—".into())));}else{ui.label(if self.lang_en{"GPU telemetry unavailable; NVIDIA nvidia-smi is required."}else{"Brak telemetrii GPU; wymagane jest nvidia-smi sterownika NVIDIA."});}
 ui.label(if self.lang_en{"FPS: unavailable until game/API integration is added."}else{"FPS: niedostępne do czasu dodania integracji z grami/API."});
}else if self.tab==17 {
 ui.heading(if self.lang_en{"Recovery Center"}else{"Centrum odzyskiwania"});
 ui.label(if self.lang_en{"Restore backed-up settings and driver packages. A registry backup is not a full system image."}else{"Przywracaj zapisane ustawienia i pakiety sterowników. Kopia rejestru nie jest pełnym obrazem systemu."});
 if ui.button(if self.lang_en{"Open Recovery / Rollback"}else{"Otwórz Rollback"}).clicked(){self.tab=3;}
}else if self.tab==8 {
 ui.heading(if self.lang_en{"NEXUS Updates"}else{"Aktualizacje NEXUS"});
 ui.label("Sprawdzanie wydań w GitHub. Plik aktualizacji jest pobierany i weryfikowany sumą SHA-256; instalacja wymaga Twojego potwierdzenia.");
 if ui.add_enabled(self.urx.is_none()&&!self.downloading_update&&!self.installing,egui::Button::new("Sprawdź aktualizacje")).clicked(){self.updates()}
 if !self.update.is_empty(){ui.label(&self.update);}
 if !self.update_status.is_empty(){ui.label(&self.update_status);}
 if self.downloading_update{ui.label("Pobieranie i sprawdzanie sumy SHA256…");}
 if self.downloaded_update.is_some()&&!self.downloading_update&&ui.button("Zainstaluj pobraną aktualizację…").clicked(){self.update_install_dialog=true;}
 if self.previous_update.as_ref().map(|p|p.is_file()).unwrap_or(false)&&ui.button("Cofnij ostatnią aktualizację programu…").clicked(){self.update_rollback_dialog=true;}
 if let Some(url)=&self.url{if ui.link("GitHub Releases").clicked(){let _=open_url(url);}}
}
if self.update_install_dialog{
 egui::Window::new("Zainstaluj aktualizację NEXUS").collapsible(false).resizable(false).show(ctx,|ui|{
  ui.label("Pobrany plik został zweryfikowany sumą SHA256 z wydania GitHub. Instalator zapisze kopię obecnego EXE, podmieni plik po zamknięciu programu i uruchomi nową wersję.");
  ui.label("Jeśli podmiana się nie powiedzie, skrypt spróbuje przywrócić poprzedni plik. Nie zamykaj komputera podczas aktualizacji.");
  ui.horizontal(|ui|{if ui.button("Zainstaluj i uruchom ponownie").clicked(){if let Some(path)=self.downloaded_update.clone(){match schedule_self_update(&path){Ok(())=>std::process::exit(0),Err(e)=>self.update_status=format!("Nie można uruchomić aktualizatora: {e}")}}self.update_install_dialog=false;}if ui.button("Anuluj").clicked(){self.update_install_dialog=false;}});
 });
}
if self.update_rollback_dialog{
 egui::Window::new("Cofnij aktualizację NEXUS").collapsible(false).resizable(false).show(ctx,|ui|{
  ui.label("NEXUS przywróci poprzedni plik EXE zapisany przed ostatnią aktualizacją i ponownie uruchomi program.");
  ui.horizontal(|ui|{if ui.button("Przywróć poprzednią wersję").clicked(){if let Some(path)=self.previous_update.clone(){match schedule_self_update(&path){Ok(())=>std::process::exit(0),Err(e)=>self.update_status=format!("Nie można uruchomić rollbacku: {e}")}}self.update_rollback_dialog=false;}if ui.button("Anuluj").clicked(){self.update_rollback_dialog=false;}});
 });
}
if self.driver_restore_dialog{
 egui::Window::new("Przywróć sterowniki").collapsible(false).resizable(false).show(ctx,|ui|{
  ui.label("NEXUS ponownie doda pakiety sterowników z ostatniego eksportu przez pnputil. Windows może wybrać je dla podłączonych urządzeń. Operacja może wymagać administratora i restartu.");
  ui.horizontal(|ui|{if ui.button("Tak, przywróć pakiety").clicked(){self.driver_restore_dialog=false;self.begin_driver_restore();}if ui.button("Anuluj").clicked(){self.driver_restore_dialog=false;}});
 });
}
if self.install_dialog{
 egui::Window::new("Potwierdź aktualizację sterowników").collapsible(false).resizable(false).show(ctx,|ui|{
  ui.label(format!("Windows Update zgłosił {} aktualizacji sterowników.",self.driver_update_count));
  ui.label("NEXUS utworzy punkt przywracania Windows i wyeksportuje obecne pakiety sterowników. Następnie poprosi o uprawnienia administratora (UAC), pobierze i zainstaluje aktualizacje oferowane przez Windows Update. Aktualizacje wymagające niezaakceptowanej licencji zostaną pominięte.");
  ui.label("Komputer może wymagać ponownego uruchomienia. Nie wyłączaj go w trakcie instalacji.");
  ui.horizontal(|ui|{if ui.button("Zgadzam się — utwórz kopie i instaluj").clicked(){self.install_dialog=false;self.begin_driver_install();}if ui.button("Anuluj").clicked(){self.install_dialog=false;}});
 });
}
if self.apply_selected_dialog{
 egui::Window::new("Potwierdź zastosowanie wybranych tweaków").collapsible(false).resizable(false).show(ctx,|ui|{
  ui.label("NEXUS uruchomi zaznaczone skrypty diagnostyczne oraz wykona obsługiwane zmiany. Diagnostyka tylko odczytuje stan systemu. Zmiany odwracalne otrzymają kopie i weryfikację; w razie błędu NEXUS spróbuje je cofnąć.");
  for c in self.changes.iter().filter(|c|c.selected&&matches!(c.name.as_str(),"Włącz Gaming Mode"|"Włącz plan wysokiej wydajności"|"Wyłącz akcelerację myszy"|"Skróć opóźnienie menu Windows"|"Zwolnij miejsce na dysku")){ui.label(format!("• {}",c.name));}
  if self.changes.iter().any(|c|c.selected&&c.name=="Zwolnij miejsce na dysku"){ui.colored_label(egui::Color32::from_rgb(235,185,90),"Konserwacja usuwa tylko pliki z TEMP starsze niż 7 dni oraz czyści pamięć DNS. Usunięcia plików TEMP nie można cofnąć.");}
  ui.horizontal(|ui|{if ui.button("Utwórz kopie i zastosuj").clicked(){let names=self.changes.iter().filter(|c|c.selected).map(|c|c.name.clone()).collect::<Vec<_>>();self.apply_selected_status=match apply_selected_tweaks(&names){Ok(msg)=>msg,Err(e)=>format!("Niepowodzenie: {e}")};self.apply_selected_dialog=false;}if ui.button("Anuluj").clicked(){self.apply_selected_dialog=false;}});
 });
}
if self.catalog_apply_dialog{
  let screen=ctx.screen_rect();
  let dialog_width=(screen.width()-32.0).min(900.0).max(360.0);
  let dialog_height=(screen.height()*0.88).max(380.0);
  egui::Window::new("Potwierdź tweaki z biblioteki")
   .id(egui::Id::new("nexus_catalog_apply_dialog"))
   .anchor(egui::Align2::CENTER_TOP,egui::vec2(0.0,18.0))
   .collapsible(false).resizable(true)
   .default_size(egui::vec2(dialog_width,dialog_height))
   .max_size(egui::vec2(dialog_width,dialog_height))
   .show(ctx,|ui|{
    ui.set_min_width(dialog_width-24.0);
    let items=optimization_catalog::catalog();
    let names:Vec<String>=items.iter().enumerate().filter(|(i,_)|self.catalog_selected.get(*i).copied().unwrap_or(false)).filter_map(|(_,item)|catalog_action(item.title).map(str::to_string)).collect();
    let auto_count=names.iter().filter(|n|!n.starts_with("DIAG: ")).count();
    let diagnostic_count=names.len()-auto_count;
    ui.label(format!("Zaznaczono {} pozycji: {} automatycznych zmian i {} diagnostyk.",names.len(),auto_count,diagnostic_count));
    ui.label("Diagnostyka tylko odczytuje dane. Zmiany systemowe tworzą kopie i są weryfikowane.");
    egui::ScrollArea::vertical().id_salt("nexus_catalog_apply_list").max_height((dialog_height-190.0).max(150.0)).auto_shrink([false,false]).show(ui,|ui|{
     for name in &names{ui.label(format!("• {}",name.trim_start_matches("DIAG: ")));}
    });
    if names.iter().any(|n|n=="Zwolnij miejsce na dysku"){ui.colored_label(egui::Color32::from_rgb(235,185,90),"Uwaga: usuwa pliki TEMP starsze niż 7 dni i czyści DNS. Usuniętych plików nie da się przywrócić.");}
    if names.iter().any(|n|n=="Utwórz punkt przywracania"){ui.colored_label(egui::Color32::from_rgb(235,185,90),"Wymaga potwierdzenia UAC. Działa tylko przy włączonej Ochronie systemu; punkt przywracania nie zastępuje kopii zapasowej plików.");}
    ui.separator();
    ui.horizontal(|ui|{
     if ui.add_enabled(!names.is_empty(),egui::Button::new("Utwórz kopie i zastosuj")).clicked(){self.apply_selected_status=match apply_selected_tweaks(&names){Ok(msg)=>msg,Err(e)=>format!("Niepowodzenie: {e}")};self.catalog_apply_dialog=false;self.catalog_selected.fill(false);}
     if ui.button("Anuluj").clicked(){self.catalog_apply_dialog=false;}
    });
  });
}
if self.startup_dialog{
 egui::Window::new("Autostart — bieżący użytkownik").collapsible(false).resizable(true).default_width(620.0).show(ctx,|ui|{
  ui.label("Zaznacz aplikacje, których nie chcesz uruchamiać razem z Windowsem. Obsługiwane są tylko wpisy Run i RunOnce bieżącego konta. Nie modyfikujemy usług, sterowników ani zabezpieczeń.");
  egui::ScrollArea::vertical().max_height(340.0).show(ui,|ui|{for (i,(n,p,k,c)) in self.startup_entries.iter().enumerate(){ui.checkbox(&mut self.startup_selected[i],n);ui.label(egui::RichText::new(format!("{k} • {p}")).small().color(egui::Color32::GRAY));ui.label(egui::RichText::new(c).small().color(egui::Color32::GRAY));ui.separator();}});
  let count=self.startup_selected.iter().filter(|x|**x).count();ui.label(format!("Wybrane: {count}"));
  ui.horizontal(|ui|{if ui.add_enabled(count>0,egui::Button::new("Zapisz kopię i wyłącz")).clicked(){self.startup_status=match disable_startup(&self.startup_entries,&self.startup_selected){Ok(p)=>format!("Wpisy wyłączone i zweryfikowane. Kopia: {}",p.display()),Err(e)=>format!("Błąd autostartu: {e}")};self.startup_dialog=false;}if ui.button("Anuluj").clicked(){self.startup_dialog=false;}});
 });
}
if self.maintenance_dialog{
 egui::Window::new("Potwierdź bezpieczną konserwację").collapsible(false).resizable(false).show(ctx,|ui|{
  ui.label("NEXUS wyczyści stare pliki z głównego folderu TEMP użytkownika (starsze niż 7 dni; pliki używane zostaną pominięte) i odświeży pamięć DNS. Nie usuwa dokumentów, pobranych plików ani zawartości Kosza.");
  ui.separator();ui.label(&self.maintenance_preview);
  ui.horizontal(|ui|{if ui.button("Uruchom konserwację").clicked(){self.maintenance_status=run_safe_maintenance();self.maintenance_dialog=false;}if ui.button("Anuluj").clicked(){self.maintenance_dialog=false;}});
 });
}
if self.mouse_dialog{
 egui::Window::new("Potwierdź ustawienia myszy").collapsible(false).resizable(false).show(ctx,|ui|{
  ui.label("NEXUS zapisze kopię klucza myszy, ustawi MouseSpeed, MouseThreshold1 i MouseThreshold2 na 0, a następnie zweryfikuje wartości. Zmieni to sposób odczuwania ruchu myszy. Możesz cofnąć zmianę w zakładce Rollback.");
  ui.horizontal(|ui|{if ui.button("Zapisz kopię i wyłącz akcelerację").clicked(){self.mouse_status=match apply_mouse_precision(){Ok(p)=>format!("Akceleracja myszy wyłączona i zweryfikowana. Kopia: {}",p.display()),Err(e)=>format!("Nie udało się zmienić ustawień myszy: {e}")};self.mouse_dialog=false;}if ui.button("Anuluj").clicked(){self.mouse_dialog=false;}});
 });
}
if self.power_dialog{
 egui::Window::new("Potwierdź plan wysokiej wydajności").collapsible(false).resizable(false).show(ctx,|ui|{
  ui.label("NEXUS zapisze GUID obecnego planu, przełączy Windows na Wysoka wydajność i sprawdzi wynik. Może to zwiększyć pobór energii i temperatury; nie gwarantuje wzrostu FPS.");
  ui.horizontal(|ui|{if ui.button("Zapisz kopię i zastosuj").clicked(){self.power_status=match apply_high_performance(){Ok(p)=>format!("Plan Wysoka wydajność aktywny i zweryfikowany. Kopia poprzedniego planu: {}",p.display()),Err(e)=>format!("Nie udało się zastosować planu: {e}")};self.power_dialog=false;}if ui.button("Anuluj").clicked(){self.power_dialog=false;}});
 });
}
if self.power_rollback_dialog{
 egui::Window::new("Przywróć plan zasilania").collapsible(false).resizable(false).show(ctx,|ui|{
  ui.label("NEXUS przywróci GUID zapisany przed zmianą i zweryfikuje aktywny plan.");
  ui.horizontal(|ui|{if ui.button("Przywróć poprzedni plan").clicked(){self.power_status=match restore_latest_power_backup(){Ok(p)=>format!("Przywrócono poprzedni plan: {}",p.display()),Err(e)=>format!("Rollback planu nie powiódł się: {e}")};self.power_rollback_dialog=false;}if ui.button("Anuluj").clicked(){self.power_rollback_dialog=false;}});
 });
}
if self.gaming_dialog{
 egui::Window::new("Potwierdź Gaming Mode").collapsible(false).resizable(false).show(ctx,|ui|{
  ui.label("NEXUS utworzy kopię rejestru, a następnie zmieni trzy wartości w HKCU. Czy chcesz kontynuować?");
  ui.horizontal(|ui|{if ui.button("Utwórz kopię i włącz").clicked(){self.rollback_note=match apply_gaming_mode(){Ok(p)=>{self.profile="Gaming".into();let _=save_profile(&self.profile);format!("Gaming Mode włączony. Kopia rejestru: {}",p.display())},Err(e)=>format!("Nie udało się bezpiecznie włączyć Gaming Mode: {e}")};self.gaming_dialog=false;}if ui.button("Anuluj").clicked(){self.gaming_dialog=false;}});
 });
}
if self.restore_dialog{
 let gaming_only=self.restore_gaming_only;
 egui::Window::new(if gaming_only{"Przywróć Gaming Mode"}else{"Przywróć ostatnią kopię rejestru"}).collapsible(false).resizable(false).show(ctx,|ui|{
  ui.label(if gaming_only{"Przywrócone zostaną klucze GameBar i GameConfigStore z najnowszej kopii Gaming Mode."}else{"Przywrócone zostaną klucze rejestru zapisane w najnowszej kopii NEXUS. Bieżące wartości tych kluczy zostaną zastąpione."});
  ui.horizontal(|ui|{if ui.button("Przywróć teraz").clicked(){let result=if gaming_only{restore_latest_gaming_backup()}else{restore_latest_backup()};self.rollback_note=match result{Ok(p)=>{let restored_gaming=gaming_only||p.file_name().map(|n|n.to_string_lossy().starts_with("gaming-")).unwrap_or(false);if restored_gaming{self.profile="Balanced".into();let _=save_profile(&self.profile);}format!("Przywrócono kopię: {}",p.display())},Err(e)=>format!("Przywracanie nie powiodło się: {e}")};self.restore_dialog=false;}if ui.button("Anuluj").clicked(){self.restore_dialog=false;}});
 });
}
if self.backup_dialog{
 egui::Window::new("Kopia zapasowa przed zmianą").collapsible(false).resizable(false).show(ctx,|ui|{
  ui.label("Wybrano zmianę rejestru lub Wi-Fi. Czy zapisać obecne ustawienia w zakładce Rollback przed kontynuowaniem?");
  ui.checkbox(&mut self.backup_choice,"Zapisz kopię obecnych ustawień");
  ui.horizontal(|ui|{
   if ui.button("Kontynuuj").clicked(){
    if self.backup_choice{
     self.rollback_note="Kopia zapasowa NIE została utworzona. Silnik backupu i zmian nie jest jeszcze gotowy — żadna zmiana nie została zastosowana.".into();
    }else{
     self.rollback_note="Anulowano: bez kopii zapasowej zmiany rejestru i Wi-Fi nie mogą być zastosowane.".into();
    }
    self.backup_dialog=false;
   }
   if ui.button("Anuluj").clicked(){self.backup_dialog=false;}
  });
 });
}
});}}
fn open_url(url:&str)->Result<(),std::io::Error>{#[cfg(target_os="windows")]{hidden_command("cmd").args(["/C","start","",url]).spawn().map(|_|())}#[cfg(not(target_os="windows"))]{let _=url;Ok(())}}
#[cfg(test)]
mod tests{
 use super::{backup_manifest_entry_allowed,catalog_action,driver_result_label,format_driver_install_result,is_newer_version,recommendations_from_scan,startup_path_allowed};
 #[test] fn catalog_exposes_only_real_implemented_actions(){
  assert_eq!(catalog_action("Włącz Windows Game Mode"),Some("Włącz Gaming Mode"));
  assert_eq!(catalog_action("Punkt przywracania przed większymi zmianami"),Some("Utwórz punkt przywracania"));
  assert_eq!(catalog_action("Utwórz punkt przywracania przed aktualizacją"),Some("Utwórz punkt przywracania"));
  assert_eq!(catalog_action("Oczyść pliki tymczasowe narzędziem Windows"),Some("Zwolnij miejsce na dysku"));
  assert_eq!(catalog_action("Zaktualizuj definicje Defendera"),Some("Zaktualizuj definicje Defendera"));
  assert_eq!(catalog_action("Włącz zaporę Windows"),None);
  assert_eq!(catalog_action("Sprawdź stan zapory Windows"),Some("DIAG: Sprawdź stan zapory Windows"));
 }
 #[test] fn ten_catalog_diagnostics_are_executable(){
  let titles=[
   "Sprawdź integralność plików systemowych","Sprawdź stan zdrowia dysków (Windows)","Sprawdź TRIM dla SSD",
   "Zweryfikuj system plików","Sprawdź opóźnienia do routera","Sprawdź utratę pakietów",
   "Zweryfikuj DNS","Sprawdź ochronę w czasie rzeczywistym Defendera",
   "Sprawdź stan zapory Windows","Sprawdź błędy urządzeń w Menedżerze urządzeń",
   "Sprawdź magazyn składników Windows (DISM)",
   "Przejrzyj błędy dziennika System (24 h)",
   "Przejrzyj błędy dziennika Aplikacja (24 h)",
   "Sprawdź zdarzenia awarii systemu (BugCheck)",
   "Sprawdź usługi Windows Update i BITS",
   "Sprawdź oczekujący restart Windows",
   "Zrób inwentaryzację autostartu",
   "Sprawdź procesy z największym użyciem CPU",
   "Sprawdź procesy z największym użyciem RAM",
   "Sprawdź konfigurację IP i DNS kart sieciowych",
   "Sprawdź tablicę routingu sieci",
   "Sprawdź konfigurację proxy Windows",
   "Sprawdź dostępne punkty przywracania",
   "Sprawdź konfigurację pliku stronicowania",
   "Sprawdź status szyfrowania BitLocker",
   "Sprawdź rozdzielczość i odświeżanie ekranów",
   "Sprawdź urządzenia audio",
   "Sprawdź sterowniki bez podpisu cyfrowego",
   "Sprawdź automatyczne usługi zatrzymane",
   "Sprawdź wolne miejsce na woluminach"
  ];
  for title in titles{assert!(catalog_action(title).unwrap_or("").starts_with("DIAG: "),"{title}");}
 }
 #[test] fn fifty_manual_catalog_entries_are_now_runnable_diagnostics(){
  let titles=[
   "Sprawdź aktualizacje Windows",
   "Przejrzyj aplikacje z uprawnieniami startowymi",
   "Przejrzyj dziennik błędów systemu",
   "Sprawdź stan usług Windows",
   "Zweryfikuj ustawienia powiadomień",
   "Przejrzyj funkcje opcjonalne Windows",
   "Sprawdź ustawienia Game DVR",
   "Sprawdź nakładki aplikacji",
   "Sprawdź preferowany procesor graficzny aplikacji",
   "Zweryfikuj wykorzystanie GPU",
   "Zweryfikuj taktowanie pod obciążeniem",
   "Przejrzyj procesy obciążające CPU",
   "Zweryfikuj plan zasilania",
   "Sprawdź obciążenie poszczególnych rdzeni",
   "Przejrzyj aplikacje obciążające CPU w tle",
   "Sprawdź wykorzystanie RAM",
   "Zidentyfikuj procesy zużywające pamięć",
   "Sprawdź plik stronicowania",
   "Sprawdź błędy pamięci w Podglądzie zdarzeń",
   "Sprawdź zapas wolnej pamięci",
   "Sprawdź wolne miejsce na SSD",
   "Przejrzyj folder Pobrane",
   "Znajdź duże pliki użytkownika",
   "Sprawdź jakość połączenia przewodowego",
   "Zweryfikuj siłę sygnału Wi-Fi",
   "Sprawdź zajętość kanałów Wi-Fi",
   "Sprawdź obciążenie sieci przez aplikacje",
   "Zweryfikuj datę sterownika chipsetu",
   "Sprawdź sterownik audio",
   "Sprawdź sterownik LAN i Wi-Fi",
   "Zweryfikuj sterownik kontrolera pamięci",
   "Sprawdź podpis cyfrowy sterownika",
   "Sprawdź stan SmartScreen",
   "Przejrzyj aplikacje uruchamiane przy starcie",
   "Sprawdź szyfrowanie urządzenia",
   "Zweryfikuj kopie zapasowe",
   "Sprawdź historię ochrony Windows",
   "Przejrzyj uprawnienia lokalizacji aplikacji",
   "Przejrzyj uprawnienia mikrofonu",
   "Przejrzyj uprawnienia kamery",
   "Sprawdź uprawnienia aplikacji działających w tle",
   "Przejrzyj dane diagnostyczne Windows",
   "Sprawdź synchronizację ustawień",
   "Sprawdź aktualne odświeżanie monitora",
   "Sprawdź dostępne urządzenia audio",
   "Sprawdź opóźnienie audio Bluetooth",
   "Zweryfikuj domyślne urządzenie komunikacyjne",
   "Przejrzyj zainstalowane programy",
   "Sprawdź konflikty aplikacji startowych",
   "Sprawdź logi awarii aplikacji",
  ];
  assert_eq!(titles.len(),50);
  for title in titles{
   let expected=format!("DIAG: {title}");
   assert!(catalog_action(title).map(|a|a==expected).unwrap_or(false),"{title}");
  }
 }
 #[test] fn startup_restore_accepts_only_current_user_run_keys(){
  assert!(startup_path_allowed("HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Run"));
  assert!(startup_path_allowed("HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce"));
  assert!(!startup_path_allowed("HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Policies\\Explorer"));
 }
 #[test] fn registry_backup_manifest_is_allowlisted(){
  assert!(backup_manifest_entry_allowed("EXISTS","HKCU\\Software\\Microsoft\\GameBar","GameBar.reg"));
  assert!(backup_manifest_entry_allowed("EXISTS","HKCU\\Control Panel\\Mouse","Mouse.reg"));
  assert!(backup_manifest_entry_allowed("ABSENT","HKCU\\System\\GameConfigStore","-"));
  assert!(!backup_manifest_entry_allowed("EXISTS","HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run","Run.reg"));
  assert!(!backup_manifest_entry_allowed("EXISTS","HKCU\\Software\\Microsoft\\GameBar","..\\evil.reg"));
  assert!(!backup_manifest_entry_allowed("ABSENT","HKCU\\Control Panel\\Mouse","-"));
 }
 #[test] fn version_comparison_handles_release_tags(){assert!(is_newer_version("v0.2.0","0.1.9"));assert!(!is_newer_version("v0.1.0","0.1.0"));assert!(!is_newer_version("v0.1.0","0.2.0"));}
 #[test] fn driver_install_result_reports_reboot_requirement(){
  let raw=r#"{"status":"completed","resultCode":2,"rebootRequired":true,"updates":[{"title":"Test driver","result":2}],"skipped":[],"backup":"C:\\backup"}"#;
  let result=format_driver_install_result(raw);
  assert!(result.contains("Wymagany restart: TAK"));
  assert!(result.contains("Test driver"));
 }
 #[test] fn driver_install_result_reports_partial_failures(){
  let raw=r#"{"status":"partial_failure","resultCode":3,"rebootRequired":false,"updates":[{"title":"Working driver","result":2},{"title":"Failed driver","result":4}],"skipped":[],"backup":"C:\\backup"}"#;
  let result=format_driver_install_result(raw);
  assert!(result.contains("zakończyła się częściowo"));
  assert!(result.contains("Working driver (sukces)"));
  assert!(result.contains("Failed driver (niepowodzenie)"));
 }
 #[test] fn driver_result_codes_are_human_readable(){
  assert_eq!(driver_result_label(2),"sukces");
  assert_eq!(driver_result_label(3),"sukces z błędami");
  assert_eq!(driver_result_label(4),"niepowodzenie");
  assert_eq!(driver_result_label(5),"przerwano");
 }
 #[test] fn driver_install_result_handles_no_updates(){
  let raw=r#"{"status":"no_eligible_updates","backup":"C:\\backup"}"#;
  assert!(format_driver_install_result(raw).contains("Brak aktualizacji"));
 }
 #[test] fn recommendations_only_follow_detected_issues(){
  let clean=vec![(String::from("Defender i Windows Update"),String::from("Defender: True; realtime: True"))];
  assert!(recommendations_from_scan(&clean).is_empty());
  let issue=vec![(String::from("Defender i Windows Update"),String::from("Defender: False; realtime: False"))];
  assert_eq!(recommendations_from_scan(&issue).len(),1);
 }
}

fn main()->eframe::Result<()>{let o=eframe::NativeOptions{viewport:egui::ViewportBuilder::default().with_inner_size([1040.0,760.0]).with_min_inner_size([820.0,600.0]),..Default::default()};eframe::run_native("NEXUS OPTIMIZER",o,Box::new(|_|{let mut a=App::default();if a.agreement_accepted{a.updates();}Ok(Box::new(a))}))}

fn install_windows_update_drivers()->String{
 let base=std::env::var_os("APPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
 let root=base.join("NEXUS-OPTIMIZER").join("DriverBackups");
 if let Err(e)=std::fs::create_dir_all(&root){return format!("Nie można utworzyć katalogu kopii: {e}");}
 let stamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
 let backup=root.join(format!("driver-{stamp}"));
 if let Err(e)=std::fs::create_dir_all(&backup){return format!("Nie można utworzyć kopii sterowników: {e}");}
 let result=backup.join("install-result.json");
 let script_path=backup.join("install-drivers.ps1");
 let q=|p:&std::path::Path|p.to_string_lossy().replace("'","''");
 let script=r#"
$ErrorActionPreference = 'Stop'
$backup = '__BACKUP__'
$resultFile = '__RESULT__'
try {
  Checkpoint-Computer -Description 'NEXUS Optimizer Driver Update' -RestorePointType 'MODIFY_SETTINGS' -ErrorAction Stop
  New-Item -ItemType Directory -Force -Path $backup | Out-Null
  & pnputil.exe /export-driver * $backup | Out-String | Out-Null
  if ($LASTEXITCODE -ne 0) { throw "Eksport pakietów sterowników nie powiódł się (pnputil exit $LASTEXITCODE)." }
  $exportedInf = Get-ChildItem -Path $backup -Filter '*.inf' -Recurse
  if (-not $exportedInf -or $exportedInf.Count -eq 0) { throw 'Eksport nie zawiera plików INF; instalacja została przerwana.' }
  'ok' | Set-Content -Encoding ASCII (Join-Path $backup 'driver-export.ok')
  $session = New-Object -ComObject Microsoft.Update.Session
  $searcher = $session.CreateUpdateSearcher()
  $search = $searcher.Search("IsInstalled=0 and Type='Driver'")
  $collection = New-Object -ComObject Microsoft.Update.UpdateColl
  $titles = @()
  $skipped = @()
  for ($i=0; $i -lt $search.Updates.Count; $i++) {
    $u = $search.Updates.Item($i)
    if ($u.EulaAccepted) { [void]$collection.Add($u); $titles += $u.Title }
    else { $skipped += $u.Title }
  }
  if ($collection.Count -eq 0) {
    @{ status='no_eligible_updates'; message='Brak aktualizacji z zaakceptowaną licencją Windows Update.'; skipped=$skipped; backup=$backup } | ConvertTo-Json -Depth 5 | Set-Content -Encoding UTF8 $resultFile
    exit 0
  }
  $downloader = $session.CreateUpdateDownloader()
  $downloader.Updates = $collection
  $downloadResult = $downloader.Download()
  $ready = New-Object -ComObject Microsoft.Update.UpdateColl
  for ($i=0; $i -lt $collection.Count; $i++) {
    $u = $collection.Item($i)
    if ($u.IsDownloaded) { [void]$ready.Add($u) }
  }
  if ($ready.Count -eq 0) {
    @{ status='download_failed'; message="Nie udało się pobrać żadnej aktualizacji (kod $($downloadResult.ResultCode))."; updates=$titles; skipped=$skipped; backup=$backup } | ConvertTo-Json -Depth 5 | Set-Content -Encoding UTF8 $resultFile
    exit 1
  }
  $installer = $session.CreateUpdateInstaller()
  $installer.Updates = $ready
  $installResult = $installer.Install()
  $perUpdate = @()
  for ($i=0; $i -lt $ready.Count; $i++) {
    $perUpdate += @{ title=$ready.Item($i).Title; result=$installResult.GetUpdateResult($i).ResultCode; hresult=$installResult.GetUpdateResult($i).HResult }
  }
  $successCount = @($perUpdate | Where-Object { $_.result -in @(2,3) }).Count
  $failedCount = $perUpdate.Count - $successCount
  $finalStatus = if($installResult.ResultCode -in @(2,3) -and $failedCount -eq 0){'completed'} elseif($successCount -gt 0){'partial_failure'} else {'install_failed'}
  @{ status=$finalStatus; resultCode=$installResult.ResultCode; rebootRequired=$installResult.RebootRequired; updates=$perUpdate; skipped=$skipped; backup=$backup } | ConvertTo-Json -Depth 6 | Set-Content -Encoding UTF8 $resultFile
} catch {
  @{ status='error'; message=$_.Exception.Message; backup=$backup } | ConvertTo-Json -Depth 5 | Set-Content -Encoding UTF8 $resultFile
  exit 1
}
"#.replace("__BACKUP__",&q(&backup)).replace("__RESULT__",&q(&result));
 if let Err(e)=write_powershell_script(&script_path,&script){return format!("Nie można zapisać skryptu instalacyjnego: {e}");}
 let script_q=q(&script_path);let result_q=q(&result);
 let command=format!(r#"[Console]::OutputEncoding=[System.Text.Encoding]::UTF8; $OutputEncoding=[System.Text.Encoding]::UTF8; $script='{script_q}'; $result='{result_q}'; $p=Start-Process -FilePath 'powershell.exe' -Verb RunAs -WindowStyle Hidden -Wait -PassThru -ArgumentList ('-NoProfile -NonInteractive -ExecutionPolicy Bypass -File "'+$script+'"'); if(Test-Path -LiteralPath $result){{Get-Content -Raw -LiteralPath $result}} else {{throw ('UAC anulowane lub brak wyniku (exit '+$p.ExitCode+')')}}"#);
 let output=powershell_command().args(["-NoProfile","-NonInteractive","-ExecutionPolicy","Bypass","-Command",&command]).output();
 match output{
  Ok(o)=>{let text=String::from_utf8_lossy(&o.stdout).trim().trim_start_matches('\u{feff}').to_string();if text.is_empty(){format!("Instalator nie zwrócił raportu. Kod: {:?}. Kopie: {}",o.status.code(),backup.display())}else{format!("Raport instalacji: {text}")}},
  Err(e)=>format!("Nie udało się uruchomić instalatora: {e}")
 }
}

fn write_powershell_script(path:&std::path::Path,script:&str)->std::io::Result<()>{
 let mut bytes=vec![0xEF,0xBB,0xBF];bytes.extend_from_slice(script.as_bytes());std::fs::write(path,bytes)
}
fn previous_update_file()->std::path::PathBuf{
 let base=std::env::var_os("APPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
 base.join("NEXUS-OPTIMIZER").join("previous-update.txt")
}
fn load_previous_update()->Option<std::path::PathBuf>{
 let path=std::fs::read_to_string(previous_update_file()).ok()?;let backup=std::path::PathBuf::from(path.trim());if backup.is_file(){Some(backup)}else{None}
}
fn schedule_self_update(source:&std::path::Path)->Result<(),String>{
 if !source.is_file(){return Err("Nie znaleziono zweryfikowanego pliku aktualizacji.".into());}
 let source_size=std::fs::metadata(source).map_err(|e|format!("Nie można odczytać pobranego pliku: {e}"))?.len();
 if source_size==0{return Err("Pobrany plik aktualizacji jest pusty.".into());}
 let target=std::env::current_exe().map_err(|e|e.to_string())?;
 let stamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
 let backup=target.with_file_name(format!("nexus-optimizer.previous-{stamp}.exe"));
 let base=std::env::var_os("APPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
 let app_dir=base.join("NEXUS-OPTIMIZER");std::fs::create_dir_all(&app_dir).map_err(|e|e.to_string())?;
 let previous=previous_update_file();
 let script_path=source.parent().unwrap_or(&app_dir).join("apply-update.ps1");
 let log=app_dir.join("update-install.log");
 let q=|p:&std::path::Path|p.to_string_lossy().replace("'","''");
 let script=format!(r#"
$ErrorActionPreference = 'Stop'
$target = '{}'
$newFile = '{}'
$backup = '{}'
$previousFile = '{}'
$log = '{}'
$pidToWait = {}
while (Get-Process -Id $pidToWait -ErrorAction SilentlyContinue) {{ Start-Sleep -Milliseconds 500 }}
$originalHash = $null
try {{
  if (Test-Path -LiteralPath $previousFile) {{ Remove-Item -LiteralPath $previousFile -Force }}
  if (-not (Test-Path -LiteralPath $target)) {{ throw 'Nie znaleziono obecnego pliku programu.' }}
  $originalHash = (Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash
  Copy-Item -LiteralPath $target -Destination $backup -Force
  if (-not (Test-Path -LiteralPath $backup)) {{ throw 'Nie udało się utworzyć kopii poprzedniej wersji.' }}
  if ((Get-FileHash -LiteralPath $backup -Algorithm SHA256).Hash -ne $originalHash) {{ throw 'Weryfikacja kopii poprzedniej wersji nie powiodła się.' }}
  [System.IO.File]::WriteAllText($previousFile,$backup,[System.Text.UTF8Encoding]::new($false))
  Copy-Item -LiteralPath $newFile -Destination $target -Force
  if (-not (Test-Path -LiteralPath $target)) {{ throw 'Nowy plik EXE nie pojawił się w lokalizacji programu.' }}
  $newHash = (Get-FileHash -LiteralPath $newFile -Algorithm SHA256).Hash
  $installedHash = (Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash
  if ($installedHash -ne $newHash) {{ throw 'Suma SHA256 pliku po podmianie nie zgadza się z pobraną aktualizacją.' }}
  Add-Content -LiteralPath $log -Value ('Aktualizacja i kontrola SHA256 zakończone: ' + (Get-Date))
  Start-Process -FilePath $target
}} catch {{
  $failureMessage = $_.Exception.Message
  $rollbackVerified = $false
  $rollbackError = ''
  if ($originalHash -and (Test-Path -LiteralPath $backup)) {{
    try {{
      if ((Get-FileHash -LiteralPath $backup -Algorithm SHA256).Hash -ne $originalHash) {{ throw 'Kopia poprzedniej wersji ma niezgodną sumę SHA256.' }}
      Copy-Item -LiteralPath $backup -Destination $target -Force
      $rollbackVerified = ((Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash -eq $originalHash)
      if (-not $rollbackVerified) {{ throw 'Przywrócony plik nie przeszedł kontroli SHA256.' }}
    }} catch {{ $rollbackError = $_.Exception.Message; $rollbackVerified = $false }}
  }}
  if (-not $rollbackVerified -and $originalHash -and (Test-Path -LiteralPath $target)) {{
    try {{ $rollbackVerified = ((Get-FileHash -LiteralPath $target -Algorithm SHA256).Hash -eq $originalHash) }} catch {{}}
  }}
  if ($rollbackVerified) {{
    Add-Content -LiteralPath $log -Value ('Aktualizacja nieudana; poprzednia wersja przywrócona i zweryfikowana: ' + $failureMessage)
    try {{ Add-Type -AssemblyName System.Windows.Forms; [System.Windows.Forms.MessageBox]::Show(('Aktualizacja nie powiodła się. Poprzednia wersja została przywrócona i zweryfikowana. Szczegóły: ' + $failureMessage),'NEXUS OPTIMIZER') | Out-Null }} catch {{}}
    Start-Process -FilePath $target
  }} else {{
    if (Test-Path -LiteralPath $previousFile) {{ Remove-Item -LiteralPath $previousFile -Force }}
    Add-Content -LiteralPath $log -Value ('BŁĄD aktualizacji i brak potwierdzonego rollbacku: ' + $failureMessage + ' ' + $rollbackError)
    try {{ Add-Type -AssemblyName System.Windows.Forms; [System.Windows.Forms.MessageBox]::Show(('Aktualizacja nie powiodła się, a przywrócenia poprzedniej wersji nie można potwierdzić. Nie uruchomiono pliku EXE. Szczegóły: ' + $failureMessage + ' ' + $rollbackError),'NEXUS OPTIMIZER') | Out-Null }} catch {{}}
  }}
}}
"#,q(&target),q(source),q(&backup),q(&previous),q(&log),std::process::id());
 write_powershell_script(&script_path,&script).map_err(|e|e.to_string())?;
 let script_arg=script_path.to_string_lossy().to_string();if let Err(e)=powershell_command().args(["-NoProfile","-ExecutionPolicy","Bypass","-WindowStyle","Hidden","-File",&script_arg]).spawn(){let _=std::fs::remove_file(&previous);return Err(format!("Nie udało się uruchomić instalatora aktualizacji: {e}"));}
 Ok(())
}

fn download_verified_update(tag:&str,asset_url:&str,checksum_url:&str)->Result<std::path::PathBuf,String>{
 if !asset_url.starts_with("https://github.com/jakiszjeb/NEXUS-OPTIMIZER/releases/download/")||!checksum_url.starts_with("https://github.com/jakiszjeb/NEXUS-OPTIMIZER/releases/download/"){return Err("Nieprawidłowe źródło aktualizacji.".into());}
 let client=reqwest::blocking::Client::builder().user_agent("NEXUS-OPTIMIZER").timeout(std::time::Duration::from_secs(180)).build().map_err(|e|e.to_string())?;
 let checksum_response=client.get(checksum_url).send().map_err(|e|e.to_string())?.error_for_status().map_err(|e|e.to_string())?;if checksum_response.content_length().map(|n|n>1024*1024).unwrap_or(false){return Err("Plik sum kontrolnych jest zbyt duży.".into());}let checksum=checksum_response.text().map_err(|e|e.to_string())?;
 let expected=checksum.lines().find_map(|line|{
  let mut parts=line.split_whitespace();
  let hash=parts.next()?;let file=parts.next()?.trim_start_matches('*');
  if file=="nexus-optimizer.exe"&&hash.len()==64&&hash.chars().all(|c|c.is_ascii_hexdigit()){Some(hash.to_ascii_lowercase())}else{None}
 }).ok_or("Plik SHA256SUMS nie zawiera prawidłowej sumy EXE")?;
 let response=client.get(asset_url).send().map_err(|e|e.to_string())?.error_for_status().map_err(|e|e.to_string())?;
 if response.content_length().map(|n|n>200*1024*1024).unwrap_or(false){return Err("Plik aktualizacji przekracza limit 200 MB.".into());}
 let bytes=response.bytes().map_err(|e|e.to_string())?;
 if bytes.is_empty()||bytes.len()>200*1024*1024{return Err("Nieprawidłowy rozmiar pobranego pliku.".into());}
 let safe_tag:String=tag.chars().filter(|c|c.is_ascii_alphanumeric()||*c=='.'||*c=='-'||*c=='_').collect();
 let base=std::env::var_os("APPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
 let folder=if safe_tag.is_empty(){"latest".to_string()}else{safe_tag};let dir=base.join("NEXUS-OPTIMIZER").join("Updates").join(folder);
 std::fs::create_dir_all(&dir).map_err(|e|e.to_string())?;
 let exe=dir.join("nexus-optimizer.exe");
 std::fs::write(&exe,&bytes).map_err(|e|e.to_string())?;
 let path=exe.to_string_lossy().to_string();
 let hash=hidden_command("certutil.exe").args(["-hashfile",&path,"SHA256"]).output().map_err(|e|format!("Nie można zweryfikować SHA256 przez certutil: {e}"))?;
 if !hash.status.success(){let _=std::fs::remove_file(&exe);return Err("certutil nie mógł obliczyć SHA256.".into());}
 let actual=String::from_utf8_lossy(&hash.stdout).lines().map(|line|line.trim()).find(|line|line.len()==64&&line.chars().all(|c|c.is_ascii_hexdigit())).map(|line|line.to_ascii_lowercase()).ok_or("Nie udało się odczytać wyniku SHA256")?;
 if actual!=expected{let _=std::fs::remove_file(&exe);return Err(format!("Suma SHA256 nie pasuje. Oczekiwano {expected}, otrzymano {actual}."));}
 Ok(exe)
}

fn latest_driver_backup()->Option<std::path::PathBuf>{
 let base=std::env::var_os("APPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
 let root=base.join("NEXUS-OPTIMIZER").join("DriverBackups");
 let mut dirs=std::fs::read_dir(root).ok()?.filter_map(Result::ok).filter(|e|e.path().is_dir()&&e.path().join("install-result.json").is_file()&&e.path().join("driver-export.ok").is_file()).collect::<Vec<_>>();
 dirs.sort_by_key(|e|e.metadata().and_then(|m|m.modified()).ok());dirs.last().map(|e|e.path())
}
fn restore_driver_packages()->String{
 let Some(backup)=latest_driver_backup() else{return "Nie znaleziono eksportu pakietów sterowników.".into()};
 let q=|p:&std::path::Path|p.to_string_lossy().replace("'","''");
 let script_path=backup.join("restore-drivers.ps1");let result_path=backup.join("restore-result.txt");
 let script=format!("$ErrorActionPreference='Stop'; $backup='{}'; $result='{}'; try {{$infs=Get-ChildItem -Path $backup -Filter '*.inf' -Recurse; if(-not $infs -or $infs.Count -eq 0){{throw 'Nie znaleziono plików INF w kopii.'}}; & pnputil.exe /add-driver (Join-Path $backup '*.inf') /subdirs /install | Out-String | Out-Null; if($LASTEXITCODE -ne 0){{throw \"pnputil zakończył się kodem $LASTEXITCODE\"}}; 'OK: Przywrócono pakiety sterowników. Restart może być wymagany.' | Set-Content -Encoding UTF8 $result}} catch {{($_.Exception.Message) | Set-Content -Encoding UTF8 $result; exit 1}}",q(&backup),q(&result_path));
 if let Err(e)=write_powershell_script(&script_path,&script){return format!("Nie można zapisać skryptu przywracania: {e}");}
 let script_q=q(&script_path);let result_q=q(&result_path);
 let command=format!(r#"[Console]::OutputEncoding=[System.Text.Encoding]::UTF8; $OutputEncoding=[System.Text.Encoding]::UTF8; $script='{script_q}'; $result='{result_q}'; $p=Start-Process -FilePath 'powershell.exe' -Verb RunAs -WindowStyle Hidden -Wait -PassThru -ArgumentList ('-NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File "'+$script+'"'); if(Test-Path -LiteralPath $result){{Get-Content -Raw -LiteralPath $result}} else {{throw ('UAC anulowane lub brak wyniku (exit '+$p.ExitCode+')')}}"#);
 match powershell_command().args(["-NoProfile","-NonInteractive","-ExecutionPolicy","Bypass","-Command",&command]).output(){
  Ok(o)=>{let text=String::from_utf8_lossy(&o.stdout).trim().trim_start_matches('\u{feff}').to_string();if text.is_empty(){format!("Przywracanie nie zwróciło raportu. Kod: {:?}",o.status.code())}else{text}},
  Err(e)=>format!("Nie udało się uruchomić przywracania: {e}")
 }
}

fn driver_result_label(code:i64)->&'static str{
 match code{2=>"sukces",3=>"sukces z błędami",4=>"niepowodzenie",5=>"przerwano",1=>"w toku",0=>"nie rozpoczęto",_=>"nieznany wynik"}
}
fn driver_update_summary(v:&serde_json::Value)->String{
 let mut names=Vec::new();
 if let Some(items)=v["updates"].as_array(){for item in items{
  let title=item["title"].as_str().unwrap_or("Sterownik");
  let result=item["result"].as_i64().unwrap_or(-1);
  names.push(format!("{title} ({})",driver_result_label(result)));
 }}
 if names.is_empty(){"brak szczegółów".into()}else{names.join("; ")}
}
fn format_driver_install_result(raw:&str)->String{
 let raw=raw.strip_prefix("Raport instalacji: ").unwrap_or(raw);
 if raw.starts_with("UAC_CANCELLED_OR_NO_RESULT"){return "Instalacja została anulowana lub system nie zwrócił raportu. Żaden wynik nie został potwierdzony.".into();}
 let parsed=serde_json::from_str::<serde_json::Value>(raw);
 let Ok(v)=parsed else{return raw.to_string()};
 let status=v["status"].as_str().unwrap_or("unknown");
 let backup=v["backup"].as_str().unwrap_or("brak danych");
 let summary=driver_update_summary(&v);
 match status{
  "completed"=>{
   let code=v["resultCode"].as_i64().unwrap_or(-1);
   let reboot=v["rebootRequired"].as_bool().unwrap_or(false);
   format!("Instalacja zakończona. Kod Windows Update: {code}. Wymagany restart: {}.\nWyniki poszczególnych sterowników: {summary}.\nKopia pakietów sterowników: {backup}\n{}",if reboot{"TAK"}else{"nie"},if v["skipped"].as_array().map(|a|!a.is_empty()).unwrap_or(false){"Część aktualizacji pominięto z powodu niezaakceptowanej licencji."}else{""})
  },
  "partial_failure"=>format!("Instalacja zakończyła się częściowo: co najmniej jedna pozycja nie została poprawnie zainstalowana. Wyniki: {summary}. Zachowano eksport sterowników: {backup}. Sprawdź szczegóły i Windows Update przed ponowną próbą."),
  "no_eligible_updates"=>format!("Brak aktualizacji z zaakceptowaną licencją Windows Update. Kopia sterowników: {backup}"),
  "download_failed"=>format!("Pobieranie aktualizacji nie powiodło się: {}. Kopia: {backup}",v["message"].as_str().unwrap_or("nieznany błąd")),
  "install_failed"=>format!("Windows Update zgłosił niepowodzenie instalacji (kod {}). Wyniki pozycji: {summary}. Zachowano eksport sterowników: {backup}",v["resultCode"].as_i64().unwrap_or(-1)),
  "error"=>format!("Instalacja przerwana: {}. Kopia: {backup}",v["message"].as_str().unwrap_or("nieznany błąd")),
  _=>raw.to_string()
 }
}

fn language_file()->std::path::PathBuf{let base=std::env::var_os("APPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);base.join("NEXUS-OPTIMIZER").join("language.txt")}
fn load_language()->bool{std::fs::read_to_string(language_file()).ok().map(|s|s.trim()=="en").unwrap_or(false)}
fn save_language(english:bool)->std::io::Result<()>{let path=language_file();if let Some(parent)=path.parent(){std::fs::create_dir_all(parent)?;}std::fs::write(path,if english{"en"}else{"pl"})}

fn profile_file()->std::path::PathBuf{
 let base=std::env::var_os("APPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
 base.join("NEXUS-OPTIMIZER").join("profile.txt")
}
fn load_profile()->String{std::fs::read_to_string(profile_file()).ok().map(|s|s.trim().to_string()).filter(|s|matches!(s.as_str(),"Balanced"|"Gaming")).unwrap_or_else(||"Balanced".into())}
fn save_profile(profile:&str)->std::io::Result<()>{
 let path=profile_file();if let Some(parent)=path.parent(){std::fs::create_dir_all(parent)?;}std::fs::write(path,profile)
}

fn backup_root()->std::path::PathBuf{
 let base=std::env::var_os("APPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
 base.join("NEXUS-OPTIMIZER").join("Backups")
}
fn latest_gaming_backup()->Option<std::path::PathBuf>{
 let root=backup_root();let mut dirs=std::fs::read_dir(root).ok()?.filter_map(Result::ok).filter(|e|e.path().is_dir()&&e.file_name().to_string_lossy().starts_with("gaming-")&&e.path().join("manifest.txt").is_file()).collect::<Vec<_>>();
 dirs.sort_by_key(|e|e.metadata().ok().and_then(|m|m.modified().ok()));dirs.last().map(|e|e.path())
}
fn latest_backup()->Option<std::path::PathBuf>{
 let root=backup_root();let mut dirs=std::fs::read_dir(root).ok()?.filter_map(Result::ok).filter(|e|e.path().is_dir()&&e.path().join("manifest.txt").is_file()).collect::<Vec<_>>();
 dirs.sort_by_key(|e|e.metadata().and_then(|m|m.modified()).ok());dirs.last().map(|e|e.path())
}
fn reg_command(args:&[&str])->Result<(),String>{
 let out=hidden_command("reg.exe").args(args).output().map_err(|e|format!("Nie można uruchomić reg.exe: {e}"))?;
 if out.status.success(){Ok(())}else{Err(format!("reg.exe zakończył się błędem: {}",String::from_utf8_lossy(&out.stderr).trim()))}
}
fn registry_key_exists(key:&str)->Result<bool,String>{
 let out=hidden_command("reg.exe").args(["query",key]).output().map_err(|e|format!("Nie można sprawdzić klucza {key}: {e}"))?;
 if out.status.success(){return Ok(true);}
 let message=format!("{} {}",String::from_utf8_lossy(&out.stdout),String::from_utf8_lossy(&out.stderr)).to_lowercase();
 if out.status.code()==Some(1)&&(message.contains("unable to find")||message.contains("cannot find")||message.contains("nie można odnaleźć")||message.contains("nie znaleziono")){Ok(false)}
 else{Err(format!("Nie można bezpiecznie odczytać klucza {key}: {}",message.trim()))}
}
fn create_gaming_backup()->Result<std::path::PathBuf,String>{
 let root=backup_root();std::fs::create_dir_all(&root).map_err(|e|e.to_string())?;
 let stamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
 let dir=root.join(format!("gaming-{stamp}"));std::fs::create_dir(&dir).map_err(|e|e.to_string())?;
 let keys=[("HKCU\\Software\\Microsoft\\GameBar","GameBar.reg"),("HKCU\\System\\GameConfigStore","GameConfigStore.reg")];
 let mut manifest=String::from("NEXUS_REGISTRY_BACKUP_V1\n");
 for (key,file) in keys{
  let present=registry_key_exists(key)?;
  if present{
   let path=dir.join(file);let path_string=path.to_string_lossy().to_string();
   reg_command(&["export",key,&path_string,"/y"])?;
   if !path.exists()||std::fs::metadata(&path).map(|m|m.len()).unwrap_or(0)<20{return Err(format!("Nie udało się zweryfikować kopii {key}"));}
   manifest.push_str(&format!("EXISTS|{key}|{file}\n"));
  }else{manifest.push_str(&format!("ABSENT|{key}|-\n"));}
 }
 std::fs::write(dir.join("manifest.txt"),manifest).map_err(|e|e.to_string())?;
 Ok(dir)
}
fn backup_manifest_entry_allowed(kind:&str,key:&str,file:&str)->bool{
 matches!((kind,key,file),
  ("EXISTS","HKCU\\Software\\Microsoft\\GameBar","GameBar.reg")|
  ("EXISTS","HKCU\\System\\GameConfigStore","GameConfigStore.reg")|
  ("EXISTS","HKCU\\Control Panel\\Mouse","Mouse.reg")|
  ("EXISTS","HKCU\\Control Panel\\Desktop","Desktop.reg")|
  ("ABSENT","HKCU\\Software\\Microsoft\\GameBar","-")|
  ("ABSENT","HKCU\\System\\GameConfigStore","-"))
}
fn restore_backup(dir:&std::path::Path)->Result<(),String>{
 let manifest=std::fs::read_to_string(dir.join("manifest.txt")).map_err(|e|format!("Brak manifestu kopii: {e}"))?;
 let mut lines=manifest.lines();
 if lines.next()!=Some("NEXUS_REGISTRY_BACKUP_V1"){return Err("Nieznany format kopii zapasowej".into());}
 let root=dir.canonicalize().map_err(|e|format!("Nie można zweryfikować katalogu kopii: {e}"))?;
 let mut restored=0usize;
 for line in lines{
  if line.trim().is_empty(){continue;}
  let p=line.split('|').collect::<Vec<_>>();
  if p.len()!=3||!backup_manifest_entry_allowed(p[0],p[1],p[2]){return Err("Odrzucono nieprawidłowy lub nieobsługiwany wpis manifestu kopii.".into());}
  match p[0]{
   "EXISTS"=>{
    let path=dir.join(p[2]).canonicalize().map_err(|e|format!("Brak lub nieprawidłowy plik kopii {}: {e}",p[2]))?;
    if !path.starts_with(&root){return Err("Plik kopii wskazuje poza katalog NEXUS.".into());}
    let metadata=std::fs::metadata(&path).map_err(|e|e.to_string())?;
    if !metadata.is_file()||metadata.len()<20{return Err(format!("Plik kopii {} jest pusty lub nieprawidłowy.",p[2]));}
    if registry_key_exists(p[1])?{reg_command(&["delete",p[1],"/f"])?;}
    let path_string=path.to_string_lossy().to_string();
    reg_command(&["import",&path_string])?;
    if !registry_key_exists(p[1])?{return Err(format!("Weryfikacja przywrócenia nie powiodła się dla {}",p[1]));}
   },
   "ABSENT"=>{
    if registry_key_exists(p[1])?{reg_command(&["delete",p[1],"/f"])?;}
    if registry_key_exists(p[1])?{return Err(format!("Klucz {} nadal istnieje po przywracaniu",p[1]));}
   },
   _=>return Err("Nieprawidłowy wpis w manifeście kopii".into())
  }
  restored+=1;
 }
 if restored==0{return Err("Manifest kopii nie zawiera żadnych wpisów do przywrócenia.".into());}
 Ok(())
}
fn list_user_startup()->Result<Vec<(String,String,String,String)>,String>{
 let script=r#"$ErrorActionPreference='Stop'; $paths=@('HKCU:\Software\Microsoft\Windows\CurrentVersion\Run','HKCU:\Software\Microsoft\Windows\CurrentVersion\RunOnce'); $out=@(); foreach($p in $paths){if(Test-Path -LiteralPath $p){$k=Get-Item -LiteralPath $p; foreach($n in $k.GetValueNames()){if($n){$kind=$k.GetValueKind($n).ToString();$value=[string]$k.GetValue($n,$null,[Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames);$out+= [pscustomobject]@{name=$n;path=$p;kind=$kind;command=$value}}}}}; ConvertTo-Json -InputObject @($out) -Compress"#;
 let o=hidden_command("powershell.exe").args(["-NoProfile","-NonInteractive","-Command",script]).output().map_err(|e|e.to_string())?;
 if !o.status.success(){return Err(String::from_utf8_lossy(&o.stderr).to_string());}
 let raw=String::from_utf8_lossy(&o.stdout);if raw.trim().is_empty(){return Ok(vec![]);}
 let v:serde_json::Value=serde_json::from_str(raw.trim()).map_err(|e|e.to_string())?;let a=v.as_array().ok_or("Nieprawidłowa lista autostartu")?;
 Ok(a.iter().filter_map(|x|{let g=|k:&str|x[k].as_str().unwrap_or("").to_string();let n=g("name");let p=g("path");let t=g("kind");let c=g("command");if !n.is_empty()&&!c.is_empty()&&matches!(t.as_str(),"String"|"ExpandString"){Some((n,p,t,c))}else{None}}).collect())
}
fn disable_startup(entries:&[(String,String,String,String)],selected:&[bool])->Result<std::path::PathBuf,String>{
 let chosen=entries.iter().zip(selected).filter(|(_,b)|**b).map(|(e,_)|e.clone()).collect::<Vec<_>>();if chosen.is_empty(){return Err("Nie zaznaczono wpisów".into());}
 let root=backup_root();std::fs::create_dir_all(&root).map_err(|e|e.to_string())?;let dir=root.join(format!("startup-{}",std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()));std::fs::create_dir(&dir).map_err(|e|e.to_string())?;
 let data=serde_json::to_vec_pretty(&chosen).map_err(|e|e.to_string())?;std::fs::write(dir.join("startup.json"),data).map_err(|e|e.to_string())?;
 for (name,path,_,_) in chosen{let key=path.replace("HKCU:\\","HKCU\\");let o=hidden_command("reg.exe").args(["delete",&key,"/v",&name,"/f"]).output().map_err(|e|e.to_string())?;if !o.status.success(){let _=restore_startup(&dir);return Err(format!("Nie udało się wyłączyć {name}: {}",String::from_utf8_lossy(&o.stderr)));}let v=hidden_command("reg.exe").args(["query",&key,"/v",&name]).output().map_err(|e|e.to_string())?;if v.status.success(){let _=restore_startup(&dir);return Err(format!("Nie potwierdzono wyłączenia {name}"));}}
 Ok(dir)
}
fn startup_path_allowed(path:&str)->bool{
 matches!(path,"HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Run"|"HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce")
}
fn restore_startup(dir:&std::path::Path)->Result<(),String>{
 let b=std::fs::read(dir.join("startup.json")).map_err(|e|e.to_string())?;let entries:Vec<(String,String,String,String)>=serde_json::from_slice(&b).map_err(|e|e.to_string())?;
 for (name,path,kind,value) in entries{if !startup_path_allowed(&path){return Err(format!("Odrzucono niezatwierdzoną ścieżkę autostartu: {path}"));}if name.trim().is_empty(){return Err("Nazwa wpisu autostartu jest pusta".into());}let key=path.replace("HKCU:\\","HKCU\\");let typ=match kind.as_str(){"String"=>"REG_SZ","ExpandString"=>"REG_EXPAND_SZ",_=>return Err("Nieobsługiwany typ wpisu".into())};let o=hidden_command("reg.exe").args(["add",&key,"/v",&name,"/t",typ,"/d",&value,"/f"]).output().map_err(|e|e.to_string())?;if !o.status.success(){return Err(format!("Nie udało się przywrócić {name}"));}verify_startup_entry(&name,&path,&kind,&value)?;}
 Ok(())
}
fn verify_startup_entry(name:&str,path:&str,kind:&str,value:&str)->Result<(),String>{
 let subkey=path.strip_prefix("HKCU:\\").ok_or("Nieobsługiwana ścieżka wpisu autostartu")?;
 let quote=|v:&str|format!("'{}'",v.replace("'","''"));
 let script=format!(r#"$ErrorActionPreference='Stop'; $k=[Microsoft.Win32.Registry]::CurrentUser.OpenSubKey({}); if($null -eq $k){{throw 'Nie znaleziono klucza autostartu'}}; try {{ $n={}; if(-not ($k.GetValueNames() -contains $n)){{throw 'Nie znaleziono przywróconej wartości'}}; $actualKind=$k.GetValueKind($n).ToString(); $actual=[string]$k.GetValue($n,$null,[Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames); if($actualKind -cne {} -or $actual -cne {}){{throw 'Typ lub dane przywróconej wartości różnią się od kopii'}}; 'NEXUS_VERIFY_OK' }} finally {{$k.Dispose()}}"#,
  quote(subkey),quote(name),quote(kind),quote(value));
 let out=powershell_command().args(["-NoProfile","-NonInteractive","-Command",&script]).output().map_err(|e|format!("Nie można zweryfikować wpisu {name}: {e}"))?;
 let stdout=String::from_utf8_lossy(&out.stdout);
 if out.status.success()&&stdout.trim()=="NEXUS_VERIFY_OK"{Ok(())}else{Err(format!("Nie potwierdzono dokładnego przywrócenia wpisu {name}: {}",String::from_utf8_lossy(&out.stderr).trim()))}
}
fn restore_latest_startup()->Result<std::path::PathBuf,String>{
 let root=backup_root();let mut d=std::fs::read_dir(root).map_err(|e|e.to_string())?.filter_map(Result::ok).filter(|e|e.file_name().to_string_lossy().starts_with("startup-")&&e.path().join("startup.json").is_file()).collect::<Vec<_>>();d.sort_by_key(|e|e.metadata().and_then(|m|m.modified()).ok());let p=d.last().ok_or("Brak kopii autostartu")?.path();restore_startup(&p)?;Ok(p)
}
fn create_system_restore_point()->Result<String,String>{
 let base=std::env::var_os("APPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
 let stamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
 let dir=base.join("NEXUS-OPTIMIZER").join("RestorePoints").join(format!("restore-{stamp}"));
 std::fs::create_dir_all(&dir).map_err(|e|format!("Nie można utworzyć katalogu wyniku: {e}"))?;
 let script_path=dir.join("create-restore-point.ps1");let result_path=dir.join("result.json");
 let q=|p:&std::path::Path|p.to_string_lossy().replace("'","''");
 let script_q=q(&script_path);let result_q=q(&result_path);
 let script=format!(r#"$ErrorActionPreference='Stop'
$result='{}'
try {{
 $before=@(Get-ComputerRestorePoint -ErrorAction SilentlyContinue | ForEach-Object {{$_.SequenceNumber}})
 Checkpoint-Computer -Description 'NEXUS Optimizer' -RestorePointType 'MODIFY_SETTINGS' -ErrorAction Stop | Out-Null
 $point=Get-ComputerRestorePoint -ErrorAction Stop | Sort-Object SequenceNumber -Descending | Select-Object -First 1
 if(-not $point -or $before -contains $point.SequenceNumber){{throw 'Windows nie potwierdził utworzenia nowego punktu przywracania.'}}
 [pscustomobject]@{{status='ok';sequence=[string]$point.SequenceNumber;description=[string]$point.Description;created=[string]$point.CreationTime}} | ConvertTo-Json -Compress | Set-Content -Encoding UTF8 $result
}} catch {{
 [pscustomobject]@{{status='error';message=$_.Exception.Message}} | ConvertTo-Json -Compress | Set-Content -Encoding UTF8 $result
 exit 1
}}"#,q(&result_path));
 write_powershell_script(&script_path,&script).map_err(|e|format!("Nie można zapisać skryptu: {e}"))?;
 let command=format!(r#"[Console]::OutputEncoding=[System.Text.Encoding]::UTF8; $OutputEncoding=[System.Text.Encoding]::UTF8; $script='{script_q}'; $result='{result_q}'; $p=Start-Process -FilePath 'powershell.exe' -Verb RunAs -WindowStyle Hidden -Wait -PassThru -ArgumentList ('-NoProfile -NonInteractive -ExecutionPolicy Bypass -File "'+$script+'"'); if(Test-Path -LiteralPath $result){{Get-Content -Raw -LiteralPath $result}} else {{throw ('UAC anulowane lub brak wyniku (exit '+$p.ExitCode+')')}}"#);
 let out=powershell_command().args(["-NoProfile","-NonInteractive","-ExecutionPolicy","Bypass","-Command",&command]).output().map_err(|e|format!("Nie można uruchomić żądania UAC: {e}"))?;
 if !out.status.success(){return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());}
 let raw=String::from_utf8_lossy(&out.stdout);
 let value:serde_json::Value=serde_json::from_str(raw.trim()).map_err(|e|format!("Nieprawidłowy wynik tworzenia punktu: {e}; {raw}"))?;
 if value["status"].as_str()!=Some("ok"){return Err(value["message"].as_str().unwrap_or("Windows nie potwierdził punktu przywracania.").to_string());}
 let sequence=value["sequence"].as_str().unwrap_or("?");
 let description=value["description"].as_str().unwrap_or("NEXUS Optimizer");
 let created=value["created"].as_str().unwrap_or("czas niedostępny");
 Ok(format!("{description}; numer {sequence}; {created}"))
}

fn catalog_auto_description(title:&str)->&'static str{match title{
 "Punkt przywracania przed większymi zmianami"|"Utwórz punkt przywracania przed aktualizacją"=>"Tworzy punkt przywracania Windows po potwierdzeniu UAC. Wymaga aktywnej Ochrony systemu; Windows może ograniczać częstotliwość tworzenia punktów. To nie jest pełna kopia obrazu dysku.",
 "Włącz Windows Game Mode"=>"Włącza Game Mode dla bieżącego konta Windows i wyłącza Game DVR. NEXUS zapisuje kopię kluczy rejestru, stosuje zmiany i sprawdza każdą wartość. Nie gwarantuje wzrostu FPS.",
 "Oczyść pliki tymczasowe narzędziem Windows"=>"Usuwa z głównego folderu TEMP użytkownika pliki starsze niż 7 dni (pliki używane są pomijane) i czyści pamięć DNS. Usuniętych plików TEMP nie można odzyskać z kopii NEXUS.",
 "Zaktualizuj definicje Defendera"=>"Uruchamia aktualizację sygnatur Microsoft Defender i sprawdza, czy Windows raportuje wersję definicji. Nie wyłącza ochrony ani nie zmienia ustawień zabezpieczeń.",
 _=>"Uruchamia przypisaną do tej pozycji akcję. Przed zastosowaniem przeczytaj komunikat potwierdzenia, zakres zmiany i informację o kopii zapasowej."
}}
fn catalog_manual_steps(title:&str,category:&str)->Vec<&'static str>{match title{
 "Ustaw natywną rozdzielczość monitora"=>vec!["Kliknij prawym przyciskiem pulpit i wybierz Ustawienia ekranu.","W Rozdzielczość ekranu wybierz wartość oznaczoną jako zalecana.","Zatwierdź i sprawdź, czy obraz jest prawidłowy."],
 "Sprawdź aktualne odświeżanie monitora"=>vec!["Otwórz Ustawienia → System → Ekran.","Wejdź w Ekran zaawansowany.","Wybierz monitor i sprawdź częstotliwość; ustaw najwyższą stabilną wartość obsługiwaną przez ekran."],
 "Wyłącz autostart niepotrzebnych aplikacji"|"Usuń zbędne aplikacje z autostartu"=>vec!["Naciśnij Ctrl + Shift + Esc, aby otworzyć Menedżer zadań.","Otwórz Aplikacje autostartu.","Wyłączaj tylko rozpoznane programy, których nie potrzebujesz po starcie."],
 "Ustaw właściwy mikrofon wejściowy"|"Ustaw poziom mikrofonu"=>vec!["Otwórz Ustawienia → System → Dźwięk.","W sekcji Wejście wybierz właściwy mikrofon.","Sprawdź poziom wejścia i wykonaj test mikrofonu."],
 "Zaktualizuj sterownik audio"=>vec!["Otwórz Menedżer urządzeń.","Rozwiń Kontrolery dźwięku, wideo i gier.","Sterownik pobierz przez Windows Update albo oficjalną stronę producenta."],
 "Włącz Windows Game Mode"=>vec!["Otwórz Ustawienia → Granie → Tryb gry.","Sprawdź, czy Tryb gry jest włączony.","Uruchom grę i porównaj płynność w tych samych warunkach."],
 "Sprawdź integralność plików systemowych"=>vec!["Otwórz Terminal lub Wiersz polecenia jako administrator.","Uruchom sfc /verifyonly, aby wykonać kontrolę bez naprawiania plików.","Przeczytaj podsumowanie; naprawę uruchamiaj osobno po wykonaniu kopii ważnych danych."],
 "Punkt przywracania przed większymi zmianami"=>vec!["Wyszukaj w menu Start: Utwórz punkt przywracania.","Wybierz dysk systemowy i sprawdź, czy Ochrona systemu jest włączona.","Kliknij Utwórz, wpisz opis punktu i poczekaj na potwierdzenie."],
 _=>match category{
 "Windows i system"=>vec!["Otwórz Ustawienia Windows (Win + I) i przejdź do sekcji związanej z tą pozycją.","Odszukaj opcję po nazwie i sprawdź jej obecny stan.","Zmień ją tylko wtedy, gdy rozumiesz skutek; zatwierdź i sprawdź działanie systemu."],
 "Gaming i opóźnienia"=>vec!["Otwórz ustawienia konkretnej gry lub Ustawienia Windows → Granie.","Znajdź opcję odpowiadającą nazwie tej pozycji.","Zmieniaj jedną rzecz naraz i porównaj FPS oraz frametime w tej samej scenie."],
 "Grafika i GPU"=>vec!["Otwórz Panel sterowania NVIDIA lub oprogramowanie producenta GPU.","Wybierz ustawienia globalne albo profil konkretnej gry.","Zmieniaj tylko opcje obsługiwane przez kartę i monitor, a następnie przetestuj grę."],
 "CPU i procesor"|"Zasilanie i temperatury"=>vec!["Sprawdź temperatury i taktowanie podczas obciążenia.","Użyj ustawień Windows lub oficjalnego programu producenta sprzętu.","Nie zmieniaj napięć, limitów mocy ani BIOS/OC bez znajomości skutków."],
 "RAM i pamięć"=>vec!["Otwórz Menedżer zadań → Wydajność → Pamięć.","Sprawdź użycie pamięci i procesy zużywające najwięcej RAM.","Nie wyłączaj pliku stronicowania ani nie używaj programów typu RAM cleaner."],
 "Dyski i pliki"=>vec!["Otwórz Ustawienia → System → Pamięć lub Ten komputer.","Sprawdź wolne miejsce i stan dysku przed usuwaniem plików.","Usuwaj tylko pliki, które rozpoznajesz; nie kasuj ręcznie folderów Windows."],
 "Sieć i ping"=>vec!["Otwórz Ustawienia → Sieć i Internet.","Sprawdź stan połączenia, typ połączenia i jakość sygnału.","Jeśli możesz, porównaj Wi-Fi z Ethernetem; nie zmieniaj losowo DNS ani ustawień routera."],
 "Sterowniki"=>vec!["Otwórz Menedżer urządzeń i znajdź odpowiednie urządzenie.","Właściwości → Sterownik: sprawdź producenta, wersję i datę.","Aktualizację pobierz przez Windows Update albo oficjalną stronę producenta urządzenia."],
 "Bezpieczeństwo"|"Prywatność"=>vec!["Otwórz Zabezpieczenia Windows lub Ustawienia → Prywatność i zabezpieczenia.","Znajdź wskazaną opcję i sprawdź, które aplikacje z niej korzystają.","Nie wyłączaj Defendera, zapory ani SmartScreen dla wydajności."],
 "Monitor i obraz"=>vec!["Otwórz Ustawienia → System → Ekran.","Wybierz właściwy monitor i przejdź do ustawień zaawansowanych lub kolorów.","Wybieraj tylko tryby obsługiwane przez monitor i kabel; po zmianie sprawdź obraz."],
 "Audio"=>vec!["Otwórz Ustawienia → System → Dźwięk.","Wybierz urządzenie wejściowe lub wyjściowe, którego dotyczy pozycja.","Wykonaj test dźwięku/mikrofonu i przywróć poprzednią opcję, jeśli pojawią się problemy."],
 "Aplikacje i autostart"=>vec!["Otwórz Menedżer zadań lub Ustawienia → Aplikacje.","Znajdź wskazaną aplikację i sprawdź jej wydawcę oraz przeznaczenie.","Wyłączaj lub usuwaj tylko rozpoznane programy, których nie potrzebujesz."],
 _=>vec!["Otwórz narzędzie Windows lub panel producenta związany z tą pozycją.","Odszukaj ustawienie po nazwie i sprawdź jego obecny stan.","Wprowadź tylko świadomą zmianę, zapisz poprzednią wartość i sprawdź efekt."]
}}}

fn catalog_action(title:&str)->Option<&'static str>{match title{
 "Punkt przywracania przed większymi zmianami"=>Some("Utwórz punkt przywracania"),
 "Utwórz punkt przywracania przed aktualizacją"=>Some("Utwórz punkt przywracania"),
 "Włącz Windows Game Mode"=>Some("Włącz Gaming Mode"),
 "Oczyść pliki tymczasowe narzędziem Windows"=>Some("Zwolnij miejsce na dysku"),
 "Zaktualizuj definicje Defendera"=>Some("Zaktualizuj definicje Defendera"),
 "Sprawdź integralność plików systemowych"=>Some("DIAG: Sprawdź integralność plików systemowych"),
 "Sprawdź stan zdrowia dysków (Windows)"=>Some("DIAG: Sprawdź stan zdrowia dysków (Windows)"),
 "Sprawdź TRIM dla SSD"=>Some("DIAG: Sprawdź TRIM dla SSD"),
 "Zweryfikuj system plików"=>Some("DIAG: Zweryfikuj system plików"),
 "Sprawdź opóźnienia do routera"=>Some("DIAG: Sprawdź opóźnienia do routera"),
 "Sprawdź utratę pakietów"=>Some("DIAG: Sprawdź utratę pakietów"),
 "Zweryfikuj DNS"=>Some("DIAG: Zweryfikuj DNS"),
 "Sprawdź ochronę w czasie rzeczywistym Defendera"=>Some("DIAG: Sprawdź ochronę w czasie rzeczywistym Defendera"),
 "Sprawdź stan zapory Windows"=>Some("DIAG: Sprawdź stan zapory Windows"),
 "Sprawdź błędy urządzeń w Menedżerze urządzeń"=>Some("DIAG: Sprawdź błędy urządzeń w Menedżerze urządzeń"),
 "Sprawdź magazyn składników Windows (DISM)"=>Some("DIAG: Sprawdź magazyn składników Windows (DISM)"),
 "Przejrzyj błędy dziennika System (24 h)"=>Some("DIAG: Przejrzyj błędy dziennika System (24 h)"),
 "Przejrzyj błędy dziennika Aplikacja (24 h)"=>Some("DIAG: Przejrzyj błędy dziennika Aplikacja (24 h)"),
 "Sprawdź zdarzenia awarii systemu (BugCheck)"=>Some("DIAG: Sprawdź zdarzenia awarii systemu (BugCheck)"),
 "Sprawdź usługi Windows Update i BITS"=>Some("DIAG: Sprawdź usługi Windows Update i BITS"),
 "Sprawdź oczekujący restart Windows"=>Some("DIAG: Sprawdź oczekujący restart Windows"),
 "Zrób inwentaryzację autostartu"=>Some("DIAG: Zrób inwentaryzację autostartu"),
 "Sprawdź procesy z największym użyciem CPU"=>Some("DIAG: Sprawdź procesy z największym użyciem CPU"),
 "Sprawdź procesy z największym użyciem RAM"=>Some("DIAG: Sprawdź procesy z największym użyciem RAM"),
 "Sprawdź konfigurację IP i DNS kart sieciowych"=>Some("DIAG: Sprawdź konfigurację IP i DNS kart sieciowych"),
 "Sprawdź tablicę routingu sieci"=>Some("DIAG: Sprawdź tablicę routingu sieci"),
 "Sprawdź konfigurację proxy Windows"=>Some("DIAG: Sprawdź konfigurację proxy Windows"),
 "Sprawdź dostępne punkty przywracania"=>Some("DIAG: Sprawdź dostępne punkty przywracania"),
 "Sprawdź konfigurację pliku stronicowania"=>Some("DIAG: Sprawdź konfigurację pliku stronicowania"),
 "Sprawdź status szyfrowania BitLocker"=>Some("DIAG: Sprawdź status szyfrowania BitLocker"),
 "Sprawdź rozdzielczość i odświeżanie ekranów"=>Some("DIAG: Sprawdź rozdzielczość i odświeżanie ekranów"),
 "Sprawdź urządzenia audio"=>Some("DIAG: Sprawdź urządzenia audio"),
 "Sprawdź sterowniki bez podpisu cyfrowego"=>Some("DIAG: Sprawdź sterowniki bez podpisu cyfrowego"),
 "Sprawdź automatyczne usługi zatrzymane"=>Some("DIAG: Sprawdź automatyczne usługi zatrzymane"),
 "Sprawdź wolne miejsce na woluminach"=>Some("DIAG: Sprawdź wolne miejsce na woluminach"),
 "Sprawdź aktualizacje Windows"=>Some("DIAG: Sprawdź aktualizacje Windows"),
 "Przejrzyj aplikacje z uprawnieniami startowymi"=>Some("DIAG: Przejrzyj aplikacje z uprawnieniami startowymi"),
 "Przejrzyj dziennik błędów systemu"=>Some("DIAG: Przejrzyj dziennik błędów systemu"),
 "Sprawdź stan usług Windows"=>Some("DIAG: Sprawdź stan usług Windows"),
 "Zweryfikuj ustawienia powiadomień"=>Some("DIAG: Zweryfikuj ustawienia powiadomień"),
 "Przejrzyj funkcje opcjonalne Windows"=>Some("DIAG: Przejrzyj funkcje opcjonalne Windows"),
 "Sprawdź ustawienia Game DVR"=>Some("DIAG: Sprawdź ustawienia Game DVR"),
 "Sprawdź nakładki aplikacji"=>Some("DIAG: Sprawdź nakładki aplikacji"),
 "Sprawdź preferowany procesor graficzny aplikacji"=>Some("DIAG: Sprawdź preferowany procesor graficzny aplikacji"),
 "Zweryfikuj wykorzystanie GPU"=>Some("DIAG: Zweryfikuj wykorzystanie GPU"),
 "Zweryfikuj taktowanie pod obciążeniem"=>Some("DIAG: Zweryfikuj taktowanie pod obciążeniem"),
 "Przejrzyj procesy obciążające CPU"=>Some("DIAG: Przejrzyj procesy obciążające CPU"),
 "Zweryfikuj plan zasilania"=>Some("DIAG: Zweryfikuj plan zasilania"),
 "Sprawdź obciążenie poszczególnych rdzeni"=>Some("DIAG: Sprawdź obciążenie poszczególnych rdzeni"),
 "Przejrzyj aplikacje obciążające CPU w tle"=>Some("DIAG: Przejrzyj aplikacje obciążające CPU w tle"),
 "Sprawdź wykorzystanie RAM"=>Some("DIAG: Sprawdź wykorzystanie RAM"),
 "Zidentyfikuj procesy zużywające pamięć"=>Some("DIAG: Zidentyfikuj procesy zużywające pamięć"),
 "Sprawdź plik stronicowania"=>Some("DIAG: Sprawdź plik stronicowania"),
 "Sprawdź błędy pamięci w Podglądzie zdarzeń"=>Some("DIAG: Sprawdź błędy pamięci w Podglądzie zdarzeń"),
 "Sprawdź zapas wolnej pamięci"=>Some("DIAG: Sprawdź zapas wolnej pamięci"),
 "Sprawdź wolne miejsce na SSD"=>Some("DIAG: Sprawdź wolne miejsce na SSD"),
 "Przejrzyj folder Pobrane"=>Some("DIAG: Przejrzyj folder Pobrane"),
 "Znajdź duże pliki użytkownika"=>Some("DIAG: Znajdź duże pliki użytkownika"),
 "Sprawdź jakość połączenia przewodowego"=>Some("DIAG: Sprawdź jakość połączenia przewodowego"),
 "Zweryfikuj siłę sygnału Wi-Fi"=>Some("DIAG: Zweryfikuj siłę sygnału Wi-Fi"),
 "Sprawdź zajętość kanałów Wi-Fi"=>Some("DIAG: Sprawdź zajętość kanałów Wi-Fi"),
 "Sprawdź obciążenie sieci przez aplikacje"=>Some("DIAG: Sprawdź obciążenie sieci przez aplikacje"),
 "Zweryfikuj datę sterownika chipsetu"=>Some("DIAG: Zweryfikuj datę sterownika chipsetu"),
 "Sprawdź sterownik audio"=>Some("DIAG: Sprawdź sterownik audio"),
 "Sprawdź sterownik LAN i Wi-Fi"=>Some("DIAG: Sprawdź sterownik LAN i Wi-Fi"),
 "Zweryfikuj sterownik kontrolera pamięci"=>Some("DIAG: Zweryfikuj sterownik kontrolera pamięci"),
 "Sprawdź podpis cyfrowy sterownika"=>Some("DIAG: Sprawdź podpis cyfrowy sterownika"),
 "Sprawdź stan SmartScreen"=>Some("DIAG: Sprawdź stan SmartScreen"),
 "Przejrzyj aplikacje uruchamiane przy starcie"=>Some("DIAG: Przejrzyj aplikacje uruchamiane przy starcie"),
 "Sprawdź szyfrowanie urządzenia"=>Some("DIAG: Sprawdź szyfrowanie urządzenia"),
 "Zweryfikuj kopie zapasowe"=>Some("DIAG: Zweryfikuj kopie zapasowe"),
 "Sprawdź historię ochrony Windows"=>Some("DIAG: Sprawdź historię ochrony Windows"),
 "Przejrzyj uprawnienia lokalizacji aplikacji"=>Some("DIAG: Przejrzyj uprawnienia lokalizacji aplikacji"),
 "Przejrzyj uprawnienia mikrofonu"=>Some("DIAG: Przejrzyj uprawnienia mikrofonu"),
 "Przejrzyj uprawnienia kamery"=>Some("DIAG: Przejrzyj uprawnienia kamery"),
 "Sprawdź uprawnienia aplikacji działających w tle"=>Some("DIAG: Sprawdź uprawnienia aplikacji działających w tle"),
 "Przejrzyj dane diagnostyczne Windows"=>Some("DIAG: Przejrzyj dane diagnostyczne Windows"),
 "Sprawdź synchronizację ustawień"=>Some("DIAG: Sprawdź synchronizację ustawień"),
 "Sprawdź aktualne odświeżanie monitora"=>Some("DIAG: Sprawdź aktualne odświeżanie monitora"),
 "Sprawdź dostępne urządzenia audio"=>Some("DIAG: Sprawdź dostępne urządzenia audio"),
 "Sprawdź opóźnienie audio Bluetooth"=>Some("DIAG: Sprawdź opóźnienie audio Bluetooth"),
 "Zweryfikuj domyślne urządzenie komunikacyjne"=>Some("DIAG: Zweryfikuj domyślne urządzenie komunikacyjne"),
 "Przejrzyj zainstalowane programy"=>Some("DIAG: Przejrzyj zainstalowane programy"),
 "Sprawdź konflikty aplikacji startowych"=>Some("DIAG: Sprawdź konflikty aplikacji startowych"),
 "Sprawdź logi awarii aplikacji"=>Some("DIAG: Sprawdź logi awarii aplikacji"),
 _=>None
}}

fn run_catalog_diagnostic(name:&str)->Result<String,String>{
 let script=match name{
  "DIAG: Sprawdź integralność plików systemowych"=>"sfc.exe /verifyonly; 'Kod SFC: '+$LASTEXITCODE",
  "DIAG: Sprawdź stan zdrowia dysków (Windows)"=>"try { $d=Get-PhysicalDisk -ErrorAction Stop; if(-not $d){'Windows nie udostępnia statusu nośników'} else {$d | Select-Object FriendlyName,MediaType,HealthStatus,OperationalStatus,Size | Format-Table -AutoSize | Out-String} } catch { 'Status zdrowia nośników niedostępny: '+$_.Exception.Message }",
  "DIAG: Sprawdź TRIM dla SSD"=>"fsutil.exe behavior query DisableDeleteNotify; 'Kod fsutil: '+$LASTEXITCODE",
  "DIAG: Zweryfikuj system plików"=>"$drive=$env:SystemDrive; chkdsk.exe $drive /scan; 'Kod CHKDSK: '+$LASTEXITCODE",
  "DIAG: Sprawdź opóźnienia do routera"=>"$g=(Get-CimInstance Win32_NetworkAdapterConfiguration -Filter 'IPEnabled=True' | Where-Object {$_.DefaultIPGateway} | Select-Object -First 1 -ExpandProperty DefaultIPGateway | Select-Object -First 1); if(-not $g){'Nie wykryto bramy domyślnej'} else {$r=Test-Connection -ComputerName $g -Count 4 -ErrorAction SilentlyContinue; 'Brama: '+$g+'; odpowiedzi: '+@($r).Count+'/4'; if($r){'Średni ping: '+[math]::Round((($r|Measure-Object ResponseTime -Average).Average),1)+' ms'}}",
  "DIAG: Sprawdź utratę pakietów"=>"$r=Test-Connection -ComputerName '1.1.1.1' -Count 5 -ErrorAction SilentlyContinue; 'Cel testu: 1.1.1.1; odpowiedzi: '+@($r).Count+'/5; utrata: '+(100-(20*@($r).Count))+'%; średni ping: '+$(if($r){[math]::Round((($r|Measure-Object ResponseTime -Average).Average),1)}else{'brak'})+' ms",
  "DIAG: Zweryfikuj DNS"=>"try {$r=Resolve-DnsName -Name 'www.microsoft.com' -Type A -ErrorAction Stop; 'DNS działa; rekordy A: '+(($r|Where-Object Type -eq 'A'|Select-Object -ExpandProperty IPAddress)-join ', ')} catch {'Błąd DNS: '+$_.Exception.Message; exit 2}",
  "DIAG: Sprawdź ochronę w czasie rzeczywistym Defendera"=>"try {$s=Get-MpComputerStatus -ErrorAction Stop; 'Antywirus: '+$s.AntivirusEnabled+'; ochrona w czasie rzeczywistym: '+$s.RealTimeProtectionEnabled+'; sygnatury: '+$s.AntivirusSignatureVersion} catch {'Status Defendera niedostępny: '+$_.Exception.Message; exit 2}",
  "DIAG: Sprawdź stan zapory Windows"=>"try {Get-NetFirewallProfile -ErrorAction Stop | Select-Object Name,Enabled,DefaultInboundAction,DefaultOutboundAction | Format-Table -AutoSize | Out-String} catch {'Nie można odczytać profili zapory: '+$_.Exception.Message; exit 2}",
  "DIAG: Sprawdź błędy urządzeń w Menedżerze urządzeń"=>"$d=Get-CimInstance Win32_PnPEntity -ErrorAction Stop | Where-Object {$_.ConfigManagerErrorCode -ne 0}; if($d){$d | Select-Object Name,ConfigManagerErrorCode,PNPDeviceID | Format-Table -AutoSize | Out-String} else {'Nie wykryto urządzeń zgłaszających błędy'}",
  "DIAG: Sprawdź magazyn składników Windows (DISM)"=>r#"dism.exe /Online /Cleanup-Image /ScanHealth; 'Kod DISM: '+$LASTEXITCODE"#,
  "DIAG: Przejrzyj błędy dziennika System (24 h)"=>r#"$since=(Get-Date).AddHours(-24); $e=Get-WinEvent -FilterHashtable @{LogName='System';Level=1,2;StartTime=$since} -MaxEvents 30 -ErrorAction SilentlyContinue; if($e){$e|Select-Object TimeCreated,Id,ProviderName,LevelDisplayName,Message|Format-List|Out-String}else{'Brak błędów krytycznych lub Error w dzienniku System z ostatnich 24 h'}"#,
  "DIAG: Przejrzyj błędy dziennika Aplikacja (24 h)"=>r#"$since=(Get-Date).AddHours(-24); $e=Get-WinEvent -FilterHashtable @{LogName='Application';Level=1,2;StartTime=$since} -MaxEvents 30 -ErrorAction SilentlyContinue; if($e){$e|Select-Object TimeCreated,Id,ProviderName,LevelDisplayName,Message|Format-List|Out-String}else{'Brak błędów krytycznych lub Error w dzienniku Application z ostatnich 24 h'}"#,
  "DIAG: Sprawdź zdarzenia awarii systemu (BugCheck)"=>r#"$e=Get-WinEvent -FilterHashtable @{LogName='System';Id=1001} -MaxEvents 15 -ErrorAction SilentlyContinue; if($e){$e|Select-Object TimeCreated,Id,ProviderName,Message|Format-List|Out-String}else{'Nie znaleziono zdarzeń BugCheck 1001'}"#,
  "DIAG: Sprawdź usługi Windows Update i BITS"=>r#"$names='wuauserv','BITS','UsoSvc'; foreach($n in $names){$s=Get-Service -Name $n -ErrorAction SilentlyContinue; if($s){'{0}: {1}; start={2}' -f $s.Name,$s.Status,(Get-CimInstance Win32_Service -Filter ('Name='''+$n+'''') -ErrorAction SilentlyContinue).StartMode}else{'{0}: niedostępna' -f $n}}"#,
  "DIAG: Sprawdź oczekujący restart Windows"=>r#"$paths=@('HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending','HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired'); $found=@($paths|Where-Object {Test-Path $_}); $rename=(Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager' -Name PendingFileRenameOperations -ErrorAction SilentlyContinue).PendingFileRenameOperations; 'Oczekujący restart: '+[bool]($found.Count -gt 0 -or $rename); if($found){$found}; if($rename){'Oczekujące zmiany nazw plików: TAK'}"#,
  "DIAG: Zrób inwentaryzację autostartu"=>r#"$s=Get-CimInstance Win32_StartupCommand -ErrorAction SilentlyContinue; if($s){$s|Select-Object Name,Command,Location,User|Format-Table -Wrap -AutoSize|Out-String}else{'Brak wpisów autostartu lub brak dostępu'}"#,
  "DIAG: Sprawdź procesy z największym użyciem CPU"=>r#"$p=Get-Process -ErrorAction SilentlyContinue|Sort-Object CPU -Descending|Select-Object -First 15 ProcessName,Id,@{n='CPU_s';e={[math]::Round($_.CPU,1)}},@{n='RAM_MB';e={[math]::Round($_.WorkingSet64/1MB,1)}}; $p|Format-Table -AutoSize|Out-String"#,
  "DIAG: Sprawdź procesy z największym użyciem RAM"=>r#"$p=Get-Process -ErrorAction SilentlyContinue|Sort-Object WorkingSet64 -Descending|Select-Object -First 15 ProcessName,Id,@{n='RAM_MB';e={[math]::Round($_.WorkingSet64/1MB,1)}},@{n='CPU_s';e={[math]::Round($_.CPU,1)}}; $p|Format-Table -AutoSize|Out-String"#,
  "DIAG: Sprawdź konfigurację IP i DNS kart sieciowych"=>r#"$c=Get-NetIPConfiguration -ErrorAction SilentlyContinue; if($c){$c|Select-Object InterfaceAlias,IPv4Address,IPv4DefaultGateway,DNSServer|Format-List|Out-String}else{'Brak danych konfiguracji IP'}"#,
  "DIAG: Sprawdź tablicę routingu sieci"=>r#"Get-NetRoute -AddressFamily IPv4 -ErrorAction SilentlyContinue|Sort-Object RouteMetric|Select-Object -First 30 DestinationPrefix,NextHop,InterfaceAlias,RouteMetric|Format-Table -AutoSize|Out-String"#,
  "DIAG: Sprawdź konfigurację proxy Windows"=>r#"$u=Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings' -ErrorAction SilentlyContinue; 'ProxyEnabled: '+$u.ProxyEnable; 'ProxyServer: '+$u.ProxyServer; 'AutoConfigURL: '+$u.AutoConfigURL; 'WinHTTP:'; netsh winhttp show proxy"#,
  "DIAG: Sprawdź dostępne punkty przywracania"=>r#"try{$r=Get-ComputerRestorePoint -ErrorAction Stop;if($r){$r|Sort-Object SequenceNumber -Descending|Select-Object -First 15 SequenceNumber,Description,CreationTime,RestorePointType|Format-Table -AutoSize|Out-String}else{'Brak dostępnych punktów przywracania'}}catch{'Nie można odczytać punktów przywracania: '+$_.Exception.Message}"#,
  "DIAG: Sprawdź konfigurację pliku stronicowania"=>r#"$c=Get-CimInstance Win32_ComputerSystem; 'Automatyczne zarządzanie: '+$c.AutomaticManagedPagefile; $p=Get-CimInstance Win32_PageFileSetting -ErrorAction SilentlyContinue; if($p){$p|Select-Object Name,InitialSize,MaximumSize|Format-Table -AutoSize|Out-String}else{'Brak jawnej konfiguracji — Windows może zarządzać plikiem automatycznie'}"#,
  "DIAG: Sprawdź status szyfrowania BitLocker"=>r#"try{Get-BitLockerVolume -ErrorAction Stop|Select-Object MountPoint,VolumeType,VolumeStatus,ProtectionStatus,EncryptionPercentage|Format-Table -AutoSize|Out-String}catch{'Informacje BitLocker niedostępne: '+$_.Exception.Message}"#,
  "DIAG: Sprawdź rozdzielczość i odświeżanie ekranów"=>r#"$v=Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue; if($v){$v|Select-Object Name,CurrentHorizontalResolution,CurrentVerticalResolution,CurrentRefreshRate,DriverVersion|Format-Table -AutoSize|Out-String}else{'Brak danych o ekranach'}"#,
  "DIAG: Sprawdź urządzenia audio"=>r#"$a=Get-CimInstance Win32_SoundDevice -ErrorAction SilentlyContinue; if($a){$a|Select-Object Name,Manufacturer,Status,PNPDeviceID|Format-Table -Wrap -AutoSize|Out-String}else{'Brak wykrytych urządzeń audio'}"#,
  "DIAG: Sprawdź sterowniki bez podpisu cyfrowego"=>r#"$d=Get-CimInstance Win32_PnPSignedDriver -ErrorAction SilentlyContinue|Where-Object {$_.IsSigned -eq $false}; if($d){$d|Select-Object DeviceName,DriverProviderName,DriverVersion,InfName|Format-Table -Wrap -AutoSize|Out-String}else{'Nie wykryto sterowników PnP bez podpisu cyfrowego'}"#,
  "DIAG: Sprawdź automatyczne usługi zatrzymane"=>r#"$s=Get-CimInstance Win32_Service -Filter "StartMode='Auto' AND State='Stopped'" -ErrorAction SilentlyContinue; if($s){$s|Select-Object Name,DisplayName,StartMode,State|Format-Table -AutoSize|Out-String}else{'Brak zatrzymanych usług ustawionych na automatyczny start'}"#,
  "DIAG: Sprawdź wolne miejsce na woluminach"=>r#"$v=Get-Volume -ErrorAction SilentlyContinue|Where-Object {$_.DriveLetter}; if($v){$v|Select-Object DriveLetter,FileSystemLabel,FileSystem,HealthStatus,@{n='FreeGB';e={[math]::Round($_.SizeRemaining/1GB,1)}},@{n='SizeGB';e={[math]::Round($_.Size/1GB,1)}}|Format-Table -AutoSize|Out-String}else{'Nie można odczytać woluminów'}"#,
  "DIAG: Sprawdź aktualizacje Windows"=>r#"$s=New-Object -ComObject Microsoft.Update.Session; $q=$s.CreateUpdateSearcher(); $r=$q.Search("IsInstalled=0 and IsHidden=0 and Type='Software'"); 'Dostępne aktualizacje: '+$r.Updates.Count; for($i=0;$i -lt [Math]::Min($r.Updates.Count,20);$i++){$r.Updates.Item($i).Title}"#,
  "DIAG: Przejrzyj aplikacje z uprawnieniami startowymi"=>r#"$s=Get-CimInstance Win32_StartupCommand -ErrorAction SilentlyContinue; if($s){$s|Select Name,User,Location,Command|Format-List|Out-String}else{'Brak wpisów autostartu'}"#,
  "DIAG: Przejrzyj dziennik błędów systemu"=>r#"$e=Get-WinEvent -FilterHashtable @{LogName='System';Level=1,2;StartTime=(Get-Date).AddDays(-7)} -MaxEvents 40 -ErrorAction SilentlyContinue; if($e){$e|Select TimeCreated,Id,ProviderName,Message|Format-List|Out-String}else{'Brak błędów z ostatnich 7 dni'}"#,
  "DIAG: Sprawdź stan usług Windows"=>r#"$s=Get-CimInstance Win32_Service|Where {$_.State -ne 'Running' -and $_.StartMode -eq 'Auto'}; if($s){$s|Select Name,DisplayName,State,StartMode|Format-Table -AutoSize|Out-String}else{'Brak zatrzymanych usług automatycznych'}"#,
  "DIAG: Zweryfikuj ustawienia powiadomień"=>r#"$v=Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\PushNotifications' -ErrorAction SilentlyContinue; 'ToastEnabled: '+$v.ToastEnabled"#,
  "DIAG: Przejrzyj funkcje opcjonalne Windows"=>r#"try{Get-WindowsOptionalFeature -Online|Where State -eq 'Enabled'|Select FeatureName,State|Format-Table -AutoSize|Out-String}catch{'Nie można odczytać funkcji: '+$_.Exception.Message}"#,
  "DIAG: Sprawdź ustawienia Game DVR"=>r#"$g=Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\GameDVR' -ErrorAction SilentlyContinue; $s=Get-ItemProperty 'HKCU:\System\GameConfigStore' -ErrorAction SilentlyContinue; 'GameDVR_Enabled: '+$g.GameDVR_Enabled; 'GameDVR_FSEBehaviorMode: '+$s.GameDVR_FSEBehaviorMode"#,
  "DIAG: Sprawdź nakładki aplikacji"=>r#"$p=Get-Process|Where {$_.ProcessName -match 'GameBar|Xbox|Discord|Steam|NVIDIA|Overwolf|Medal|RTSS|Afterburner'}; if($p){$p|Select ProcessName,Id,CPU|Format-Table -AutoSize|Out-String}else{'Nie wykryto typowych procesów nakładek'}"#,
  "DIAG: Sprawdź preferowany procesor graficzny aplikacji"=>r#"$p='HKCU:\Software\Microsoft\DirectX\UserGpuPreferences'; $v=Get-ItemProperty $p -ErrorAction SilentlyContinue; if($v){$v.PSObject.Properties|Where Name -notmatch '^PS'|ForEach {'{0} = {1}' -f $_.Name,$_.Value}}else{'Brak jawnych preferencji GPU'}"#,
  "DIAG: Zweryfikuj wykorzystanie GPU"=>r#"try{$c=Get-Counter '\\GPU Engine(*)\\Utilization Percentage' -SampleInterval 1 -MaxSamples 2; $c.CounterSamples|Where {$_.CookedValue -gt 0}|Sort CookedValue -Descending|Select -First 12 InstanceName,@{n='UsagePercent';e={[math]::Round($_.CookedValue,1)}}|Format-Table -AutoSize|Out-String}catch{'Licznik GPU niedostępny: '+$_.Exception.Message}"#,
  "DIAG: Zweryfikuj taktowanie pod obciążeniem"=>r#"$c=Get-CimInstance Win32_Processor; $c|Select Name,CurrentClockSpeed,MaxClockSpeed,LoadPercentage|Format-Table -AutoSize|Out-String"#,
  "DIAG: Przejrzyj procesy obciążające CPU"=>r#"$p=Get-Process|Sort CPU -Descending|Select -First 20 ProcessName,Id,@{n='CPU_s';e={[math]::Round($_.CPU,1)}}; $p|Format-Table -AutoSize|Out-String"#,
  "DIAG: Zweryfikuj plan zasilania"=>r#"powercfg.exe /getactivescheme"#,
  "DIAG: Sprawdź obciążenie poszczególnych rdzeni"=>r#"try{(Get-Counter 'Processor(*)% Processor Time' -SampleInterval 1 -MaxSamples 2).CounterSamples|Where InstanceName -ne '_Total'|Select InstanceName,@{n='LoadPercent';e={[math]::Round($_.CookedValue,1)}}|Format-Table -AutoSize|Out-String}catch{'Licznik CPU niedostępny: '+$_.Exception.Message}"#,
  "DIAG: Przejrzyj aplikacje obciążające CPU w tle"=>r#"$p=Get-Process|Sort CPU -Descending|Select -First 25 ProcessName,Id,@{n='CPU_s';e={[math]::Round($_.CPU,1)}},@{n='RAM_MB';e={[math]::Round($_.WorkingSet64/1MB,1)}}; $p|Format-Table -AutoSize|Out-String"#,
  "DIAG: Sprawdź wykorzystanie RAM"=>r#"$o=Get-CimInstance Win32_OperatingSystem; $t=$o.TotalVisibleMemorySize/1MB; $f=$o.FreePhysicalMemory/1MB; 'RAM: '+[math]::Round($t,2)+' GB; wolne: '+[math]::Round($f,2)+' GB; użycie: '+[math]::Round((($t-$f)/$t)*100,1)+'%'"#,
  "DIAG: Zidentyfikuj procesy zużywające pamięć"=>r#"$p=Get-Process|Sort WorkingSet64 -Descending|Select -First 20 ProcessName,Id,@{n='RAM_MB';e={[math]::Round($_.WorkingSet64/1MB,1)}}; $p|Format-Table -AutoSize|Out-String"#,
  "DIAG: Sprawdź plik stronicowania"=>r#"$c=Get-CimInstance Win32_ComputerSystem; 'Automatyczne zarządzanie: '+$c.AutomaticManagedPagefile; Get-CimInstance Win32_PageFileUsage|Select Name,AllocatedBaseSize,CurrentUsage,PeakUsage|Format-Table -AutoSize|Out-String"#,
  "DIAG: Sprawdź błędy pamięci w Podglądzie zdarzeń"=>r#"$e=Get-WinEvent -FilterHashtable @{LogName='System';ProviderName='Microsoft-Windows-MemoryDiagnostics-Results'} -MaxEvents 10 -ErrorAction SilentlyContinue; if($e){$e|Select TimeCreated,Id,Message|Format-List|Out-String}else{'Brak wyników diagnostyki pamięci'}"#,
  "DIAG: Sprawdź zapas wolnej pamięci"=>r#"$o=Get-CimInstance Win32_OperatingSystem; $t=$o.TotalVisibleMemorySize; $f=$o.FreePhysicalMemory; 'Wolna pamięć: '+[math]::Round($f/1MB,2)+' GB ('+[math]::Round(($f/$t)*100,1)+'%); '+$(if(($f/$t) -lt .15){'Niski zapas wolnej pamięci'}else{'Zapas wolnej pamięci powyżej 15%'})"#,
  "DIAG: Sprawdź wolne miejsce na SSD"=>r#"$v=Get-Volume|Where DriveLetter; $v|Select DriveLetter,FileSystemLabel,@{n='FreeGB';e={[math]::Round($_.SizeRemaining/1GB,1)}},@{n='FreePercent';e={if($_.Size){[math]::Round(100*$_.SizeRemaining/$_.Size,1)}else{0}}}|Format-Table -AutoSize|Out-String"#,
  "DIAG: Przejrzyj folder Pobrane"=>r#"$p=Join-Path $env:USERPROFILE 'Downloads'; if(Test-Path $p){$f=Get-ChildItem $p -File|Sort Length -Descending|Select -First 20 Name,@{n='SizeMB';e={[math]::Round($_.Length/1MB,1)}},LastWriteTime; if($f){$f|Format-Table -AutoSize|Out-String}else{'Brak plików'}}else{'Folder Pobrane nie istnieje'}"#,
  "DIAG: Znajdź duże pliki użytkownika"=>r#"$roots=@('Desktop','Documents','Downloads')|ForEach {Join-Path $env:USERPROFILE $_}|Where {Test-Path $_}; $f=foreach($r in $roots){Get-ChildItem $r -File -Recurse -ErrorAction SilentlyContinue}; $f|Sort Length -Descending|Select -First 25 FullName,@{n='SizeMB';e={[math]::Round($_.Length/1MB,1)}}|Format-Table -Wrap -AutoSize|Out-String"#,
  "DIAG: Sprawdź jakość połączenia przewodowego"=>r#"$a=Get-NetAdapter -Physical|Where {$_.Name -match 'Ethernet' -or $_.InterfaceDescription -match 'Ethernet|Gigabit|PCIe'}; if($a){$a|Select Name,InterfaceDescription,Status,LinkSpeed|Format-Table -AutoSize|Out-String}else{'Nie wykryto fizycznego interfejsu Ethernet'}"#,
  "DIAG: Zweryfikuj siłę sygnału Wi-Fi"=>r#"netsh.exe wlan show interfaces"#,
  "DIAG: Sprawdź zajętość kanałów Wi-Fi"=>r#"netsh.exe wlan show networks mode=bssid"#,
  "DIAG: Sprawdź obciążenie sieci przez aplikacje"=>r#"$c=Get-NetTCPConnection -State Established -ErrorAction SilentlyContinue|Group OwningProcess|Sort Count -Descending|Select -First 15; foreach($g in $c){$p=Get-Process -Id ([int]$g.Name) -ErrorAction SilentlyContinue; '{0} PID {1}: {2} połączeń' -f $p.ProcessName,$g.Name,$g.Count}"#,
  "DIAG: Zweryfikuj datę sterownika chipsetu"=>r#"$d=Get-CimInstance Win32_PnPSignedDriver|Where DeviceName -match 'chipset|SMBus|PCI Express|AMD GPIO|Management Engine'; if($d){$d|Select DeviceName,DriverProviderName,DriverVersion,DriverDate,InfName|Format-Table -Wrap -AutoSize|Out-String}else{'Nie rozpoznano sterowników chipsetu'}"#,
  "DIAG: Sprawdź sterownik audio"=>r#"$d=Get-CimInstance Win32_PnPSignedDriver|Where {$_.DeviceClass -eq 'MEDIA' -or $_.DeviceName -match 'Audio|Sound'}; if($d){$d|Select DeviceName,DriverProviderName,DriverVersion,DriverDate|Format-Table -Wrap -AutoSize|Out-String}else{'Brak danych o sterownikach audio'}"#,
  "DIAG: Sprawdź sterownik LAN i Wi-Fi"=>r#"$d=Get-CimInstance Win32_PnPSignedDriver|Where DeviceClass -eq 'NET'; if($d){$d|Select DeviceName,DriverProviderName,DriverVersion,DriverDate|Format-Table -Wrap -AutoSize|Out-String}else{'Brak danych LAN/Wi-Fi'}"#,
  "DIAG: Zweryfikuj sterownik kontrolera pamięci"=>r#"$d=Get-CimInstance Win32_PnPSignedDriver|Where DeviceName -match 'storage controller|SATA|NVMe|RAID|NVM Express'; if($d){$d|Select DeviceName,DriverProviderName,DriverVersion,DriverDate|Format-Table -Wrap -AutoSize|Out-String}else{'Nie wykryto kontrolerów pamięci po nazwie'}"#,
  "DIAG: Sprawdź podpis cyfrowy sterownika"=>r#"$d=Get-CimInstance Win32_PnPSignedDriver|Where IsSigned -eq $false; if($d){$d|Select DeviceName,DriverProviderName,DriverVersion,InfName|Format-Table -Wrap -AutoSize|Out-String}else{'Wszystkie wykryte sterowniki PnP są podpisane'}"#,
  "DIAG: Sprawdź stan SmartScreen"=>r#"$a=Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer' -Name SmartScreenEnabled -ErrorAction SilentlyContinue; $b=Get-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\System' -Name EnableSmartScreen -ErrorAction SilentlyContinue; 'SmartScreenEnabled: '+$a.SmartScreenEnabled; 'Policy EnableSmartScreen: '+$b.EnableSmartScreen"#,
  "DIAG: Przejrzyj aplikacje uruchamiane przy starcie"=>r#"$s=Get-CimInstance Win32_StartupCommand; if($s){$s|Select Name,User,Location,Command|Format-Table -Wrap -AutoSize|Out-String}else{'Brak wpisów autostartu'}"#,
  "DIAG: Sprawdź szyfrowanie urządzenia"=>r#"manage-bde.exe -status"#,
  "DIAG: Zweryfikuj kopie zapasowe"=>r#"'Status kopii Windows:'; wbadmin.exe get status 2>&1; 'Punkty przywracania:'; try{Get-ComputerRestorePoint|Sort CreationTime -Descending|Select -First 5 Description,CreationTime|Format-Table -AutoSize|Out-String}catch{'Brak dostępu do punktów przywracania'}"#,
  "DIAG: Sprawdź historię ochrony Windows"=>r#"$e=Get-WinEvent -FilterHashtable @{LogName='Microsoft-Windows-Windows Defender/Operational';Id=1116,1117,1118,1119} -MaxEvents 20 -ErrorAction SilentlyContinue; if($e){$e|Select TimeCreated,Id,Message|Format-List|Out-String}else{'Brak ostatnich zdarzeń wykrycia/obsługi zagrożeń'}"#,
  "DIAG: Przejrzyj uprawnienia lokalizacji aplikacji"=>r#"$p='HKCU:\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location'; if(Test-Path $p){Get-ChildItem $p|ForEach {$v=Get-ItemProperty $_.PSPath; [pscustomobject]@{App=$_.PSChildName;Value=$v.Value}}|Format-Table -AutoSize|Out-String}else{'Brak jawnych wpisów uprawnień lokalizacji'}"#,
  "DIAG: Przejrzyj uprawnienia mikrofonu"=>r#"$p='HKCU:\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone'; if(Test-Path $p){Get-ChildItem $p|ForEach {$v=Get-ItemProperty $_.PSPath; [pscustomobject]@{App=$_.PSChildName;Value=$v.Value}}|Format-Table -AutoSize|Out-String}else{'Brak jawnych wpisów uprawnień mikrofonu'}"#,
  "DIAG: Przejrzyj uprawnienia kamery"=>r#"$p='HKCU:\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\webcam'; if(Test-Path $p){Get-ChildItem $p|ForEach {$v=Get-ItemProperty $_.PSPath; [pscustomobject]@{App=$_.PSChildName;Value=$v.Value}}|Format-Table -AutoSize|Out-String}else{'Brak jawnych wpisów uprawnień kamery'}"#,
  "DIAG: Sprawdź uprawnienia aplikacji działających w tle"=>r#"$p='HKCU:\Software\Microsoft\Windows\CurrentVersion\BackgroundAccessApplications'; $v=Get-ItemProperty $p -ErrorAction SilentlyContinue; 'GlobalUserDisabled: '+$v.GlobalUserDisabled; if(Test-Path $p){Get-ChildItem $p|Select -Expand PSChildName}else{'Brak jawnej konfiguracji'}"#,
  "DIAG: Przejrzyj dane diagnostyczne Windows"=>r#"$a=Get-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\DataCollection' -ErrorAction SilentlyContinue; $b=Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\DataCollection' -ErrorAction SilentlyContinue; 'Policy AllowTelemetry: '+$a.AllowTelemetry; 'CurrentVersion AllowTelemetry: '+$b.AllowTelemetry"#,
  "DIAG: Sprawdź synchronizację ustawień"=>r#"$p='HKCU:\Software\Microsoft\Windows\CurrentVersion\SettingSync'; if(Test-Path $p){Get-ItemProperty $p|Format-List *|Out-String; Get-ChildItem $p|Select -Expand PSChildName}else{'Brak jawnych ustawień synchronizacji'}"#,
  "DIAG: Sprawdź aktualne odświeżanie monitora"=>r#"$v=Get-CimInstance Win32_VideoController; if($v){$v|Select Name,CurrentHorizontalResolution,CurrentVerticalResolution,CurrentRefreshRate,DriverVersion|Format-Table -AutoSize|Out-String}else{'Brak danych trybu wyświetlania'}"#,
  "DIAG: Sprawdź dostępne urządzenia audio"=>r#"$a=Get-PnpDevice -Class AudioEndpoint -ErrorAction SilentlyContinue; if($a){$a|Select FriendlyName,Class,Status,InstanceId|Format-Table -Wrap -AutoSize|Out-String}else{'Brak danych o endpointach audio'}"#,
  "DIAG: Sprawdź opóźnienie audio Bluetooth"=>r#"$b=Get-PnpDevice -Class Bluetooth -ErrorAction SilentlyContinue; if($b){$b|Select FriendlyName,Status,InstanceId|Format-Table -Wrap -AutoSize|Out-String; 'Opóźnienia nie są mierzone standardowym interfejsem PnP'}else{'Brak urządzeń Bluetooth'}"#,
  "DIAG: Zweryfikuj domyślne urządzenie komunikacyjne"=>r#"$a=Get-PnpDevice -Class AudioEndpoint -ErrorAction SilentlyContinue; if($a){$a|Select FriendlyName,Status,InstanceId|Format-Table -Wrap -AutoSize|Out-String; 'Lista endpointów; wybór domyślnego urządzenia pozostaje po stronie użytkownika'}else{'Brak endpointów audio'}"#,
  "DIAG: Przejrzyj zainstalowane programy"=>r#"$k=@('HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*','HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*','HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*'); $a=Get-ItemProperty $k -ErrorAction SilentlyContinue|Where DisplayName|Sort DisplayName; $a|Select DisplayName,DisplayVersion,Publisher|Format-Table -Wrap -AutoSize|Out-String; 'Raport tylko do odczytu — niczego nie odinstalowano'"#,
  "DIAG: Sprawdź konflikty aplikacji startowych"=>r#"$s=Get-CimInstance Win32_StartupCommand -ErrorAction SilentlyContinue; if($s){$s|Group Name|Where Count -gt 1|Select Name,Count|Format-Table -AutoSize|Out-String; $s|Select Name,Location,Command|Format-Table -Wrap -AutoSize|Out-String}else{'Brak wpisów autostartu'}"#,
  "DIAG: Sprawdź logi awarii aplikacji"=>r#"$e=Get-WinEvent -FilterHashtable @{LogName='Application';Id=1000,1001} -MaxEvents 30 -ErrorAction SilentlyContinue; if($e){$e|Select TimeCreated,Id,ProviderName,Message|Format-List|Out-String}else{'Brak ostatnich zdarzeń awarii aplikacji'}"#,
  _=>return Err(format!("Nieznany skrypt diagnostyczny: {name}"))
 };
 let out=powershell_command().args(["-NoProfile","-NonInteractive","-Command",script]).output().map_err(|e|format!("Nie można uruchomić diagnostyki: {e}"))?;
 let stdout=String::from_utf8_lossy(&out.stdout).trim().to_string();
 let stderr=String::from_utf8_lossy(&out.stderr).trim().to_string();
 if out.status.success(){if stdout.is_empty(){Ok(if stderr.is_empty(){"Brak danych z diagnostyki".into()}else{stderr})}else{Ok(stdout)}}else{Err(if stderr.is_empty(){if stdout.is_empty(){format!("Skrypt zakończył się kodem {:?}",out.status.code())}else{stdout}}else{stderr})}
}

fn apply_selected_tweaks(names:&[String])->Result<String,String>{
 let mut backups:Vec<(String,std::path::PathBuf)>=Vec::new();
 let mut non_reversible:Vec<String>=Vec::new();
 let mut restore_point_created=false;
 for name in names{
  if name.starts_with("DIAG: "){
   match run_catalog_diagnostic(name){
    Ok(report)=>non_reversible.push(format!("{} — {}",name.trim_start_matches("DIAG: "),report.replace('\n'," | "))),
    Err(e)=>non_reversible.push(format!("{} — diagnostyka nieudana: {e}",name.trim_start_matches("DIAG: ")))
   }
   continue;
  }
  if name=="Utwórz punkt przywracania"{
   if restore_point_created{continue;}
   match create_system_restore_point(){
    Ok(report)=>{restore_point_created=true;non_reversible.push(format!("Punkt przywracania: {report}"));continue;}
    Err(e)=>{
     let mut rollback_errors=Vec::new();
     for (kind,path) in backups.iter().rev(){let r=if kind=="power"{restore_power_backup(path)}else{restore_backup(path)};if let Err(re)=r{rollback_errors.push(format!("{}: {re}",path.display()));}}
     return Err(if rollback_errors.is_empty(){format!("Nie udało się utworzyć punktu przywracania: {e}. Wcześniejsze zmiany cofnięto i zweryfikowano.")}else{format!("Nie udało się utworzyć punktu przywracania: {e}. BŁĄD cofania: {}",rollback_errors.join("; "))});
    }
   }
  }
  if name=="Zaktualizuj definicje Defendera"{
   match update_defender_signatures(){
    Ok(report)=>{non_reversible.push(format!("Defender: {report}"));continue;}
    Err(e)=>{
     let mut rollback_errors=Vec::new();
     for (kind,path) in backups.iter().rev(){let r=if kind=="power"{restore_power_backup(path)}else{restore_backup(path)};if let Err(re)=r{rollback_errors.push(format!("{}: {re}",path.display()));}}
     return Err(if rollback_errors.is_empty(){format!("{e}. Wcześniejsze zmiany cofnięto i zweryfikowano.")}else{format!("{e}. BŁĄD cofania: {}",rollback_errors.join("; "))});
    }
   }
  }
  let result=match name.as_str(){
   "Włącz Gaming Mode"=>apply_gaming_mode().map(|p|("registry".to_string(),p)),
   "Włącz plan wysokiej wydajności"=>apply_high_performance().map(|p|("power".to_string(),p)),
   "Wyłącz akcelerację myszy"=>apply_mouse_precision().map(|p|("registry".to_string(),p)),
   "Skróć opóźnienie menu Windows"=>apply_menu_delay().map(|p|("registry".to_string(),p)),
   "Zwolnij miejsce na dysku"=>continue,
   _=>continue
  };
  match result{
   Ok((kind,path))=>backups.push((kind,path)),
   Err(e)=>{
    let mut rollback_errors=Vec::new();
    for (kind,path) in backups.iter().rev(){let r=if kind=="power"{restore_power_backup(path)}else{restore_backup(path)};if let Err(re)=r{rollback_errors.push(format!("{}: {re}",path.display()));}}
    return Err(if rollback_errors.is_empty(){format!("Nie udało się zastosować {name}: {e}. Wcześniejsze zmiany cofnięto i zweryfikowano.")}else{format!("Nie udało się zastosować {name}: {e}. BŁĄD cofania: {}",rollback_errors.join("; "))});
   }
  }
 }
 let maintenance_selected=names.iter().any(|n|n=="Zwolnij miejsce na dysku");
 let maintenance_result=if maintenance_selected{Some(run_safe_maintenance())}else{None};
 if backups.is_empty()&&maintenance_result.is_none()&&non_reversible.is_empty(){return Err("Nie wybrano żadnych obsługiwanych akcji ani diagnostyk.".into());}
 let mut summary=format!("Zastosowano i zweryfikowano {} odwracalnych tweaków.",backups.len());
 if !non_reversible.is_empty(){summary.push_str(" Wyniki akcji/diagnostyki: ");summary.push_str(&non_reversible.join("; "));}
 if let Some(result)=maintenance_result{summary.push_str(" ");summary.push_str(&result);summary.push_str(" Uwaga: usuniętych plików TEMP nie można cofnąć.");}
 summary.push_str(" Kopie odwracalnych zmian zapisano w folderze NEXUS.");Ok(summary)
}

fn update_defender_signatures()->Result<String,String>{
 let script="$ErrorActionPreference='Stop'; Update-MpSignature -ErrorAction Stop; $s=Get-MpComputerStatus -ErrorAction Stop; if(-not $s.AntivirusSignatureVersion){throw 'Brak potwierdzonej wersji sygnatur Defendera'}; 'Wersja sygnatur: '+$s.AntivirusSignatureVersion+'; ostatnia aktualizacja: '+$s.AntivirusSignatureLastUpdated";
 let out=powershell_command().args(["-NoProfile","-NonInteractive","-Command",script]).output().map_err(|e|format!("Nie można uruchomić aktualizacji Defendera: {e}"))?;
 if !out.status.success(){return Err(format!("Windows Defender nie potwierdził aktualizacji: {}",String::from_utf8_lossy(&out.stderr).trim()));}
 let report=String::from_utf8_lossy(&out.stdout).trim().to_string();
 if report.is_empty()||!report.contains("Wersja sygnatur:"){return Err("Aktualizacja zakończyła się bez wiarygodnego potwierdzenia wersji sygnatur.".into());}
 Ok(report)
}

fn preview_safe_maintenance(english:bool)->String{
 let Some(temp)=std::env::var_os("TEMP").map(std::path::PathBuf::from)else{
  return if english{"Preview unavailable: TEMP environment variable is missing.".into()}else{"Podgląd niedostępny: brak zmiennej TEMP.".into()};
 };
 let entries=match std::fs::read_dir(&temp){
  Ok(entries)=>entries,
  Err(e)=>return if english{format!("Cannot read TEMP folder: {e}")}else{format!("Nie można odczytać folderu TEMP: {e}")},
 };
 let mut count=0usize;let mut bytes=0u64;let mut unavailable=0usize;
 for entry in entries{
  let Ok(entry)=entry else{unavailable+=1;continue};
  let Ok(meta)=entry.metadata()else{unavailable+=1;continue};
  if !meta.is_file(){continue;}
  let old=meta.modified().ok().and_then(|t|t.elapsed().ok()).map(|d|d.as_secs()>7*24*60*60).unwrap_or(false);
  if old{count+=1;bytes=bytes.saturating_add(meta.len());}
 }
 let mb=bytes as f64/1_048_576.0;
 if english{
  format!("Preview: {count} files older than 7 days, approximately {mb:.1} MB. Unavailable entries: {unavailable}. Only files directly inside TEMP are considered; folders and subfolders are not touched.")
 }else{
  format!("Podgląd: {count} plików starszych niż 7 dni, około {mb:.1} MB. Niedostępne wpisy: {unavailable}. Uwzględniane są tylko pliki bezpośrednio w TEMP; foldery i podfoldery nie są ruszane.")
 }
}
fn run_safe_maintenance()->String{
 let mut removed=0usize;let mut skipped=0usize;let mut errors=0usize;
 if let Some(temp)=std::env::var_os("TEMP").map(std::path::PathBuf::from){
  if let Ok(entries)=std::fs::read_dir(temp){for entry in entries.flatten(){if let Ok(meta)=entry.metadata(){if meta.is_file(){let old=meta.modified().ok().and_then(|t|t.elapsed().ok()).map(|d|d.as_secs()>7*24*60*60).unwrap_or(false);if old{match std::fs::remove_file(entry.path()){Ok(())=>removed+=1,Err(_)=>{skipped+=1;}}}}}}}else{errors+=1;}
 }else{errors+=1;}
 let dns=hidden_command("ipconfig").arg("/flushdns").output();
 let dns_note=match dns{Ok(o)if o.status.success()=>"DNS odświeżony".to_string(),Ok(o)=>format!("DNS: {}",String::from_utf8_lossy(&o.stderr).trim()),Err(e)=>format!("DNS: {e}")};
 format!("Konserwacja zakończona. Usunięte stare pliki TEMP: {removed}; pominięte/zablokowane: {skipped}; błędy odczytu TEMP: {errors}. {dns_note}.")
}

fn verify_reg_dword(key:&str,name:&str,value:u32)->Result<(),String>{
 let out=hidden_command("reg.exe").args(["query",key,"/v",name]).output().map_err(|e|format!("Nie można zweryfikować {name}: {e}"))?;
 if !out.status.success(){return Err(format!("Brak wartości {name} po zmianie"));}
 let text=String::from_utf8_lossy(&out.stdout).to_lowercase();
 let expected=format!("0x{value:x}");
 if text.contains("reg_dword")&&text.split_whitespace().last()==Some(expected.as_str()){Ok(())}else{Err(format!("Wartość {name} ma nieoczekiwany stan: {}",text.trim()))}
}
fn create_mouse_backup()->Result<std::path::PathBuf,String>{
 let root=backup_root();std::fs::create_dir_all(&root).map_err(|e|e.to_string())?;
 let stamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
 let dir=root.join(format!("mouse-{stamp}"));std::fs::create_dir(&dir).map_err(|e|e.to_string())?;
 let key="HKCU\\Control Panel\\Mouse";let file="Mouse.reg";let mut manifest=String::from("NEXUS_REGISTRY_BACKUP_V1\n");
 if registry_key_exists(key)?{let path=dir.join(file);let p=path.to_string_lossy().to_string();reg_command(&["export",key,&p,"/y"])?;if !path.exists()||std::fs::metadata(&path).map(|m|m.len()).unwrap_or(0)<20{return Err("Nie udało się zweryfikować kopii ustawień myszy".into());}manifest.push_str(&format!("EXISTS|{key}|{file}\n"));}else{return Err("Klucz ustawień myszy nie istnieje — przerwano bez zmian".into());}
 std::fs::write(dir.join("manifest.txt"),manifest).map_err(|e|e.to_string())?;Ok(dir)
}
fn verify_reg_string(key:&str,name:&str,value:&str)->Result<(),String>{
 let out=hidden_command("reg.exe").args(["query",key,"/v",name]).output().map_err(|e|e.to_string())?;
 if !out.status.success(){return Err(format!("Nie można odczytać wartości {name}"));}
 let text=String::from_utf8_lossy(&out.stdout);
 let line=text.lines().find(|line|line.contains(name)).ok_or_else(||format!("Brak wartości {name}"))?;
 if line.split_whitespace().last()==Some(value){Ok(())}else{Err(format!("Wartość {name} nie ma oczekiwanej wartości {value}: {}",line.trim()))}
}
fn create_menu_delay_backup()->Result<std::path::PathBuf,String>{
 let root=backup_root();std::fs::create_dir_all(&root).map_err(|e|e.to_string())?;
 let stamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();let dir=root.join(format!("menu-{stamp}"));std::fs::create_dir(&dir).map_err(|e|e.to_string())?;
 let key="HKCU\\Control Panel\\Desktop";let file="Desktop.reg";let path=dir.join(file);let p=path.to_string_lossy().to_string();reg_command(&["export",key,&p,"/y"])?;
 if !path.exists()||std::fs::metadata(&path).map(|m|m.len()).unwrap_or(0)<20{return Err("Nie udało się zweryfikować kopii ustawień pulpitu".into());}
 std::fs::write(dir.join("manifest.txt"),format!("NEXUS_REGISTRY_BACKUP_V1\nEXISTS|{key}|{file}\n")).map_err(|e|e.to_string())?;Ok(dir)
}
fn apply_menu_delay()->Result<std::path::PathBuf,String>{
 let backup=create_menu_delay_backup()?;let key="HKCU\\Control Panel\\Desktop";
 let result=(||->Result<(),String>{reg_command(&["add",key,"/v","MenuShowDelay","/t","REG_SZ","/d","100","/f"])?;verify_reg_string(key,"MenuShowDelay","100")})();
 if let Err(e)=result{let rollback=restore_backup(&backup);return Err(format!("{e}. Automatyczne cofnięcie: {}",if rollback.is_ok(){"potwierdzone".to_string()}else{format!("NIEPOTWIERDZONE: {}",rollback.err().unwrap_or_default())}));}Ok(backup)
}
fn apply_mouse_precision()->Result<std::path::PathBuf,String>{
 let backup=create_mouse_backup()?;let key="HKCU\\Control Panel\\Mouse";
 let result=(||->Result<(),String>{
  for name in ["MouseSpeed","MouseThreshold1","MouseThreshold2"]{reg_command(&["add",key,"/v",name,"/t","REG_SZ","/d","0","/f"])?;verify_reg_string(key,name,"0")?;}
  Ok(())
 })();
 if let Err(e)=result{let rollback=restore_backup(&backup);return Err(format!("{e}. Automatyczne cofnięcie: {}",if rollback.is_ok(){"potwierdzone".to_string()}else{format!("NIEPOTWIERDZONE ({})",rollback.err().unwrap_or_else(||"błąd".into()))}));}
 Ok(backup)
}
fn apply_gaming_mode()->Result<std::path::PathBuf,String>{
 let backup=create_gaming_backup()?;
 let changes=[
  ["add","HKCU\\Software\\Microsoft\\GameBar","/v","AutoGameModeEnabled","/t","REG_DWORD","/d","1","/f"],
  ["add","HKCU\\Software\\Microsoft\\GameBar","/v","AllowAutoGameMode","/t","REG_DWORD","/d","1","/f"],
  ["add","HKCU\\System\\GameConfigStore","/v","GameDVR_Enabled","/t","REG_DWORD","/d","0","/f"]
 ];
 let result=(||->Result<(),String>{
  for args in changes{reg_command(&args)?;}
  verify_reg_dword("HKCU\\Software\\Microsoft\\GameBar","AutoGameModeEnabled",1)?;
  verify_reg_dword("HKCU\\Software\\Microsoft\\GameBar","AllowAutoGameMode",1)?;
  verify_reg_dword("HKCU\\System\\GameConfigStore","GameDVR_Enabled",0)?;
  Ok(())
 })();
 if let Err(e)=result{
  let rollback=restore_backup(&backup);
  return Err(format!("{e}. Automatyczne cofnięcie: {}",if rollback.is_ok(){"przywrócenie wykonane i sprawdzone".to_string()}else{format!("NIEPOTWIERDZONE ({}) — użyj zakładki Rollback",rollback.err().unwrap_or_else(||"błąd".into()))}));
 }
 Ok(backup)
}
fn restore_latest_gaming_backup()->Result<std::path::PathBuf,String>{
 let dir=latest_gaming_backup().ok_or("Nie znaleziono kopii Gaming Mode")?;restore_backup(&dir)?;Ok(dir)
}
fn restore_latest_backup()->Result<std::path::PathBuf,String>{
 let dir=latest_backup().ok_or("Nie znaleziono kopii NEXUS")?;restore_backup(&dir)?;Ok(dir)
}
fn create_power_backup()->Result<std::path::PathBuf,String>{
 let guid=active_power_guid()?;
 let root=backup_root();std::fs::create_dir_all(&root).map_err(|e|e.to_string())?;
 let stamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
 let dir=root.join(format!("power-{stamp}"));std::fs::create_dir(&dir).map_err(|e|e.to_string())?;
 std::fs::write(dir.join("powerplan.txt"),format!("{guid}\n")).map_err(|e|e.to_string())?;
 if std::fs::read_to_string(dir.join("powerplan.txt")).map_err(|e|e.to_string())?.trim()!=guid{return Err("Weryfikacja kopii planu zasilania nie powiodła się".into());}
 Ok(dir)
}
fn active_power_guid()->Result<String,String>{
 let out=hidden_command("powercfg").arg("/getactivescheme").output().map_err(|e|e.to_string())?;
 if !out.status.success(){return Err(format!("Nie można odczytać aktywnego planu: {}",String::from_utf8_lossy(&out.stderr).trim()));}
 String::from_utf8_lossy(&out.stdout).split_whitespace().find(|v|v.len()==36&&v.chars().filter(|c|*c=='-').count()==4).map(str::to_string).ok_or("Nie rozpoznano GUID aktywnego planu".into())
}
fn apply_high_performance()->Result<std::path::PathBuf,String>{
 let backup=create_power_backup()?;
 let result=(||->Result<(),String>{
  let out=hidden_command("powercfg").args(["/setactive","SCHEME_MIN"]).output().map_err(|e|e.to_string())?;
  if !out.status.success(){return Err(format!("Nie udało się przełączyć planu: {}",String::from_utf8_lossy(&out.stderr).trim()));}
  let guid=active_power_guid()?;
  if !guid.eq_ignore_ascii_case("8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c"){return Err(format!("Windows zgłasza nieoczekiwany aktywny plan: {guid}"));}
  Ok(())
 })();
 if let Err(e)=result{let rollback=restore_power_backup(&backup);return Err(format!("{e}. Automatyczne cofnięcie: {}",if rollback.is_ok(){"potwierdzone".to_string()}else{format!("NIEPOTWIERDZONE ({})",rollback.err().unwrap_or_else(||"błąd".into()))}));}
 Ok(backup)
}
fn latest_power_backup()->Option<std::path::PathBuf>{
 let root=backup_root();let mut dirs=std::fs::read_dir(root).ok()?.filter_map(Result::ok).filter(|e|e.path().is_dir()&&e.file_name().to_string_lossy().starts_with("power-")&&e.path().join("powerplan.txt").is_file()).collect::<Vec<_>>();
 dirs.sort_by_key(|e|e.metadata().and_then(|m|m.modified()).ok());dirs.last().map(|e|e.path())
}
fn restore_power_backup(dir:&std::path::Path)->Result<(),String>{
 let guid=std::fs::read_to_string(dir.join("powerplan.txt")).map_err(|e|format!("Brak kopii planu zasilania: {e}"))?;let guid=guid.trim();
 if guid.len()!=36||guid.chars().filter(|c|*c=='-').count()!=4||!guid.chars().all(|c|c.is_ascii_hexdigit()||c=='-'){return Err("Kopia zawiera nieprawidłowy GUID planu".into());}
 let out=hidden_command("powercfg").args(["/setactive",guid]).output().map_err(|e|e.to_string())?;
 if !out.status.success(){return Err(format!("Nie udało się przywrócić planu: {}",String::from_utf8_lossy(&out.stderr).trim()));}
 let actual=active_power_guid()?;if !actual.eq_ignore_ascii_case(guid){return Err(format!("Weryfikacja rollbacku nie powiodła się: oczekiwano {guid}, jest {actual}"));}Ok(())
}
fn restore_latest_power_backup()->Result<std::path::PathBuf,String>{let dir=latest_power_backup().ok_or("Nie znaleziono kopii planu zasilania")?;restore_power_backup(&dir)?;Ok(dir)}

fn export_report(rows:&[(String,String)])->std::io::Result<std::path::PathBuf>{
 let base=std::env::var_os("APPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
 let dir=base.join("NEXUS-OPTIMIZER").join("Reports");std::fs::create_dir_all(&dir)?;
 let stamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
 let path=dir.join(format!("diagnostic-{stamp}.txt"));
 let mut body=format!("NEXUS OPTIMIZER v{VERSION}\nRaport diagnostyczny — dane lokalne\n\n");
 for (name,detail) in rows {body.push_str(name);body.push_str("\n");body.push_str(&"-".repeat(name.len().min(80)));body.push_str("\n");body.push_str(detail);body.push_str("\n\n");}
 std::fs::write(&path,body)?;Ok(path)
}

fn is_newer_version(latest:&str,current:&str)->bool{
 fn parts(v:&str)->Option<(u64,u64,u64)>{let mut p=v.trim_start_matches('v').split('.');Some((p.next()?.parse().ok()?,p.next()?.parse().ok()?,p.next()?.split('-').next()?.parse().ok()?))}
 match (parts(latest),parts(current)){(Some(a),Some(b))=>a>b,_=>false}
}

fn recommendations_from_scan(rows:&[(String,String)])->Vec<Change>{
 let mut out:Vec<Change>=Vec::new();
 let mut should_add_gaming_mode=false;
 let mut should_add_power_plan=false;
 let mut should_add_mouse=false;
 let mut should_add_menu_delay=false;
 let mut add=|name:&str,description:&str|{
  if !out.iter().any(|c|c.name==name){
   out.push(Change{name:name.into(),description:description.into(),kind:ChangeKind::Standard,selected:false});
  }
 };
 for (name,detail) in rows {
  let lower=detail.to_lowercase();
  if name=="Defender i Windows Update" && (detail.contains("Defender: False")||detail.contains("realtime: False")) {
   add("Sprawdź ochronę Microsoft Defender","Wykryto możliwie wyłączoną ochronę antywirusową lub ochronę w czasie rzeczywistym. Zweryfikuj ustawienia Zabezpieczeń Windows. Nie zalecamy wyłączania ochrony dla wydajności.");
  }
  if name.contains("błędami sterowników") && !detail.contains("Nie wykryto") && !detail.contains("Brak danych") && !detail.trim().is_empty() {
   add("Zdiagnozuj urządzenia z błędami","Windows zgłosił urządzenie z kodem problemu. Sprawdź jego nazwę i kod w Driver Center, a następnie pobierz sterownik od producenta urządzenia.");
  }
  if name=="Wolne miejsce na dyskach" {
   for line in detail.lines(){
    let vals:Vec<f64>=line.split_whitespace().filter_map(|x|x.parse::<f64>().ok()).collect();
    if vals.len()>=2 && (vals[0]<15.0 || (vals[1]>0.0 && vals[0]/vals[1]<0.10)){
     add("Zwolnij miejsce na dysku","Co najmniej jeden dysk ma mniej niż 15 GB lub 10% wolnego miejsca. Przejrzyj pliki tymczasowe, kosz i duże pliki; nie usuwaj ręcznie plików systemowych.");
     break;
    }
   }
  }
  if name=="Dyski fizyczne i stan" && (detail.contains("health=Unhealthy")||detail.contains("health=Warning")){
   add("Sprawdź kondycję dysku","Windows zgłasza ostrzeżenie o stanie dysku. Zrób kopię ważnych danych i sprawdź dysk narzędziem producenta.");
  }
  if name=="Temperatury ACPI (jeśli dostępne)" && detail.lines().any(|line|{
   line.split_whitespace().last().and_then(|v|v.trim_end_matches('C').parse::<f64>().ok()).map(|v|v>=85.0).unwrap_or(false)
  }){
   add("Zweryfikuj temperatury sprzętu","Odczyt ACPI wskazuje podwyższoną temperaturę. Potwierdź wynik niezależnym monitorem, ponieważ ACPI może podawać niedokładne wartości.");
  }
  if name=="Karty sieciowe" && lower.contains("disconnected"){
   add("Sprawdź nieaktywne karty sieciowe","Jedna z kart sieciowych jest rozłączona. Jeśli z niej korzystasz, sprawdź kabel, zasilanie i sterownik; NEXUS nie zmienia ustawień sieci automatycznie.");
  }
  if name=="Autostart" {
   let count=detail.split("Wpisy autostartu:").nth(1).and_then(|v|v.trim().split_whitespace().next()).and_then(|v|v.parse::<usize>().ok());
   if count.map(|v|v>=8).unwrap_or(false){
    add("Przejrzyj programy uruchamiane z systemem","Wykryto co najmniej 8 wpisów autostartu. Sprawdź, które aplikacje naprawdę muszą uruchamiać się razem z Windowsem. Nie wyłączaj składników sterowników, zabezpieczeń ani kopii zapasowych.");
   }
  }
  if name=="Plan zasilania" && (lower.contains("balanced")||lower.contains("zrównoważony")){
   should_add_power_plan=true;
  }
  if name=="Game Mode i Game DVR" && (detail.contains("GameDVR_Enabled=1")||detail.contains("AutoGameModeEnabled=0")||detail.contains("AllowAutoGameMode=0")){
   should_add_gaming_mode=true;
  }
  if name=="Akceleracja myszy" && (detail.contains("MouseSpeed=1")||detail.contains("MouseThreshold1=6")||detail.contains("MouseThreshold2=10")){should_add_mouse=true;}
  if name=="Opóźnienie menu Windows" && detail.split("MenuShowDelay=").nth(1).and_then(|v|v.trim().parse::<u32>().ok()).map(|v|v>100).unwrap_or(false){should_add_menu_delay=true;}
  if name=="RAM i dostępna pamięć" {
   let free=detail.split("wolne:").nth(1).and_then(|v|v.trim().split_whitespace().next()).and_then(|v|v.parse::<f64>().ok());
   let total=detail.split("RAM:").nth(1).and_then(|v|v.trim().split_whitespace().next()).and_then(|v|v.parse::<f64>().ok());
   if let (Some(f),Some(t))=(free,total){
    if t>0.0 && f/t<0.15{
     add("Sprawdź aplikacje zużywające pamięć RAM","Podczas skanu dostępne było mniej niż 15% pamięci RAM. Sprawdź Menedżer zadań i zamknij tylko aplikacje, których nie używasz. Nie stosuj automatycznych „RAM cleanerów”.");
    }
   }
  }
  if name=="Defender i Windows Update" && detail.to_lowercase().contains("stopped"){
   add("Sprawdź usługę Windows Update","Usługa Windows Update wygląda na zatrzymaną. Sprawdź, czy aktualizacje systemu działają prawidłowo; nie wyłączaj tej usługi na stałe.");
  }
 }
 drop(add);
 if should_add_menu_delay && !out.iter().any(|c|c.name=="Skróć opóźnienie menu Windows"){out.push(Change{name:"Skróć opóźnienie menu Windows".into(),description:"Ustawia MenuShowDelay na 100 ms dla bieżącego konta. To kosmetyczna zmiana responsywności interfejsu, nie zwiększa FPS. NEXUS zapisze kopię rejestru i zweryfikuje wartość; można ją cofnąć.".into(),kind:ChangeKind::Registry,selected:false});}
 if should_add_mouse && !out.iter().any(|c|c.name=="Wyłącz akcelerację myszy"){
  out.push(Change{name:"Wyłącz akcelerację myszy".into(),description:"Wyłącza systemową akcelerację wskaźnika dla bieżącego konta. Może zmienić odczucie sterowania myszą; nie zwiększa FPS. Zapisuje kopię rejestru i weryfikuje wartości.".into(),kind:ChangeKind::Standard,selected:false});
 }
 if should_add_power_plan && !out.iter().any(|c|c.name=="Włącz plan wysokiej wydajności"){
  out.push(Change{name:"Włącz plan wysokiej wydajności".into(),description:"Automatyczna, odwracalna akcja: zapisze GUID aktualnego planu, przełączy Windows na Wysoka wydajność i sprawdzi aktywny GUID. Może zwiększyć pobór energii i temperatury; nie gwarantuje wzrostu FPS.".into(),kind:ChangeKind::Standard,selected:false});
 }
 if should_add_gaming_mode && !out.iter().any(|c|c.name=="Włącz Gaming Mode"){
  out.push(Change{name:"Włącz Gaming Mode".into(),description:"Automatyczna akcja: włączy Windows Game Mode i wyłączy Game DVR dla bieżącego konta. NEXUS zapisze kopię rejestru, zastosuje zmiany i odczyta każdą wartość kontrolnie. Game DVR może odpowiadać za nagrywanie w tle.".into(),kind:ChangeKind::Registry,selected:false});
 }
 out
}

fn agreement_file()->std::path::PathBuf{
 let base=std::env::var_os("APPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
 base.join("NEXUS-OPTIMIZER").join("agreement.accepted")
}
fn agreement_was_accepted()->bool{std::fs::read_to_string(agreement_file()).map(|v|v.trim()=="1.3").unwrap_or(false)}
fn save_agreement_acceptance()->std::io::Result<()>{
 let path=agreement_file();
 if let Some(parent)=path.parent(){std::fs::create_dir_all(parent)?;}
 std::fs::write(path,"1.3\n")?;
 Ok(())
}
