# Skrypty Biblioteki i Zaleceń NEXUS. Program wbudowuje ten plik, pokazuje skrypt i uruchamia dokładnie to, co pokazał.
# #@ id rodzaj [admin] [pick] [slow]   rodzaj: check (odczyt), change (zmiana), open (otwiera okno), restart
# Skrypt check ocenia sam: Ok 'tekst' albo Bad 'tekst' 'id naprawy' (albo 'tweak:id').
# #n nazwa   #t pozycja Biblioteki   #r zalecenie Smart Scan   #d opis   #s szacowany czas w sekundach   #w ostrzeżenie   #include pomocnik   #undo cofanie
# #@include nazwa: wspólne funkcje, dołączane do skryptu przed pokazaniem i uruchomieniem

#@include undo
# Zapamiętuje stan sprzed zmiany. Pierwszy zapis zostaje, żeby cofanie wróciło do początku.
function Read-Undo {
    if (-not (Test-Path $undoFile)) { throw 'Nie ma zapisanego stanu do cofnięcia.' }
    ConvertFrom-Json (Get-Content $undoFile -Raw -Encoding UTF8)
}
function Add-Undo($item) {
    $list = @()
    if (Test-Path $undoFile) { $list = @(Read-Undo | ForEach-Object { $_ }) }
    if (@($list | ForEach-Object { $_.key }) -contains $item.key) { return }
    New-Item -ItemType Directory -Force (Split-Path $undoFile) | Out-Null
    ConvertTo-Json -InputObject @($list + [pscustomobject]$item) -Depth 5 | Set-Content $undoFile -Encoding UTF8
}
#@include smb1
# Włączone części SMB 1. Klient i serwer to osobne funkcje Windows.
function Get-Smb1 {
    foreach ($n in 'SMB1Protocol', 'SMB1Protocol-Client', 'SMB1Protocol-Server', 'SMB1Protocol-Deprecation') {
        if ("$((Get-WindowsOptionalFeature -Online -FeatureName $n -ErrorAction SilentlyContinue).State)" -in 'Enabled', 'EnablePending') { $n }
        elseif ($n -eq 'SMB1Protocol') { return }
    }
}
#@include reg
# Ustawia wartość rejestru i zapamiętuje poprzednią.
function Set-Reg($path, $name, $value, $type = 'DWord') {
    $key = Get-Item -LiteralPath $path -ErrorAction SilentlyContinue
    $had = $key -and ($key.GetValueNames() -contains $name)
    $item = @{ key = "$path|$name"; path = $path; name = $name; had = [bool]$had }
    if ($had) { $item.value = $key.GetValue($name); $item.type = "$($key.GetValueKind($name))" }
    Add-Undo $item
    if (-not $key) { New-Item -Path $path -Force | Out-Null }
    New-ItemProperty -LiteralPath $path -Name $name -Value $value -PropertyType $type -Force | Out-Null
    if ((Get-Item -LiteralPath $path).GetValue($name) -ne $value) { throw "Windows nie zapisał wartości $name." }
}
function Restore-Reg {
    foreach ($i in (Read-Undo)) {
        if ($i.had) { New-ItemProperty -LiteralPath $i.path -Name $i.name -Value $i.value -PropertyType $i.type -Force | Out-Null }
        else { Remove-ItemProperty -LiteralPath $i.path -Name $i.name -ErrorAction SilentlyContinue }
        "Przywrócono: $($i.name)"
    }
}
#@include pick
# Okno z listą. Zwraca tylko to, co zaznaczysz; Anuluj niczego nie zmienia.
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
function Select-Items($title, $items, $label) {
    $items = @($items)
    if (-not $items.Count) { return }
    $f = New-Object Windows.Forms.Form -Property @{ Text = "NEXUS: $title"; Width = 720; Height = 540; StartPosition = 'CenterScreen'; TopMost = $true; BackColor = '#1b1d2a'; ForeColor = 'White'; Font = (New-Object Drawing.Font 'Segoe UI', 10) }
    $l = New-Object Windows.Forms.CheckedListBox -Property @{ Dock = 'Fill'; CheckOnClick = $true; BackColor = '#10121b'; ForeColor = 'White'; BorderStyle = 'None'; IntegralHeight = $false; HorizontalScrollbar = $true }
    foreach ($i in $items) { [void]$l.Items.Add([string](& $label $i)) }
    $p = New-Object Windows.Forms.FlowLayoutPanel -Property @{ Dock = 'Bottom'; Height = 50; FlowDirection = 'RightToLeft'; Padding = 6 }
    $ok = New-Object Windows.Forms.Button -Property @{ Text = 'Wykonaj'; DialogResult = 'OK'; Width = 120; Height = 32; FlatStyle = 'Flat'; BackColor = '#0a84ff' }
    $no = New-Object Windows.Forms.Button -Property @{ Text = 'Anuluj'; DialogResult = 'Cancel'; Width = 120; Height = 32; FlatStyle = 'Flat' }
    $p.Controls.AddRange(@($ok, $no)); $f.Controls.AddRange(@($l, $p)); $f.CancelButton = $no
    if ($f.ShowDialog() -eq 'OK') { foreach ($n in $l.CheckedIndices) { $items[$n] } }
}
#@include cs2
# Ustawienia CS2 ostatnio używanego konta Steam.
function Get-Cs2File($name) {
    $steam = (Get-ItemProperty 'HKCU:\Software\Valve\Steam' -ErrorAction SilentlyContinue).SteamPath
    if ($steam) { Get-ChildItem "$steam\userdata\*\730\local\cfg\$name" -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 1 }
}
function Get-Cs2Value($file, $name) {
    if ($file -and ((Get-Content $file.FullName -Raw) -match ('"' + [regex]::Escape($name) + '"\s+"([^"]*)"'))) { $Matches[1] }
}
function Set-Cs2Value($file, $name, $value) {
    if (-not $file) { throw 'Nie znaleziono ustawień CS2 na tym komputerze.' }
    if (Get-Process cs2 -ErrorAction SilentlyContinue) { throw 'CS2 działa. Zamknij grę i uruchom skrypt ponownie.' }
    $old = Get-Cs2Value $file $name
    if ($null -eq $old) { throw "W pliku CS2 nie ma ustawienia $name." }
    Add-Undo @{ key = "$($file.FullName)|$name"; path = $file.FullName; name = $name; value = $old }
    Write-Cs2Value $file.FullName $name $value
    "${name}: $old -> $value"
}
function Write-Cs2Value($path, $name, $value) {
    $text = [IO.File]::ReadAllText($path)
    $new = [regex]::Replace($text, '("' + [regex]::Escape($name) + '"\s+")[^"]*(")', { param($m) $m.Groups[1].Value + $value + $m.Groups[2].Value })
    [IO.File]::WriteAllText($path, $new, (New-Object Text.UTF8Encoding $false))
}
function Restore-Cs2 {
    if (Get-Process cs2 -ErrorAction SilentlyContinue) { throw 'CS2 działa. Zamknij grę i uruchom skrypt ponownie.' }
    foreach ($i in (Read-Undo)) { Write-Cs2Value $i.path $i.name $i.value; "Przywrócono $($i.name): $($i.value)" }
}
#@include display
# Odczyt i zmiana trybu ekranu przez Windows (ChangeDisplaySettingsEx).
Add-Type @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class Screens {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    public struct Mode {
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Name;
        public ushort Spec, Driver, Size, Extra; public uint Fields; public int X, Y; public uint Orientation, FixedOutput;
        public short Color, Duplex, YRes, TT, Collate;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Form;
        public ushort LogPixels; public uint Bits, Width, Height, Flags, Hz, I1, I2, I3, I4, R1, R2, PW, PH;
    }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct Device {
        public int Size; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Name;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Text; public uint Flags;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Id;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Key;
    }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplayDevices(string d, uint i, ref Device o, uint f);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettings(string d, int i, ref Mode m);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettingsEx(string d, ref Mode m, IntPtr h, uint f, IntPtr l);
    static Mode Blank() { var m = new Mode(); m.Size = (ushort)Marshal.SizeOf(typeof(Mode)); return m; }
    static Device Dev(string d, uint i, uint f) { var o = new Device(); o.Size = Marshal.SizeOf(typeof(Device)); if (!EnumDisplayDevices(d, i, ref o, f)) o.Name = null; return o; }
    public static string[] Active() { var l = new List<string>(); for (uint i = 0; ; i++) { var d = Dev(null, i, 0); if (d.Name == null) break; if ((d.Flags & 1) != 0) l.Add(d.Name); } return l.ToArray(); }
    public static string MonitorId(string s) { return Dev(s, 0, 1).Id ?? ""; }
    public static string Adapter(string s) { for (uint i = 0; ; i++) { var d = Dev(null, i, 0); if (d.Name == null) return ""; if (d.Name == s) return d.Text ?? ""; } }
    public static Mode Now(string s) { var m = Blank(); EnumDisplaySettings(s, -1, ref m); return m; }
    public static Mode[] All(string s) { var l = new List<Mode>(); var m = Blank(); for (int i = 0; EnumDisplaySettings(s, i, ref m); i++) { l.Add(m); m = Blank(); } return l.ToArray(); }
    public static int Set(string s, uint w, uint h, uint hz, bool test) { var m = Now(s); m.Width = w; m.Height = h; m.Hz = hz; m.Fields = 0x580000; return ChangeDisplaySettingsEx(s, ref m, IntPtr.Zero, test ? 2u : 1u, IntPtr.Zero); }
}
'@
function Get-NativeSize($screen) {
    $id = ([Screens]::MonitorId($screen) -replace '^\\\\\?\\', '' -replace '#\{.*$', '') -replace '#', '\'
    $m = Get-CimInstance -Namespace root/wmi WmiMonitorListedSupportedSourceModes -ErrorAction SilentlyContinue | Where-Object { $id -and $_.InstanceName -like "$id*" } | Select-Object -First 1
    if ($m) { $m.MonitorSourceModes[$m.PreferredMonitorSourceModeIndex] }
}
function Set-Screen($screen, $w, $h, $hz) {
    $old = [Screens]::Now($screen)
    if ($old.Width -eq $w -and $old.Height -eq $h -and $old.Hz -eq $hz) { "${screen}: już ustawione ${w}x$h, $hz Hz"; return }
    if ([Screens]::Set($screen, $w, $h, $hz, $true) -ne 0) { "${screen}: monitor nie przyjmuje ${w}x$h, $hz Hz"; return }
    Add-Undo @{ key = $screen; w = $old.Width; h = $old.Height; hz = $old.Hz }
    [void][Screens]::Set($screen, $w, $h, $hz, $false)
    # bez odpowiedzi w 15 sekund obraz sam wraca do poprzedniego
    $answer = (New-Object -ComObject WScript.Shell).Popup("Widzisz prawidłowy obraz? Bez odpowiedzi wrócimy do poprzedniego ustawienia za 15 sekund.", 15, 'NEXUS', 4 + 32 + 4096)
    if ($answer -ne 6) { [void][Screens]::Set($screen, $old.Width, $old.Height, $old.Hz, $false); "${screen}: wrócono do $($old.Width)x$($old.Height), $($old.Hz) Hz"; return }
    "${screen}: $($old.Width)x$($old.Height), $($old.Hz) Hz -> ${w}x$h, $hz Hz"
}
function Restore-Screens { foreach ($i in (Read-Undo)) { [void][Screens]::Set($i.key, $i.w, $i.h, $i.hz, $false); "$($i.key): $($i.w)x$($i.h), $($i.hz) Hz" } }
#@include audio
# Mikrofon domyślny i jego głośność przez Windows Core Audio.
Add-Type @'
using System; using System.Runtime.InteropServices;
[ComImport, Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IDevices { int F0(); [PreserveSig] int GetDefault(int flow, int role, out IDevice d); }
[ComImport, Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IDevice { [PreserveSig] int Activate(ref Guid id, int ctx, IntPtr p, [MarshalAs(UnmanagedType.IUnknown)] out object o); int F1(); [PreserveSig] int GetId([MarshalAs(UnmanagedType.LPWStr)] out string id); }
[ComImport, Guid("5CDF2C82-841E-4546-9722-0CF74078229A"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IVolume { int F0(); int F1(); int F2(); int F3(); [PreserveSig] int Set(float v, ref Guid c); int F5(); [PreserveSig] int Get(out float v); int F7(); int F8(); int F9(); int F10(); [PreserveSig] int SetMute(bool m, ref Guid c); [PreserveSig] int GetMute(out bool m); }
[ComImport, Guid("f8679f50-850a-41cf-9c72-430f290290c8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IPolicy { int F0(); int F1(); int F2(); int F3(); int F4(); int F5(); int F6(); int F7(); int F8(); int F9(); [PreserveSig] int SetDefault([MarshalAs(UnmanagedType.LPWStr)] string id, int role); }
[ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")] class Devices { }
[ComImport, Guid("870af99c-171d-4f9e-af0d-e63df40c2bc9")] class Policy { }
public static class Mic {
    static IDevice Def(int role) { IDevice d; if (((IDevices)new Devices()).GetDefault(1, role, out d) != 0) throw new Exception("Windows nie widzi mikrofonu."); return d; }
    static IVolume Vol() { object o; var g = typeof(IVolume).GUID; Marshal.ThrowExceptionForHR(Def(0).Activate(ref g, 23, IntPtr.Zero, out o)); return (IVolume)o; }
    public static string Id(int role) { string s; Marshal.ThrowExceptionForHR(Def(role).GetId(out s)); return s; }
    public static void Use(string id, int role) { Marshal.ThrowExceptionForHR(((IPolicy)new Policy()).SetDefault(id, role)); }
    public static float Level { get { float v; Marshal.ThrowExceptionForHR(Vol().Get(out v)); return v; } set { var g = Guid.Empty; Marshal.ThrowExceptionForHR(Vol().Set(value, ref g)); } }
    public static bool Muted { get { bool m; Marshal.ThrowExceptionForHR(Vol().GetMute(out m)); return m; } set { var g = Guid.Empty; Marshal.ThrowExceptionForHR(Vol().SetMute(value, ref g)); } }
}
'@
function Get-Mics { Get-PnpDevice -Class AudioEndpoint -PresentOnly -Status OK | Where-Object InstanceId -like '*{0.0.1.*' | Select-Object FriendlyName, @{ n = 'Id'; e = { ($_.InstanceId -replace '^SWD\\MMDEVAPI\\', '').ToLower() } } }
function Get-MicName($id) { $m = Get-Mics | Where-Object Id -eq "$id".ToLower(); if ($m) { $m.FriendlyName } else { $id } }
#@include heat
# Próbka temperatur i taktowania. Obciążenie procesora jest opcjonalne i krótkie.
function Get-Heat($seconds, [switch]$load) {
    $jobs = @()
    if ($load) {
        # osobne procesy, po jednym na wątek procesora; same kończą po wyznaczonym czasie
        $code = "`$e=(Get-Date).AddSeconds($seconds); while((Get-Date) -lt `$e){ for(`$i=0;`$i -lt 200000;`$i++){ `$x=[math]::Sqrt(`$i) } }"
        $jobs = 1..[Environment]::ProcessorCount | ForEach-Object { Start-Process powershell.exe -ArgumentList '-NoProfile', '-Command', $code -WindowStyle Hidden -PassThru }
    }
    $smi = Get-Command nvidia-smi.exe -ErrorAction SilentlyContinue
    $end = (Get-Date).AddSeconds($seconds); $out = @()
    try {
        while ((Get-Date) -lt $end) {
            $c = Get-CimInstance Win32_PerfFormattedData_Counters_ProcessorInformation -Filter "Name='_Total'" -ErrorAction SilentlyContinue
            $g = if ($smi) { (& $smi.Source '--query-gpu=temperature.gpu,fan.speed,clocks.gr,power.draw' '--format=csv,noheader,nounits' 2>$null | Select-Object -First 1) -split ',\s*' }
            $out += [pscustomobject]@{ CpuPerf = [int]$c.PercentProcessorPerformance; CpuLimit = [int]$c.PercentPerformanceLimit; CpuLoad = [int]$c.PercentProcessorTime; GpuTemp = $g[0] -as [double]; GpuFan = $g[1] -as [double]; GpuClock = $g[2] -as [double]; GpuPower = $g[3] -as [double] }
            Start-Sleep -Milliseconds 700
        }
    } finally { $jobs | Where-Object { -not $_.HasExited } | Stop-Process -Force -ErrorAction SilentlyContinue }
    $out
}
function Show-Heat($s) {
    if ($s[0].GpuTemp) { "Karta graficzna: max $(($s | Measure-Object GpuTemp -Maximum).Maximum) C, wentylator do $(($s | Measure-Object GpuFan -Maximum).Maximum) %, zegar do $(($s | Measure-Object GpuClock -Maximum).Maximum) MHz, pobór do $(($s | Measure-Object GpuPower -Maximum).Maximum) W" }
    else { 'Karta graficzna: brak odczytu (działa tylko z kartami NVIDIA).' }
    $t = Get-CimInstance -Namespace root/wmi MSAcpi_ThermalZoneTemperature -ErrorAction SilentlyContinue | ForEach-Object { [math]::Round($_.CurrentTemperature / 10 - 273.15) }
    if ($t) { "Strefy termiczne płyty: $($t -join ', ') C" } else { 'Temperatury procesora Windows tu nie udostępnia.' }
    $limit = ($s | Measure-Object CpuLimit -Minimum).Minimum
    "Procesor: wydajność do $(($s | Measure-Object CpuPerf -Maximum).Maximum) % bazowej, limit $limit %"
    if ($limit -lt 100) { 'Uwaga: Windows ogranicza procesor. Zwykle przez temperaturę albo zasilanie.' } else { 'Procesor nie jest ograniczany.' }
}
#@include driver
# Szuka w Windows Update nowszego sterownika wybranej klasy i go instaluje.
function Install-Drivers($classes) {
    Get-CimInstance Win32_PnPSignedDriver | Where-Object { $classes -contains $_.DeviceClass -and $_.DriverProviderName -ne 'Microsoft' } | ForEach-Object { "Teraz: $($_.DeviceName), wersja $($_.DriverVersion)" }
    $session = New-Object -ComObject Microsoft.Update.Session
    $found = $session.CreateUpdateSearcher().Search("IsInstalled=0 and Type='Driver'").Updates
    $list = New-Object -ComObject Microsoft.Update.UpdateColl
    foreach ($u in $found) { if ($classes -contains '*' -or $classes -contains $u.DriverClass) { if (-not $u.EulaAccepted) { "Pominięto, wymaga zgody na licencję: $($u.Title)" } else { [void]$list.Add($u) } } }
    if (-not $list.Count) { 'Windows Update nie ma nowszego sterownika.'; return }
    try { Checkpoint-Computer -Description 'NEXUS: sterownik' -RestorePointType DEVICE_DRIVER_INSTALL -WarningAction SilentlyContinue; 'Utworzono punkt przywracania.' } catch { throw "Bez punktu przywracania nie instaluję sterownika: $($_.Exception.Message)" }
    $d = $session.CreateUpdateDownloader(); $d.Updates = $list; [void]$d.Download()
    $i = $session.CreateUpdateInstaller(); $i.Updates = $list; $r = $i.Install()
    for ($n = 0; $n -lt $list.Count; $n++) { "$($list.Item($n).Title): $(if ($r.GetUpdateResult($n).ResultCode -eq 2) { 'zainstalowano' } else { 'nie udało się' })" }
    if ($r.RebootRequired) { 'Uruchom komputer ponownie.' }
}
#@include close
# Prosi programy o zamknięcie, tak jak kliknięcie X. Niezapisana praca wywoła zwykłe pytanie programu.
function Close-Apps($processes) {
    foreach ($p in $processes) {
        $name = $p.ProcessName
        if ($p.CloseMainWindow()) { if ($p.WaitForExit(5000)) { "Zamknięto: $name" } else { "Jeszcze działa (może pyta o zapis): $name" } }
        else { "Nie ma okna do zamknięcia: $name" }
    }
}
function Get-WindowApps { Get-Process | Where-Object { $_.MainWindowHandle -ne 0 -and $_.MainWindowTitle -and $_.ProcessName -notin 'nexus-optimizer', 'explorer', 'ApplicationFrameHost', 'TextInputHost', 'SystemSettings', 'powershell' } }

#@ restore_point change admin
#s 40
#n Utwórz punkt przywracania
#t Punkt przywracania przed większymi zmianami
#t Utwórz punkt przywracania przed aktualizacją
#d Włącza Ochronę systemu na dysku Windows, jeśli jest wyłączona, i tworzy punkt przywracania.
Enable-ComputerRestore -Drive "$env:SystemDrive\"
$before = @(Get-ComputerRestorePoint -ErrorAction SilentlyContinue | ForEach-Object SequenceNumber)
Checkpoint-Computer -Description 'NEXUS Optimizer' -RestorePointType MODIFY_SETTINGS -WarningAction SilentlyContinue
$point = Get-ComputerRestorePoint | Sort-Object SequenceNumber -Descending | Select-Object -First 1
if (-not $point -or $before -contains $point.SequenceNumber) { throw 'Windows nie utworzył nowego punktu. Pozwala na jeden na 24 godziny.' }
"Utworzono punkt nr $($point.SequenceNumber): $($point.Description)"

#@ startup_pick change pick
#s 2
#n Wyłącz programy z autostartu
#t Usuń zbędne aplikacje z autostartu
#t Usuń nieużywane aplikacje z autostartu
#t Wyłącz autostart niepotrzebnych aplikacji
#r Przejrzyj programy uruchamiane z systemem
#d Pokazuje programy startujące z Twoim kontem i wyłącza te, które zaznaczysz.
#include undo
#include pick
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$run = Get-Item $key -ErrorAction SilentlyContinue
$apps = @(if ($run) { $run.GetValueNames() | Where-Object { $_ } | ForEach-Object { [pscustomobject]@{ Name = $_; Command = $run.GetValue($_, $null, 'DoNotExpandEnvironmentNames'); Type = "$($run.GetValueKind($_))" } } })
if (-not $apps.Count) { 'Brak programów w autostarcie tego konta.'; exit }
$chosen = @(Select-Items 'co ma się nie uruchamiać z Windows' $apps { param($a) "$($a.Name)   $($a.Command)" })
foreach ($a in $chosen) {
    Add-Undo @{ key = $a.Name; command = $a.Command; type = $a.Type }
    Remove-ItemProperty $key -Name $a.Name
    "Wyłączono z autostartu: $($a.Name)"
}
if (-not $chosen.Count) { 'Niczego nie zmieniono.' }
#undo
#include undo
foreach ($i in (Read-Undo)) {
    New-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name $i.key -Value $i.command -PropertyType $i.type -Force | Out-Null
    "Przywrócono: $($i.key)"
}

#@ cs2_fullscreen change
#s 1
#t Włącz pełny ekran, jeśli gra go obsługuje
#d Włącza pełny ekran w ustawieniach CS2. Zamknij wcześniej grę.
#w Steam Cloud może przywrócić stare ustawienia, jeśli gra była ostatnio włączona na innym komputerze.
#include undo
#include cs2
Set-Cs2Value (Get-Cs2File 'cs2_video.txt') 'setting.fullscreen' '1'
#undo
#include undo
#include cs2
Restore-Cs2

#@ cs2_fps_set change
#s 2
#n Dopasuj limit FPS w CS2
#t Dopasuj limit FPS do odświeżania monitora
#d Ustawia limit FPS w CS2 o 3 niższy niż odświeżanie, jak zaleca się przy G-SYNC i FreeSync. Zamknij wcześniej grę.
#w W rozgrywkach turniejowych wielu graczy woli brak limitu. Możesz to cofnąć.
#include undo
#include cs2
$hz = (Get-CimInstance Win32_VideoController | Measure-Object CurrentRefreshRate -Maximum).Maximum
if ($hz -lt 60) { throw 'Windows nie podał odświeżania ekranu.' }
Set-Cs2Value (Get-Cs2File 'cs2_machine_convars.vcfg') 'fps_max' "$($hz - 3)"
#undo
#include undo
#include cs2
Restore-Cs2

#@ launchers_close change pick
#s 5
#t Zamknij zbędne launchery przed grą
#d Pokazuje działające launchery i zamyka te, które zaznaczysz.
#include pick
#include close
$names = 'EpicGamesLauncher', 'Battle.net', 'EADesktop', 'UbisoftConnect', 'upc', 'GalaxyClient', 'RiotClientUx', 'Playnite.DesktopApp', 'RockstarLauncher', 'XboxPcApp', 'steamwebhelper'
$apps = @(Get-Process -Name $names -ErrorAction SilentlyContinue | Where-Object MainWindowHandle -ne 0)
if (-not $apps.Count) { 'Nie działa żaden launcher z otwartym oknem.'; exit }
$chosen = @(Select-Items 'które launchery zamknąć' $apps { param($a) "$($a.ProcessName)   $($a.MainWindowTitle)" })
if ($chosen.Count) { Close-Apps $chosen } else { 'Niczego nie zamknięto.' }

#@ driver_gpu change admin
#s 240
#n Zaktualizuj sterownik karty graficznej
#t Zaktualizuj sterownik GPU ze źródła producenta
#d Instaluje nowszy sterownik karty graficznej z Windows Update. Wcześniej tworzy punkt przywracania.
#w Ekran może na chwilę zgasnąć. Windows Update bywa starszy niż strona producenta.
#include driver
Install-Drivers 'Display'

#@ driver_net change admin
#s 120
#t Zaktualizuj sterownik karty sieciowej
#d Instaluje nowszy sterownik sieci z Windows Update. Wcześniej tworzy punkt przywracania.
#w Połączenie może się na chwilę przerwać.
#include driver
Install-Drivers 'Net'

#@ driver_audio change admin
#s 120
#t Zaktualizuj sterownik audio
#d Instaluje nowszy sterownik dźwięku z Windows Update. Wcześniej tworzy punkt przywracania.
#include driver
Install-Drivers 'MEDIA'

#@ pcie_power change
#s 2
#t Ustaw właściwy tryb zasilania GPU
#d Wyłącza oszczędzanie energii złącza karty graficznej (PCI Express) przy pracy z gniazdka.
#w Komputer może zużywać trochę więcej prądu w spoczynku.
#include undo
$sub = '501a4d13-42af-4429-9fd1-a8218c268e20'; $set = 'ee12f906-d277-404b-b6da-e5fa1a576df5'
$plan = [regex]::Match((powercfg /getactivescheme), '[0-9a-f-]{36}').Value
function Read-Aspm { $v = [regex]::Matches((powercfg /q $plan $sub $set | Out-String), '0x[0-9a-f]{8}'); if ($v.Count -lt 2) { throw 'Ten komputer nie ma tego ustawienia.' }; [Convert]::ToInt32($v[$v.Count - 2].Value, 16) }
$old = Read-Aspm
if ($old -eq 0) { 'Już wyłączone, nic nie zmieniono.'; exit }
Add-Undo @{ key = $plan; value = $old }
powercfg /setacvalueindex $plan $sub $set 0
powercfg /setactive $plan
if ((Read-Aspm) -ne 0) { throw 'Windows nie zapisał ustawienia.' }
'Wyłączono oszczędzanie energii PCI Express.'
#undo
#include undo
foreach ($i in (Read-Undo)) {
    powercfg /setacvalueindex $i.key 501a4d13-42af-4429-9fd1-a8218c268e20 ee12f906-d277-404b-b6da-e5fa1a576df5 ([int]$i.value)
    if ((powercfg /getactivescheme) -match $i.key) { powercfg /setactive $i.key }
    "Przywrócono poziom $($i.value)."
}

#@ nic_power_off change admin
#s 8
#t Wyłącz oszczędzanie energii karty sieciowej
#d Windows nie usypia karty sieciowej, a karta przewodowa nie zwalnia w spoczynku (Energy Efficient Ethernet, Green Ethernet). Pomaga, gdy internet się rozłącza albo ping skacze.
#w Internet zniknie na kilka sekund. Nie uruchamiaj podczas gry ani pobierania.
#include undo
$words = '*EEE', 'EEELinkAdvertisement', 'AdvancedEEE', 'EnableGreenEthernet', 'GreenEthernet', 'PowerSavingMode', 'ULPMode'
$a = @(Get-NetAdapter -Physical | Where-Object { "$($_.Status)" -eq 'Up' })
if (-not $a.Count) { throw 'Nie znaleziono podłączonej karty sieciowej.' }
$restart = @()
foreach ($n in $a) {
    # pole Zezwalaj komputerowi na wyłączanie tego urządzenia w Menedżerze urządzeń
    $pm = @(Get-CimInstance -Namespace root\wmi -ClassName MSPower_DeviceEnable -ErrorAction SilentlyContinue | Where-Object { $_.InstanceName.StartsWith($n.PnPDeviceID, 'OrdinalIgnoreCase') }) | Select-Object -First 1
    if ($pm -and $pm.Enable) {
        Add-Undo @{ key = "$($n.Name)|pm"; name = $n.Name; kind = 'pm'; id = $pm.InstanceName }
        Set-CimInstance -InputObject $pm -Property @{ Enable = $false }
        "Windows nie usypia już karty: $($n.Name)"
    }
    foreach ($p in @(Get-NetAdapterAdvancedProperty -Name $n.Name -AllProperties -ErrorAction SilentlyContinue | Where-Object { $_.RegistryKeyword -in $words -and "$($_.RegistryValue)" -ne '0' })) {
        Add-Undo @{ key = "$($n.Name)|$($p.RegistryKeyword)"; name = $n.Name; kind = 'adv'; word = $p.RegistryKeyword; value = "$($p.RegistryValue)" }
        Set-NetAdapterAdvancedProperty -Name $n.Name -RegistryKeyword $p.RegistryKeyword -RegistryValue 0 -NoRestart
        $restart += $n.Name
        "Wyłączono $($p.DisplayName): $($n.Name)"
    }
}
if (-not (Test-Path $undoFile)) { 'Już wyłączone, nic nie zmieniono.'; exit }
foreach ($name in ($restart | Select-Object -Unique)) { Restart-NetAdapter -Name $name -Confirm:$false }
for ($i = 0; $i -lt 15 -and -not (Get-NetRoute -DestinationPrefix '0.0.0.0/0' -ErrorAction SilentlyContinue); $i++) { Start-Sleep 1 }
#undo
#include undo
$restart = @()
foreach ($i in (Read-Undo)) {
    if ($i.kind -eq 'pm') { Get-CimInstance -Namespace root\wmi -ClassName MSPower_DeviceEnable | Where-Object { $_.InstanceName -eq $i.id } | Set-CimInstance -Property @{ Enable = $true } }
    else { Set-NetAdapterAdvancedProperty -Name $i.name -RegistryKeyword $i.word -RegistryValue $i.value -NoRestart; $restart += $i.name }
    "Przywrócono: $($i.name)"
}
foreach ($name in ($restart | Select-Object -Unique)) { Restart-NetAdapter -Name $name -Confirm:$false }

#@ usb_suspend_off change
#s 2
#t Wyłącz usypianie portów USB
#d Windows nie usypia urządzeń USB przy pracy z gniazdka. Pomaga, gdy myszka, klawiatura albo słuchawki na chwilę się rozłączają.
#w Komputer może zużywać trochę więcej prądu w spoczynku.
#include undo
$sub = '2a737441-1930-4402-8d77-b2bebba308a3'; $set = '48e6b7a6-50f5-4782-a5d4-53bb8f07e226'
$plan = [regex]::Match((powercfg /getactivescheme), '[0-9a-f-]{36}').Value
function Read-Usb { $v = [regex]::Matches((powercfg /q $plan $sub $set | Out-String), '0x[0-9a-f]{8}'); if ($v.Count -lt 2) { throw 'Ten komputer nie ma tego ustawienia.' }; [Convert]::ToInt32($v[$v.Count - 2].Value, 16) }
$old = Read-Usb
if ($old -eq 0) { 'Już wyłączone, nic nie zmieniono.'; exit }
Add-Undo @{ key = $plan; value = $old }
powercfg /setacvalueindex $plan $sub $set 0
powercfg /setactive $plan
if ((Read-Usb) -ne 0) { throw 'Windows nie zapisał ustawienia.' }
'Wyłączono usypianie portów USB.'
#undo
#include undo
foreach ($i in (Read-Undo)) {
    powercfg /setacvalueindex $i.key 2a737441-1930-4402-8d77-b2bebba308a3 48e6b7a6-50f5-4782-a5d4-53bb8f07e226 ([int]$i.value)
    if ((powercfg /getactivescheme) -match $i.key) { powercfg /setactive $i.key }
    'Przywrócono usypianie portów USB.'
}

#@ gpu_prefs_reset change
#s 1
#n Przywróć ustawienia grafiki programów
#t Przywróć domyślne ustawienia sterownika po problemach
#d Usuwa ustawienia karty graficznej zapisane w Windows dla poszczególnych programów. Panelu NVIDIA i AMD nie zmienia.
#include undo
$path = 'HKCU:\Software\Microsoft\DirectX\UserGpuPreferences'
$key = Get-Item $path -ErrorAction SilentlyContinue
$names = @(if ($key) { $key.GetValueNames() | Where-Object { $_ -and $_ -ne 'DirectXUserGlobalSettings' } })
if (-not $names.Count) { 'Windows nie ma zapisanych ustawień dla programów.'; exit }
foreach ($n in $names) { Add-Undo @{ key = $n; value = $key.GetValue($n) }; Remove-ItemProperty -LiteralPath $path -Name $n; "Usunięto: $n" }
#undo
#include undo
foreach ($i in (Read-Undo)) { New-ItemProperty -LiteralPath 'HKCU:\Software\Microsoft\DirectX\UserGpuPreferences' -Name $i.key -Value $i.value -PropertyType String -Force | Out-Null; "Przywrócono: $($i.key)" }

#@ bios_restart restart admin
#s 60
#n Uruchom komputer do BIOS-u
#t Sprawdź profil pamięci w BIOS
#t Przywróć domyślne ustawienia po niestabilnym OC
#r Sprawdź profil XMP/EXPO pamięci RAM
#r Włącz Resizable BAR
#d Uruchamia komputer ponownie prosto do BIOS-u. Samych ustawień BIOS-u żaden program dla Windows nie zmieni.
#w Moment restartu wybierasz sam. Zapisz pracę. „Cofnij” przerywa odliczanie.
$delay = 60
Get-CimInstance Win32_PhysicalMemory | ForEach-Object { "RAM teraz: $($_.ConfiguredClockSpeed) MT/s, moduł $("$($_.PartNumber)".Trim())" }
shutdown.exe /r /fw /t $delay /c 'NEXUS: ponowne uruchomienie do BIOS-u'
if ($LASTEXITCODE -ne 0) { throw 'Ten komputer nie pozwala wejść do BIOS-u z Windows.' }
New-Item -ItemType Directory -Force (Split-Path $undoFile) | Out-Null
Set-Content $undoFile '[]'
"Komputer uruchomi się do BIOS-u o $((Get-Date).AddSeconds($delay).ToString('HH:mm'))."
'Szukaj: XMP / EXPO (RAM), Resizable BAR albo Load Optimized Defaults (reset).'
#undo
shutdown.exe /a
if ($LASTEXITCODE -eq 0) { 'Ponowne uruchomienie anulowane.' } else { 'Nie było czego anulować.' }

#@ memtest restart admin
#s 2
#n Zaplanuj test pamięci
#t Przetestuj pamięć narzędziem diagnostycznym
#d Włącza test pamięci Windows przy następnym uruchomieniu komputera. Trwa zwykle kilkanaście minut.
#w Test ruszy dopiero, gdy sam uruchomisz komputer ponownie. Wynik pokaże się po zalogowaniu.
bcdedit.exe /bootsequence '{memdiag}' | Out-Null
if ($LASTEXITCODE -ne 0) { throw 'Windows nie pozwolił zaplanować testu.' }
New-Item -ItemType Directory -Force (Split-Path $undoFile) | Out-Null
Set-Content $undoFile '[]'
'Test pamięci ruszy przy następnym uruchomieniu komputera.'
#undo
bcdedit.exe /deletevalue '{bootmgr}' bootsequence | Out-Null
'Test pamięci odwołany.'

#@ apps_close change pick
#s 5
#n Wybierz programy do zamknięcia
#t Zamknij nieużywane aplikacje
#t Zamknij aplikacje przed testem wydajności
#t Sprawdź aplikacje działające w tle
#r Sprawdź aplikacje zużywające pamięć RAM
#d Pokazuje otwarte programy z użyciem RAM i zamyka te, które zaznaczysz.
#include pick
#include close
$apps = @(Get-WindowApps | Sort-Object WorkingSet64 -Descending)
if (-not $apps.Count) { 'Nie ma otwartych programów do zamknięcia.'; exit }
$chosen = @(Select-Items 'które programy zamknąć' $apps { param($a) "$([math]::Round($a.WorkingSet64 / 1MB)) MB   $($a.ProcessName)   $($a.MainWindowTitle)" })
if ($chosen.Count) { Close-Apps $chosen } else { 'Niczego nie zamknięto.' }

#@ temp_clean change
#s 10
#n Usuń stare pliki tymczasowe
#t Oczyść pliki tymczasowe narzędziem Windows
#r Dysk systemowy zapełnia się
#r Zwolnij miejsce na dysku
#d Usuwa z folderu TEMP pliki starsze niż 7 dni i odświeża pamięć DNS. Plików w użyciu nie rusza.
#w Usuniętych plików nie da się przywrócić.
$old = Get-ChildItem ([IO.Path]::GetTempPath()) -File -Force -ErrorAction SilentlyContinue | Where-Object LastWriteTime -lt (Get-Date).AddDays(-7)
$n = 0; $size = 0
foreach ($f in $old) { $len = $f.Length; try { Remove-Item -LiteralPath $f.FullName -Force; $n++; $size += $len } catch { } }
Clear-DnsClientCache
"Usunięto plików: $n, zwolniono $([math]::Round($size / 1MB, 1)) MB. Pominięto w użyciu: $(@($old).Count - $n)."

#@ bin_empty change
#s 5
#t Opróżnij Kosz po sprawdzeniu zawartości
#d Pokazuje, co jest w Koszu, i pyta, czy go opróżnić.
#w Plików z Kosza nie da się potem przywrócić.
Add-Type -AssemblyName System.Windows.Forms
$items = @((New-Object -ComObject Shell.Application).Namespace(10).Items())
if (-not $items.Count) { 'Kosz jest pusty.'; exit }
$size = ($items | Measure-Object -Property Size -Sum).Sum
$list = ($items | Select-Object -First 12 | ForEach-Object { $_.Name }) -join "`n"
$owner = New-Object Windows.Forms.Form -Property @{ TopMost = $true }
$answer = [Windows.Forms.MessageBox]::Show($owner, "Elementów: $($items.Count), $([math]::Round($size / 1MB)) MB`n`n$list`n`nUsunąć na zawsze?", 'NEXUS: Kosz', 'YesNo', 'Warning')
if ($answer -ne 'Yes') { 'Kosz zostaje bez zmian.'; exit }
Clear-RecycleBin -Force
"Opróżniono Kosz: $($items.Count) elementów."

#@ archive_move change pick
#s 30
#n Przenieś stare duże pliki
#t Przenieś archiwalne pliki na inny nośnik
#d Szuka dużych plików nieużywanych od pół roku i przenosi zaznaczone do wybranego folderu.
#include undo
#include pick
$old = (Get-Date).AddDays(-180)
$dirs = 'MyDocuments', 'MyVideos', 'MyPictures', 'MyMusic' | ForEach-Object { [Environment]::GetFolderPath($_) }
$dirs += "$env:USERPROFILE\Downloads"
$files = @(Get-ChildItem $dirs -Recurse -File -ErrorAction SilentlyContinue | Where-Object { $_.Length -gt 100MB -and $_.LastWriteTime -lt $old -and $_.LastAccessTime -lt $old } | Sort-Object FullName -Unique | Sort-Object Length -Descending | Select-Object -First 200)
if (-not $files.Count) { 'Nie ma plików większych niż 100 MB nieużywanych od pół roku.'; exit }
$chosen = @(Select-Items 'które pliki przenieść' $files { param($f) "$([math]::Round($f.Length / 1MB)) MB   $($f.FullName)" })
if (-not $chosen.Count) { 'Niczego nie przeniesiono.'; exit }
$d = New-Object Windows.Forms.FolderBrowserDialog -Property @{ Description = 'Dokąd przenieść pliki?' }
if ($d.ShowDialog() -ne 'OK') { 'Niczego nie przeniesiono.'; exit }
foreach ($f in $chosen) {
    $to = Join-Path $d.SelectedPath $f.Name
    if (Test-Path -LiteralPath $to) { "Pominięto, taki plik już tam jest: $($f.Name)"; continue }
    Move-Item -LiteralPath $f.FullName -Destination $to
    Add-Undo @{ key = $f.FullName; to = $to }
    "Przeniesiono: $($f.Name)"
}
#undo
#include undo
foreach ($i in (Read-Undo)) {
    if (Test-Path -LiteralPath $i.key) { "Pominięto, plik już istnieje: $($i.key)" }
    else { Move-Item -LiteralPath $i.to -Destination $i.key; "Przywrócono: $($i.key)" }
}

#@ vpn_off change
#s 3
#t Wyłącz VPN tylko jeśli go nie potrzebujesz
#d Rozłącza połączenia VPN ustawione w Windows. Programy VPN innych firm tylko wymienia.
$on = @(Get-VpnConnection -ErrorAction SilentlyContinue | Where-Object ConnectionStatus -eq 'Connected')
foreach ($v in $on) { rasdial.exe $v.Name /disconnect | Out-Null; "Rozłączono: $($v.Name)" }
$other = @(Get-NetAdapter -ErrorAction SilentlyContinue | Where-Object { $_.Status -eq 'Up' -and $_.InterfaceDescription -match 'WireGuard|TAP-|Wintun|OpenVPN|NordLynx|Tailscale|ZeroTier|Hamachi' })
foreach ($a in $other) { "Działa też: $($a.InterfaceDescription). Rozłącz w jego programie." }
if (-not ($on.Count + $other.Count)) { 'Żaden VPN nie jest połączony.' }

#@ router_open open
#s 2
#t Sprawdź ustawienia QoS routera
#d Otwiera panel Twojego routera w przeglądarce. Ustawienia QoS każdy router ma gdzie indziej.
$g = (Get-NetRoute -DestinationPrefix '0.0.0.0/0' | Sort-Object { $_.RouteMetric + $_.InterfaceMetric } | Select-Object -First 1).NextHop
if (-not $g -or $g -eq '0.0.0.0') { throw 'Nie znaleziono adresu routera.' }
Start-Process "http://$g"
"Otwarto http://$g. Szukaj: QoS, Priorytety albo Bandwidth Control."

#@ maker_open open
#s 2
#t Pobieraj sterowniki wyłącznie od producenta
#d Rozpoznaje płytę główną i kartę graficzną i otwiera oficjalne strony ze sterownikami.
$sites = [ordered]@{ 'ASUS' = 'https://www.asus.com/support/'; 'Micro-Star|MSI' = 'https://www.msi.com/support'; 'Gigabyte' = 'https://www.gigabyte.com/Support'; 'ASRock' = 'https://www.asrock.com/support/index.asp'; 'Dell' = 'https://www.dell.com/support'; 'HP|Hewlett' = 'https://support.hp.com/drivers'; 'Lenovo' = 'https://support.lenovo.com'; 'Acer' = 'https://www.acer.com/support'; 'NVIDIA' = 'https://www.nvidia.com/Download/index.aspx'; 'AMD|Radeon' = 'https://www.amd.com/support'; 'Intel' = 'https://www.intel.com/content/www/us/en/download-center/home.html' }
$b = Get-CimInstance Win32_BaseBoard
$parts = @("$($b.Manufacturer) $($b.Product)") + @(Get-CimInstance Win32_VideoController | Where-Object CurrentRefreshRate | ForEach-Object Name)
foreach ($p in $parts) {
    $k = $sites.Keys | Where-Object { $p -match $_ } | Select-Object -First 1
    if ($k) { Start-Process $sites[$k]; "${p}: $($sites[$k])" } else { "${p}: nie znam strony producenta" }
}

#@ driver_backup change admin
#s 60
#t Zapisz kopię pakietów sterowników
#d Kopiuje wszystkie dodatkowe sterowniki do folderu w ProgramData. Niczego w systemie nie zmienia.
$to = "$env:ProgramData\NEXUS-OPTIMIZER\Sterowniki\$(Get-Date -Format yyyy-MM-dd_HHmmss)"
New-Item -ItemType Directory -Force $to | Out-Null
pnputil.exe /export-driver * $to | Out-Null
$n = @(Get-ChildItem $to -Recurse -Filter *.inf).Count
if (-not $n) { throw 'Windows nie zapisał żadnego sterownika.' }
"Zapisano sterowników: $n"
$to

#@ pua_on change admin
#s 3
#t Unikaj automatycznych instalatorów z nieznanych stron
#d Włącza w Microsoft Defender blokowanie niechcianych programów dołączanych do instalatorów.
#include undo
$old = [int](Get-MpPreference).PUAProtection
if ($old -eq 1) { 'Już włączone, nic nie zmieniono.'; exit }
Add-Undo @{ key = 'pua'; value = $old }
Set-MpPreference -PUAProtection Enabled
if ([int](Get-MpPreference).PUAProtection -ne 1) { throw 'Windows nie zapisał ustawienia. Może zarządzać nim inny antywirus.' }
'Włączono blokowanie niechcianych programów.'
#undo
#include undo
foreach ($i in (Read-Undo)) { Set-MpPreference -PUAProtection ([int]$i.value); 'Przywrócono poprzednie ustawienie.' }

#@ protection_on change admin
#s 8
#n Włącz ochronę Windows
#t Nie wyłączaj zabezpieczeń dla wzrostu FPS
#r Sprawdź ochronę Microsoft Defender
#d Włącza ochronę Defendera w czasie rzeczywistym i zaporę we wszystkich sieciach.
$s = Get-MpComputerStatus -ErrorAction SilentlyContinue
if (-not $s -or "$($s.AMRunningMode)" -notmatch 'Normal') { 'Defender nie jest głównym antywirusem, więc jego ustawienia zostają.' }
elseif ($s.RealTimeProtectionEnabled) { 'Ochrona w czasie rzeczywistym już działa.' }
else {
    Set-MpPreference -DisableRealtimeMonitoring $false
    Start-Sleep 3
    if ((Get-MpComputerStatus).RealTimeProtectionEnabled) { 'Włączono ochronę w czasie rzeczywistym.' } else { 'Defender nie włączył ochrony. Sprawdź Zabezpieczenia Windows.' }
}
foreach ($p in Get-NetFirewallProfile) { if ("$($p.Enabled)" -eq 'True') { "Zapora, $($p.Name): już działa." } else { Set-NetFirewallProfile -Name $p.Name -Enabled True; "Zapora, $($p.Name): włączono." } }

#@ defender_update change
#s 45
#n Zaktualizuj definicje wirusów
#t Zaktualizuj definicje Defendera
#d Pobiera najnowsze definicje wirusów Microsoft Defender.
Update-MpSignature
$s = Get-MpComputerStatus
"Wersja definicji: $($s.AntivirusSignatureVersion), z dnia $($s.AntivirusSignatureLastUpdated)"

#@ notify_pick change pick
#s 2
#t Ogranicz zbędne powiadomienia aplikacji
#d Pokazuje aplikacje wysyłające powiadomienia i wycisza te, które zaznaczysz.
#include undo
#include reg
#include pick
$root = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Notifications\Settings'
$apps = @(Get-ChildItem $root -ErrorAction SilentlyContinue | Where-Object { $_.GetValue('Enabled') -ne 0 -and $_.PSChildName -notmatch 'SecurityAndMaintenance|SecHealth|Defender' })
if (-not $apps.Count) { 'Nie ma aplikacji z włączonymi powiadomieniami.'; exit }
$chosen = @(Select-Items 'które aplikacje wyciszyć' $apps { param($a) $a.PSChildName })
foreach ($a in $chosen) { Set-Reg $a.PSPath 'Enabled' 0; "Wyciszono: $($a.PSChildName)" }
if (-not $chosen.Count) { 'Niczego nie zmieniono.' }
#undo
#include undo
#include reg
Restore-Reg

#@ accounts_open open
#s 1
#t Usuń nieużywane konta aplikacji
#d Otwiera listę kont używanych przez aplikacje. Usunięcie konta Windows pozwala zrobić tylko tam.
Start-Process 'ms-settings:emailandaccounts'
'Otwarto Ustawienia > Konta > Poczta e-mail i konta.'

#@ files_access_pick change pick
#s 2
#t Przejrzyj uprawnienia dostępu do plików
#d Pokazuje aplikacje ze Sklepu z dostępem do Twoich plików i odbiera go tym, które zaznaczysz.
#include undo
#include reg
#include pick
$root = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore'
$apps = @(foreach ($c in 'broadFileSystemAccess', 'documentsLibrary', 'picturesLibrary', 'videosLibrary', 'downloadsFolder') { Get-ChildItem "$root\$c" -ErrorAction SilentlyContinue | Where-Object { $_.GetValue('Value') -eq 'Allow' } | ForEach-Object { [pscustomobject]@{ Kind = $c; App = $_.PSChildName; Path = $_.PSPath } } })
if (-not $apps.Count) { 'Żadna aplikacja ze Sklepu nie ma takiego dostępu.'; exit }
$chosen = @(Select-Items 'komu odebrać dostęp do plików' $apps { param($a) "$($a.Kind)   $($a.App)" })
foreach ($a in $chosen) { Set-Reg $a.Path 'Value' 'Deny' 'String'; "Odebrano $($a.Kind): $($a.App)" }
if (-not $chosen.Count) { 'Niczego nie zmieniono.' }
#undo
#include undo
#include reg
Restore-Reg

#@ power_high change
#s 2
#n Dobierz plan zasilania do procesora
#t Dobierz plan zasilania do sposobu użycia
#r Podłącz laptopa do zasilania przed grą
#r Włącz plan wysokiej wydajności
#r Włącz plan Zrównoważony
#d Starszym procesorom włącza plan Wysoka wydajność. Nowym, laptopom i Ryzenom X3D z dwoma układami włącza Zrównoważony, bo tak działają lepiej.
#include undo
$b = Get-CimInstance Win32_Battery -ErrorAction SilentlyContinue | Select-Object -First 1
if ($b -and $b.BatteryStatus -eq 1) { throw "Laptop działa na baterii ($($b.EstimatedChargeRemaining) %). Podłącz zasilacz i uruchom skrypt ponownie." }
$cpu = (Get-CimInstance Win32_Processor | Select-Object -First 1).Name
"Procesor: $cpu"
$new = $cpu -match 'X3D|Ultra|Ryzen AI|Ryzen \d [5-9]\d{3}|i\d-1[2-9]\d{3}'
$high = '8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c'
$balanced = '381b4222-f694-41f0-9685-ff5bb260df2e'
$want = if ($b -or $new) { $balanced } else { $high }
$now = [regex]::Match((powercfg /getactivescheme), '[0-9a-f-]{36}').Value
if ($now -eq $want) { 'Najlepszy plan dla tego procesora już działa.'; exit }
powercfg /setactive $want
if ((powercfg /getactivescheme) -notmatch $want) { throw 'Windows nie przyjął planu zasilania.' }
Add-Undo @{ key = 'plan'; value = $now }
if ($want -eq $high) { 'Włączono plan Wysoka wydajność.' } else { 'Włączono plan Zrównoważony.' }
#undo
#include undo
foreach ($i in (Read-Undo)) { powercfg /setactive $i.value; if ((powercfg /getactivescheme) -notmatch $i.value) { throw 'Windows nie przywrócił planu.' }; 'Przywrócono poprzedni plan zasilania.' }

#@ fan_app open
#s 3
#n Otwórz program do wentylatorów
#t Sprawdź krzywe wentylatorów w aplikacji producenta
#d Szuka programu do wentylatorów i go uruchamia. Krzywe da się ustawić tylko w nim albo w BIOS-ie.
$names = 'Fan Control', 'FanControl', 'Armoury Crate', 'MSI Center', 'MSI Afterburner', 'Gigabyte Control Center', 'iCUE', 'NZXT CAM', 'L-Connect', 'A-Tuning', 'Alienware Command Center', 'Lenovo Vantage', 'OMEN Gaming Hub'
$app = Get-StartApps | Where-Object { $n = $_.Name; $names | Where-Object { $n -like "*$_*" } } | Select-Object -First 1
if ($app) { Start-Process "shell:AppsFolder\$($app.AppID)"; "Uruchomiono: $($app.Name)" } else { 'Nie masz programu do wentylatorów. Krzywe ustawisz w BIOS-ie: zobacz pozycję „Sprawdź profil pamięci w BIOS”.' }

#@ screen_native change
#s 10
#n Ustaw natywną rozdzielczość
#t Ustaw natywną rozdzielczość monitora
#d Ustawia każdy ekran na jego rozdzielczość natywną i najwyższe odświeżanie.
#w Ekran może na chwilę zgasnąć. Bez potwierdzenia w 15 sekund obraz sam wróci.
#include undo
#include display
foreach ($s in [Screens]::Active()) {
    $n = Get-NativeSize $s
    if (-not $n) { "${s}: monitor nie podał natywnej rozdzielczości"; continue }
    $hz = ([Screens]::All($s) | Where-Object { $_.Width -eq $n.HorizontalActivePixels -and $_.Height -eq $n.VerticalActivePixels } | Measure-Object Hz -Maximum).Maximum
    if ($hz) { Set-Screen $s $n.HorizontalActivePixels $n.VerticalActivePixels $hz } else { "${s}: Windows nie oferuje natywnej rozdzielczości" }
}
#undo
#include undo
#include display
Restore-Screens

#@ screen_hz change
#s 10
#n Ustaw najwyższe odświeżanie
#t Zweryfikuj ustawienia wielu monitorów
#r Ustaw pełne odświeżanie monitora
#d Ustawia na każdym ekranie najwyższe odświeżanie dla obecnej rozdzielczości.
#w Ekran może na chwilę zgasnąć. Bez potwierdzenia w 15 sekund obraz sam wróci.
#include undo
#include display
foreach ($s in [Screens]::Active()) {
    $m = [Screens]::Now($s)
    $hz = ([Screens]::All($s) | Where-Object { $_.Width -eq $m.Width -and $_.Height -eq $m.Height } | Measure-Object Hz -Maximum).Maximum
    Set-Screen $s $m.Width $m.Height $hz
}
#undo
#include undo
#include display
Restore-Screens

#@ hdr_open open
#s 1
#t Skonfiguruj HDR tylko jeśli monitor je obsługuje
#d Otwiera ustawienia HDR. Opcja jest tam aktywna tylko wtedy, gdy monitor obsługuje HDR.
Start-Process 'ms-settings:display-hdr'
'Otwarto ustawienia HDR.'

#@ color_open open
#s 1
#t Ustaw właściwy format kolorów
#d Otwiera zaawansowane ustawienia ekranu z głębią i formatem kolorów. Zmienia je panel karty graficznej.
Start-Process 'ms-settings:display-advanced'
'Otwarto zaawansowane ustawienia ekranu.'

#@ calibrate_open open
#s 1
#t Skalibruj jasność i kontrast
#d Uruchamia kreator kalibracji Windows. Jasność i kontrast oceniasz wzrokiem, więc skrypt tego nie ustawi.
Start-Process dccw.exe
'Uruchomiono kalibrację kolorów.'

#@ mic_default change pick
#s 3
#t Ustaw właściwy mikrofon wejściowy
#d Pokazuje mikrofony i ustawia zaznaczony jako domyślny, także do rozmów.
#include undo
#include pick
#include audio
$mics = @(Get-Mics)
if (-not $mics.Count) { throw 'Windows nie widzi mikrofonu.' }
"Teraz: $(Get-MicName ([Mic]::Id(0)))"
$chosen = @(Select-Items 'zaznacz jeden mikrofon' $mics { param($m) $m.FriendlyName })
if ($chosen.Count -ne 1) { 'Niczego nie zmieniono: zaznacz dokładnie jeden mikrofon.'; exit }
foreach ($role in 0, 1, 2) { Add-Undo @{ key = "$role"; value = [Mic]::Id($role) }; [Mic]::Use($chosen[0].Id, $role) }
if ([Mic]::Id(0) -ne $chosen[0].Id) { throw 'Windows nie zmienił mikrofonu.' }
"Ustawiono: $($chosen[0].FriendlyName)"
#undo
#include undo
#include audio
foreach ($i in (Read-Undo)) { [Mic]::Use($i.value, [int]$i.key) }
"Przywrócono: $(Get-MicName ([Mic]::Id(0)))"

#@ mic_level change
#s 2
#n Ustaw głośność mikrofonu
#t Ustaw poziom mikrofonu
#d Ustawia domyślny mikrofon na 90 % i wyłącza wyciszenie.
#include undo
#include audio
Add-Undo @{ key = 'level'; id = [Mic]::Id(0); value = [Mic]::Level; muted = [Mic]::Muted }
$old = [math]::Round([Mic]::Level * 100)
[Mic]::Level = 0.9; [Mic]::Muted = $false
"$(Get-MicName ([Mic]::Id(0))): $old % -> $([math]::Round([Mic]::Level * 100)) %"
#undo
#include undo
#include audio
foreach ($i in (Read-Undo)) {
    if ([Mic]::Id(0) -ne $i.id) { throw 'Domyślny jest teraz inny mikrofon. Najpierw przywróć poprzedni.' }
    [Mic]::Level = [float]$i.value; [Mic]::Muted = [bool]$i.muted
    "Przywrócono: $([math]::Round([Mic]::Level * 100)) %"
}

#@ audio_off_pick change admin pick
#s 4
#t Wyłącz nieużywane urządzenia audio
#d Pokazuje urządzenia dźwiękowe i wyłącza te, które zaznaczysz.
#include undo
#include pick
$all = @(Get-PnpDevice -Class AudioEndpoint -PresentOnly -Status OK)
$chosen = @(Select-Items 'które urządzenia audio wyłączyć' $all { param($d) "$(if ($d.InstanceId -like '*{0.0.1.*') { 'mikrofon' } else { 'głośniki' })   $($d.FriendlyName)" })
if ($chosen.Count -ge $all.Count) { throw 'Zostaw włączone co najmniej jedno urządzenie.' }
foreach ($d in $chosen) { Add-Undo @{ key = $d.InstanceId; name = $d.FriendlyName }; Disable-PnpDevice -InstanceId $d.InstanceId -Confirm:$false; "Wyłączono: $($d.FriendlyName)" }
if (-not $chosen.Count) { 'Niczego nie zmieniono.' }
#undo
#include undo
foreach ($i in (Read-Undo)) { if ($i.key -notlike 'SWD\MMDEVAPI\*') { continue }; Enable-PnpDevice -InstanceId $i.key -Confirm:$false; "Włączono: $($i.name)" }

#@ ducking_off change
#s 1
#t Sprawdź komunikację głosową w grze
#d Windows przestaje ściszać grę o 80 % podczas rozmowy. Sprawdza też dostęp do mikrofonu.
#include undo
#include reg
$mic = (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone' -ErrorAction SilentlyContinue).Value
"Dostęp programów do mikrofonu: $(if ($mic -eq 'Deny') { 'zablokowany w Ustawieniach prywatności' } else { 'dozwolony' })"
Set-Reg 'HKCU:\Software\Microsoft\Multimedia\Audio' 'UserDuckingPreference' 3
'Wyłączono ściszanie gry podczas rozmów.'
#undo
#include undo
#include reg
Restore-Reg

#@ launchers_update change
#s 120
#t Zaktualizuj launchery gier
#d Aktualizuje zainstalowane launchery i Discorda przez winget, menedżer pakietów Windows.
#w Zamknij wcześniej gry. Windows może poprosić o zgodę administratora dla instalatora.
if (-not (Get-Command winget.exe -ErrorAction SilentlyContinue)) { throw 'Brak programu winget. Zainstaluj „Instalator aplikacji” ze Sklepu Microsoft.' }
foreach ($id in 'Valve.Steam', 'EpicGames.EpicGamesLauncher', 'ElectronicArts.EADesktop', 'Ubisoft.Connect', 'GOG.Galaxy', 'Discord.Discord') {
    winget.exe list --id $id --exact --accept-source-agreements --disable-interactivity | Out-Null
    if ($LASTEXITCODE -ne 0) { continue }
    winget.exe upgrade --id $id --exact --silent --accept-source-agreements --accept-package-agreements --disable-interactivity | Out-Null
    "${id}: $(switch ($LASTEXITCODE) { 0 { 'zaktualizowano' } -1978335189 { 'masz najnowszą wersję' } default { "nie udało się (kod $_)" } })"
}

#@ app_cache change pick
#s 5
#t Wyczyść cache aplikacji z poziomu aplikacji
#d Pokazuje pamięć podręczną programów i czyści zaznaczoną. Logowanie i ustawienia zostają.
#w Zamknij wcześniej te programy. Usuniętych plików nie da się przywrócić.
#include pick
$list = @(
    @{ Name = 'Discord'; Proc = 'Discord'; Dirs = "$env:APPDATA\discord\Cache", "$env:APPDATA\discord\Code Cache", "$env:APPDATA\discord\GPUCache" }
    @{ Name = 'Steam (przeglądarka)'; Proc = 'steam'; Dirs = @("$env:LOCALAPPDATA\Steam\htmlcache\Cache", "$env:LOCALAPPDATA\Steam\htmlcache\Code Cache", "$env:LOCALAPPDATA\Steam\htmlcache\Default\Cache") }
    @{ Name = 'Epic Games Launcher'; Proc = 'EpicGamesLauncher'; Dirs = @("$env:LOCALAPPDATA\EpicGamesLauncher\Saved\webcache_4430\Cache", "$env:LOCALAPPDATA\EpicGamesLauncher\Saved\webcache\Cache") }
    @{ Name = 'Spotify'; Proc = 'Spotify'; Dirs = @("$env:LOCALAPPDATA\Spotify\Browser\Cache") }
)
$found = @(foreach ($a in $list) { $files = @(Get-ChildItem $a.Dirs -Recurse -File -Force -ErrorAction SilentlyContinue); if ($files.Count) { [pscustomobject]@{ Name = $a.Name; Proc = $a.Proc; Files = $files; MB = [math]::Round(($files | Measure-Object Length -Sum).Sum / 1MB) } } })
if (-not $found.Count) { 'Nie ma czego czyścić.'; exit }
foreach ($a in Select-Items 'co wyczyścić' $found { param($a) "$($a.MB) MB   $($a.Name)" }) {
    if (Get-Process $a.Proc -ErrorAction SilentlyContinue) { "$($a.Name) działa. Zamknij program i spróbuj ponownie."; continue }
    $a.Files | Remove-Item -Force -ErrorAction SilentlyContinue
    "Wyczyszczono: $($a.Name), około $($a.MB) MB"
}

#@ games_disk open
#s 4
#t Przenieś gry na szybszy dysk, jeśli ma to sens
#d Pokazuje, na jakich dyskach masz gry Steam, i otwiera ekran Steam do ich przenoszenia.
$steam = (Get-ItemProperty 'HKCU:\Software\Valve\Steam' -ErrorAction SilentlyContinue).SteamPath
if (-not $steam) { throw 'Nie znaleziono Steam.' }
$libs = [regex]::Matches((Get-Content "$steam\steamapps\libraryfolders.vdf" -Raw), '"path"\s+"([^"]+)"') | ForEach-Object { $_.Groups[1].Value -replace '\\\\', '\' }
foreach ($l in $libs) {
    $disk = Get-Partition -DriveLetter $l[0] -ErrorAction SilentlyContinue | Get-Disk | Get-PhysicalDisk -ErrorAction SilentlyContinue | Select-Object -First 1
    "${l}: $($disk.MediaType) $($disk.BusType), gier: $(@(Get-ChildItem "$l\steamapps\appmanifest_*.acf" -ErrorAction SilentlyContinue).Count)"
}
Start-Process 'steam://open/settings/storage'
'Otwarto w Steam: Ustawienia > Pamięć. Zaznacz grę i wybierz Przenieś.'

#@ monitors_close change pick
#s 5
#t Ogranicz zbędne programy monitorujące
#d Pokazuje działające programy monitorujące i zamyka te, które zaznaczysz.
#include pick
#include close
$names = 'HWiNFO64', 'HWiNFO32', 'MSIAfterburner', 'RTSS', 'AIDA64', 'OpenHardwareMonitor', 'LibreHardwareMonitor', 'GPU-Z', 'cpuz', 'NZXT CAM', 'iCUE', 'CoreTemp', 'Core Temp', 'SpeedFan'
$apps = @(Get-Process -Name $names -ErrorAction SilentlyContinue | Where-Object MainWindowHandle -ne 0)
if (-not $apps.Count) { 'Nie działa żaden program monitorujący z otwartym oknem.'; exit }
$chosen = @(Select-Items 'które programy zamknąć' $apps { param($a) $a.ProcessName })
if ($chosen.Count) { Close-Apps $chosen } else { 'Niczego nie zamknięto.' }

#@ frametime_open open
#s 1
#t Monitoruj frametime, nie tylko średni FPS
#d Otwiera Xbox Game Bar, który pokazuje FPS i opóźnienia w grze. Czasu klatek nie odczyta sam skrypt.
Start-Process 'ms-gamebar:'
'Otwarto Game Bar. Dodaj widżet Wydajność i przypnij go pinezką.'

#@ config_save change
#s 8
#t Zapisz konfigurację przed optymalizacją
#d Zapisuje do folderu ustawienia, które NEXUS potrafi zmieniać: rejestr, plan zasilania i listę sterowników. Niczego nie zmienia.
$to = "$env:APPDATA\NEXUS-OPTIMIZER\Konfiguracja\$(Get-Date -Format yyyy-MM-dd_HHmmss)"
New-Item -ItemType Directory -Force $to | Out-Null
$keys = [ordered]@{ mysz = 'HKCU\Control Panel\Mouse'; pulpit = 'HKCU\Control Panel\Desktop'; gamebar = 'HKCU\Software\Microsoft\GameBar'; gamedvr = 'HKCU\System\GameConfigStore'; grafika = 'HKCU\Software\Microsoft\DirectX\UserGpuPreferences'; autostart = 'HKCU\Software\Microsoft\Windows\CurrentVersion\Run'; zasady = 'HKLM\SOFTWARE\Policies\Microsoft\Windows' }
foreach ($k in $keys.Keys) { if (Test-Path "Registry::$($keys[$k])") { reg.exe export $keys[$k] "$to\$k.reg" /y | Out-Null } }
$plan = [regex]::Match((powercfg /getactivescheme), '[0-9a-f-]{36}').Value
powercfg /export "$to\plan.pow" $plan
Get-CimInstance Win32_PnPSignedDriver | Where-Object DeviceName | Select-Object DeviceName, DriverVersion, DriverProviderName | Export-Csv "$to\sterowniki.csv" -NoTypeInformation -Encoding UTF8
"Zapisano plików: $(@(Get-ChildItem $to).Count)"
$to

#@ devices_fix change admin
#s 15
#n Napraw urządzenia z błędami
#r Zdiagnozuj urządzenia z błędami
#d Wyszukuje sprzęt na nowo i ponownie uruchamia urządzenia zgłaszające błąd.
$bad = @(Get-PnpDevice -PresentOnly | Where-Object { $_.Status -eq 'Error' -and "$($_.Problem)" -ne 'CM_PROB_DISABLED' })
if (-not $bad.Count) { 'Żadne urządzenie nie zgłasza błędu.'; exit }
pnputil.exe /scan-devices | Out-Null
foreach ($d in $bad) {
    pnputil.exe /restart-device $d.InstanceId | Out-Null
    Start-Sleep 2
    $now = Get-PnpDevice -InstanceId $d.InstanceId
    "$($d.FriendlyName): $(if ($now.Status -eq 'OK') { 'działa' } else { "nadal błąd $($now.Problem). Potrzebny sterownik producenta." })"
}

#@ adapters_on change admin
#s 6
#r Sprawdź nieaktywne karty sieciowe
#d Włącza wyłączone fizyczne karty sieciowe i pokazuje stan pozostałych.
#include undo
$off = @(Get-NetAdapter -Physical | Where-Object { "$($_.AdminStatus)" -eq 'Down' })
foreach ($a in $off) { Add-Undo @{ key = $a.Name }; Enable-NetAdapter -Name $a.Name -Confirm:$false; "Włączono: $($a.Name)" }
Start-Sleep 2
Get-NetAdapter -Physical | ForEach-Object { "$($_.Name): $(if ("$($_.Status)" -eq 'Up') { "połączona, $($_.LinkSpeed)" } else { 'niepołączona, sprawdź kabel lub Wi-Fi' })" }
#undo
#include undo
foreach ($i in (Read-Undo)) { Disable-NetAdapter -Name $i.key -Confirm:$false; "Wyłączono: $($i.key)" }

#@ wu_start change admin
#s 5
#r Sprawdź usługę Windows Update
#d Uruchamia usługi Windows Update. Jeśli są wyłączone, przywraca im start ręczny.
#include undo
foreach ($n in 'BITS', 'wuauserv') {
    $s = Get-Service $n
    if ("$($s.StartType)" -eq 'Disabled') { Add-Undo @{ key = $n }; Set-Service $n -StartupType Manual; "$($s.DisplayName): przywrócono start ręczny" }
    Start-Service $n
    "$($s.DisplayName): $((Get-Service $n).Status)"
}
#undo
#include undo
foreach ($i in (Read-Undo)) { if ($i.key -in 'BITS', 'wuauserv') { Set-Service $i.key -StartupType Disabled; "Przywrócono poprzedni stan: $($i.key)" } }

#@ vm_stop change
#s 8
#r Maszyna wirtualna używa RAM-u
#d Zatrzymuje WSL i pokazuje pozostałe działające maszyny wirtualne.
#w Niezapisana praca w oknach WSL przepadnie.
if (Get-Command wsl.exe -ErrorAction SilentlyContinue) { wsl.exe --shutdown | Out-Null; 'Zatrzymano WSL.' }
Start-Sleep 3
$left = @(Get-Process vmmem, vmmemWSL, vmwp, vmware-vmx, VirtualBoxVM -ErrorAction SilentlyContinue)
if ($left.Count) { $left | ForEach-Object { "Nadal działa: $($_.ProcessName), $([math]::Round($_.WorkingSet64 / 1MB)) MB" } } else { 'Nie działa żadna maszyna wirtualna.' }

#@ cs2_fps_check check
#s 1
#t Sprawdź limit FPS w grze
#d Porównuje limit FPS w CS2 z odświeżaniem ekranu.
#include cs2
$f = Get-Cs2File 'cs2_machine_convars.vcfg'
$hz = (Get-CimInstance Win32_VideoController | Measure-Object CurrentRefreshRate -Maximum).Maximum
if (-not $f) { 'CS2 nie jest zainstalowany na tym koncie.'; exit }
$limit = [int][double](Get-Cs2Value $f 'fps_max')
if ($limit -gt 0 -and $limit -lt $hz - 5) { Bad "CS2 ma limit $limit FPS, a ekran pokazuje $hz Hz." 'cs2_fps_set' }
elseif ($limit) { Ok "Limit $limit FPS pasuje do ekranu $hz Hz." } else { Ok "CS2 nie ma limitu FPS. Ekran: $hz Hz." }

#@ sync_check check
#s 1
#t Sprawdź V-Sync i VRR
#t Sprawdź ustawienia G-SYNC lub FreeSync
#d Sprawdza V-Sync w CS2 i zmienne odświeżanie Windows.
#include cs2
$dx = (Get-ItemProperty 'HKCU:\Software\Microsoft\DirectX\UserGpuPreferences' -ErrorAction SilentlyContinue).DirectXUserGlobalSettings
$v = Get-Cs2Value (Get-Cs2File 'cs2_video.txt') 'setting.mat_vsync'
if ($v -and $v -ne '0') { Bad 'CS2 ma włączony V-Sync, który zwiększa opóźnienie.' 'cs2_vsync_off' } elseif ($v) { Ok 'V-Sync w CS2 jest wyłączony.' }
if ($dx -match 'VRROptimizeEnable=1') { Ok 'Zmienne odświeżanie w Windows jest włączone.' } else { 'Zmienne odświeżanie w Windows jest wyłączone. Włącz je w Tweakach, jeśli monitor ma G-SYNC lub FreeSync.' }

#@ reflex_check check
#s 1
#t Zweryfikuj ustawienia NVIDIA Reflex
#d Sprawdza, czy CS2 używa NVIDIA Reflex.
#include cs2
$nvidia = Get-CimInstance Win32_VideoController | Where-Object Name -match 'NVIDIA'
$v = Get-Cs2Value (Get-Cs2File 'cs2_video.txt') 'setting.r_low_latency'
if (-not $nvidia) { 'Reflex działa tylko z kartami NVIDIA.' }
elseif ($null -eq $v) { 'Nie znaleziono ustawienia Reflex w CS2.' }
elseif ($v -eq '0') { Bad 'NVIDIA Reflex w CS2 jest wyłączony.' 'cs2_reflex_on' } else { Ok "NVIDIA Reflex w CS2 jest włączony$(if ($v -eq '2') { ' z Boost' })." }

#@ scaling_check check
#s 1
#t Zweryfikuj skalowanie obrazu
#t Sprawdź overscan i skalowanie
#t Sprawdź rozdzielczość renderowania
#d Porównuje rozdzielczość ekranów i CS2 z rozdzielczością natywną.
#include undo
#include display
#include cs2
foreach ($s in [Screens]::Active()) {
    $m = [Screens]::Now($s); $n = Get-NativeSize $s
    $name = $s -replace '^\\\\\.\\', ''
    if (-not $n) { "${name}: $($m.Width)x$($m.Height), monitor nie podał rozdzielczości natywnej." }
    elseif ($n.HorizontalActivePixels -eq $m.Width -and $n.VerticalActivePixels -eq $m.Height) { Ok "${name}: rozdzielczość natywna $($m.Width)x$($m.Height)." }
    else { Bad "${name}: $($m.Width)x$($m.Height) zamiast natywnej $($n.HorizontalActivePixels)x$($n.VerticalActivePixels), więc obraz jest mniej ostry." 'screen_native' }
}
$f = Get-Cs2File 'cs2_video.txt'
if ($f) { "CS2 działa w $(Get-Cs2Value $f 'setting.defaultres')x$(Get-Cs2Value $f 'setting.defaultresheight'). To kwestia gustu, nie błąd." }

#@ shader_check check
#s 1
#t Przejrzyj ustawienia shader cache
#d Sprawdza, ile miejsca zajmują shadery gier.
$dirs = "$env:LOCALAPPDATA\D3DSCache", "$env:LOCALAPPDATA\NVIDIA\DXCache", "$env:LOCALAPPDATA\NVIDIA\GLCache", "$env:USERPROFILE\AppData\LocalLow\NVIDIA\PerDriverVersion\DXCache", "$env:LOCALAPPDATA\AMD\DxCache", "$env:LOCALAPPDATA\AMD\VkCache"
$gb = [math]::Round((Get-ChildItem ($dirs | Where-Object { Test-Path $_ }) -Recurse -File -ErrorAction SilentlyContinue | Measure-Object Length -Sum).Sum / 1GB, 1)
if ($gb -ge 10) { Bad "Shadery gier zajmują $gb GB." 'shader_clean' } else { Ok "Shadery gier zajmują $gb GB." }

#@ heat_check check slow
#s 16
#t Sprawdź temperaturę GPU pod obciążeniem
#t Sprawdź temperatury podczas gry
#t Sprawdź temperatury CPU
#t Zweryfikuj działanie wentylatorów
#t Sprawdź temperaturę otoczenia
#r Zweryfikuj temperatury sprzętu
#d Przez 15 sekund mierzy temperaturę karty i limit procesora. Włącz go podczas gry, żeby sprawdzić komputer pod obciążeniem.
#include heat
$s = @(Get-Heat 15)
$t = ($s | Measure-Object GpuTemp -Maximum).Maximum
if ($t -ge 86) { Bad "Karta graficzna ma $t C. To za dużo." 'fan_app' } elseif ($t) { Ok "Karta graficzna ma $t C." }
if (($s | Measure-Object CpuLimit -Minimum).Minimum -lt 100) { Bad 'Windows ogranicza teraz procesor.' 'power_high' } else { Ok 'Procesor nie jest ograniczany.' }
Show-Heat $s

#@ throttle_check check
#s 4
#t Sprawdź ograniczenia termiczne
#d Sprawdza, czy procesor był ostatnio zwalniany z powodu temperatury lub zasilania.
$c = Get-CimInstance Win32_PerfFormattedData_Counters_ProcessorInformation -Filter "Name='_Total'"
if ($c.PercentPerformanceLimit -lt 100) { Bad "Windows ogranicza teraz procesor do $($c.PercentPerformanceLimit) %." 'power_high' } else { Ok 'Procesor nie jest teraz ograniczany.' }
$e = @(Get-WinEvent -FilterHashtable @{ LogName = 'System'; ProviderName = 'Microsoft-Windows-Kernel-Processor-Power'; Id = 37; StartTime = (Get-Date).AddDays(-7) } -ErrorAction SilentlyContinue)
if ($e.Count -ge 3) { Bad "W tym tygodniu płyta główna zwalniała procesor $($e.Count) razy, zwykle przez temperaturę." 'fan_app' } else { Ok 'W tym tygodniu płyta główna nie zwalniała procesora.' }

#@ stability_check check
#s 1
#t Sprawdź stabilność po zmianie BIOS
#t Sprawdź stabilność po aktualizacji sterowników
#t Sprawdź zdarzenia awarii systemu (BugCheck)
#d Szuka z ostatnich 30 dni błędów sprzętu, niebieskich ekranów, nagłych wyłączeń i resetów karty graficznej.
$since = (Get-Date).AddDays(-30)
function Count-Events($provider, $id) { $f = @{ LogName = 'System'; ProviderName = $provider; StartTime = $since }; if ($id) { $f.Id = $id } else { $f.Level = 1, 2 }; @(Get-WinEvent -FilterHashtable $f -ErrorAction SilentlyContinue).Count }
$hw = Count-Events 'Microsoft-Windows-WHEA-Logger'; $blue = Count-Events 'Microsoft-Windows-WER-SystemErrorReporting' 1001; $gpu = Count-Events 'Display' 4101; $off = Count-Events 'Microsoft-Windows-Kernel-Power' 41
if ($hw) { Bad "Sprzęt zgłosił $hw poważnych błędów. Najczęściej winne jest podkręcanie: wczytaj domyślne ustawienia BIOS-u." 'bios_restart' }
if ($blue) { Bad "Niebieskie ekrany w ostatnich 30 dniach: $blue. Zacznij od testu pamięci." 'memtest' }
if ($gpu -ge 2) { Bad "Sterownik karty graficznej zawiesił się $gpu razy." 'driver_gpu' }
if (-not ($hw -or $blue -or $gpu -ge 2)) { Ok 'Komputer był stabilny przez ostatnie 30 dni.' }
if ($off) { "Nagłe wyłączenia: $off. Pojedyncze to zwykle zanik prądu albo przytrzymany przycisk." }

#@ boost_check check slow
#s 10
#t Sprawdź działanie Precision Boost
#t Zweryfikuj taktowanie pod obciążeniem
#d Obciąża jeden wątek na 6 sekund i sprawdza, czy procesor przyspiesza ponad zegar bazowy.
$base = (Get-CimInstance Win32_Processor | Select-Object -First 1).MaxClockSpeed
$end = (Get-Date).AddSeconds(6); $best = 0
$p = Start-Process powershell.exe -ArgumentList '-NoProfile', '-Command', '$e=(Get-Date).AddSeconds(6); while((Get-Date) -lt $e){ for($i=0;$i -lt 200000;$i++){ $x=[math]::Sqrt($i) } }' -WindowStyle Hidden -PassThru
while ((Get-Date) -lt $end) { $v = (Get-CimInstance Win32_PerfFormattedData_Counters_ProcessorInformation | Where-Object Name -ne '_Total' | Measure-Object PercentProcessorPerformance -Maximum).Maximum; if ($v -gt $best) { $best = $v }; Start-Sleep -Milliseconds 400 }
if (-not $p.HasExited) { $p | Stop-Process -Force -ErrorAction SilentlyContinue }
$mhz = [math]::Round($base * $best / 100)
if ($best -ge 98) { Ok "Procesor osiąga około $mhz MHz (bazowo $base MHz)." } else { Bad "Procesor doszedł tylko do około $mhz MHz, a bazowo ma $base MHz." 'power_high' }

#@ cooling_test check slow
#s 25
#t Zweryfikuj chłodzenie procesora
#t Oczyść filtry przeciwkurzowe komputera
#t Zweryfikuj przepływ powietrza w obudowie
#d Przez 20 sekund obciąża cały procesor i sprawdza, czy zwalnia z powodu temperatury.
#w Komputer będzie przez chwilę głośniejszy i wolniejszy. Nie uruchamiaj podczas gry.
#include heat
$s = @(Get-Heat 20 -load)
$half = [math]::Floor($s.Count / 2)
$a = ($s | Select-Object -Skip 2 -First $half | Measure-Object CpuPerf -Average).Average
$b = ($s | Select-Object -Last $half | Measure-Object CpuPerf -Average).Average
if ($a -and $b -lt $a * 0.93) { Bad "Pod obciążeniem zegar spadł o $([math]::Round(100 - 100 * $b / $a)) %. Przyspiesz wentylatory, a jeśli to nie pomoże, oczyść filtry z kurzu." 'fan_app' } else { Ok 'Chłodzenie daje radę. Nie trzeba nic czyścić.' }
Show-Heat $s

#@ ram_check check
#s 1
#t Zweryfikuj konfigurację kanałów RAM
#t Zweryfikuj zgodność modułów RAM
#r Rozważ drugi moduł RAM (dual-channel)
#d Sprawdza moduły RAM, ich prędkość i tryb dwukanałowy.
$m = @(Get-CimInstance Win32_PhysicalMemory)
$slow = @($m | Where-Object { $_.Speed -and $_.ConfiguredClockSpeed -and $_.ConfiguredClockSpeed -lt $_.Speed * 0.95 })
if ($slow.Count) { Bad "RAM działa z $($slow[0].ConfiguredClockSpeed) MT/s, a potrafi $($slow[0].Speed) MT/s. Włącz w BIOS-ie XMP lub EXPO." 'bios_restart' } elseif ($m.Count) { Ok "RAM działa z pełną prędkością $($m[0].ConfiguredClockSpeed) MT/s." }
if ($m.Count -ge 2 -and @($m | Group-Object Capacity, PartNumber).Count -eq 1) { Ok "Moduły są takie same: $($m.Count) x $($m[0].Capacity / 1GB) GB." }
elseif ($m.Count -eq 1) { "Jest jeden moduł RAM. Drugi taki sam przyspieszy gry: $("$($m[0].PartNumber)".Trim()), $($m[0].Capacity / 1GB) GB." }

#@ services_check check
#s 1
#t Zachowaj funkcje potrzebne do działania systemu
#t Sprawdź stan usług Windows
#t Sprawdź automatyczne usługi zatrzymane
#t Sprawdź usługi Windows Update i BITS
#d Sprawdza, czy ważne usługi Windows nie są wyłączone.
$need = 'RpcSs', 'Dhcp', 'Dnscache', 'BFE', 'mpssvc', 'EventLog', 'Winmgmt', 'CryptSvc', 'wuauserv', 'BITS', 'Audiosrv', 'AudioEndpointBuilder', 'Schedule', 'ProfSvc', 'PlugPlay', 'TrustedInstaller', 'AppXSvc'
$off = @(Get-Service -Name $need -ErrorAction SilentlyContinue | Where-Object StartType -eq 'Disabled')
if ($off.Count) { Bad "Wyłączone ważne usługi: $(($off | ForEach-Object DisplayName) -join ', ')." 'services_fix' } else { Ok 'Wszystkie ważne usługi Windows są dostępne.' }

#@ load_check check slow
#s 11
#t Unikaj stałego maksymalnego obciążenia bez potrzeby
#t Sprawdź procesy z największym użyciem CPU
#t Przejrzyj procesy obciążające CPU
#t Przejrzyj aplikacje obciążające CPU w tle
#d Przez 10 sekund sprawdza, czy jakiś program stale obciąża procesor.
$n = [Environment]::ProcessorCount
$a = @{}; Get-Process | ForEach-Object { $a[$_.Id] = $_.CPU }
Start-Sleep 10
$busy = @(Get-Process | Where-Object { $a.ContainsKey($_.Id) -and $_.CPU } | Select-Object ProcessName, @{ n = 'Load'; e = { [math]::Round(($_.CPU - $a[$_.Id]) / 10 / $n * 100, 1) } } | Sort-Object Load -Descending | Select-Object -First 5)
$heavy = @($busy | Where-Object Load -ge 15)
if ($heavy.Count) { Bad "$($heavy[0].ProcessName) stale zajmuje $($heavy[0].Load) % procesora." 'apps_close' } else { Ok 'Żaden program nie obciąża mocno procesora.' }
$busy | Where-Object Load -ge 1 | ForEach-Object { "$($_.Load) %   $($_.ProcessName)" }

#@ cable_check check
#s 1
#t Sprawdź poprawny kabel i port obrazu
#t Sprawdź rozdzielczość i odświeżanie ekranów
#t Sprawdź aktualne odświeżanie monitora
#d Sprawdza złącze każdego monitora i to, czy działa z pełnym odświeżaniem.
#include undo
#include display
$ports = @{ '0' = 'VGA'; '4' = 'DVI'; '5' = 'HDMI'; '10' = 'DisplayPort'; '11' = 'wbudowany ekran'; '2147483648' = 'wbudowany ekran' }
$links = @(Get-CimInstance -Namespace root/wmi WmiMonitorConnectionParams -ErrorAction SilentlyContinue)
foreach ($s in [Screens]::Active()) {
    $id = ([Screens]::MonitorId($s) -replace '^\\\\\?\\', '' -replace '#\{.*$', '') -replace '#', '\'
    $l = $links | Where-Object { $_.InstanceName -like "$id*" } | Select-Object -First 1
    $m = [Screens]::Now($s)
    $max = ([Screens]::All($s) | Where-Object { $_.Width -eq $m.Width -and $_.Height -eq $m.Height } | Measure-Object Hz -Maximum).Maximum
    $port = if ($l) { $ports["$($l.VideoOutputTechnology)"] }
    $text = "$($s -replace '^\\\\\.\\', '')$(if ($port) { " ($port)" }): $($m.Width)x$($m.Height), $($m.Hz) Hz"
    if ($m.Hz -lt $max - 2) { Bad "$text, a może $max Hz." 'screen_hz' } else { Ok "$text. To najwięcej, ile może." }
}

#@ latency_check check
#s 1
#t Sprawdź tryb niskiego opóźnienia monitora
#d Sprawdza ustawienia Windows wpływające na opóźnienie obrazu w grach.
$dx = (Get-ItemProperty 'HKCU:\Software\Microsoft\DirectX\UserGpuPreferences' -ErrorAction SilentlyContinue).DirectXUserGlobalSettings
$hags = (Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\GraphicsDrivers' -ErrorAction SilentlyContinue).HwSchMode
if ([Environment]::OSVersion.Version.Build -ge 22621) {
    if ($dx -match 'SwapEffectUpgradeEnable=1') { Ok 'Optymalizacja gier w oknie jest włączona.' } else { Bad 'Optymalizacja gier w oknie jest wyłączona, więc gry w oknie mają większe opóźnienie.' 'tweak:windowed_games' }
}
"Planowanie GPU (HAGS): $(if ($hags -eq 2) { 'włączone' } else { 'wyłączone' }). Oba ustawienia są prawidłowe."

#@ rate_check check
#s 1
#t Sprawdź częstotliwość próbkowania
#d Sprawdza jakość dźwięku ustawioną dla głośników i słuchawek.
$low = 0; $seen = 0
foreach ($d in Get-ChildItem 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render') {
    if ($d.GetValue('DeviceState') -ne 1) { continue }
    $p = Get-Item "$($d.PSPath)\Properties"
    $f = $p.GetValue('{f19f064d-082c-4e27-bc73-6882a1bb8e4c},0')
    if (-not $f -or $f.Length -lt 24) { continue }
    $hz = [BitConverter]::ToInt32($f, 12); $seen++
    if ($hz -lt 44100) { $low++; "Niska jakość: $($p.GetValue('{a45c254e-df1c-4efd-8020-67d146a850e0},2')), $hz Hz. Słuchawki Bluetooth tak działają, gdy używasz ich mikrofonu." }
}
if ($seen -and -not $low) { Ok "Wszystkie głośniki i słuchawki ($seen) mają pełną jakość dźwięku." }

#@ effects_check check
#s 1
#t Zweryfikuj ulepszenia dźwięku
#d Liczy urządzenia z włączonymi ulepszeniami dźwięku.
$on = @(Get-ChildItem 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render' | Where-Object { $_.GetValue('DeviceState') -eq 1 } | Where-Object { $fx = Get-Item "$($_.PSPath)\FxProperties" -ErrorAction SilentlyContinue; $fx -and $fx.GetValue('{1da5d803-d492-4edd-8c23-e0c0ffee7f0e},5') -ne 1 })
"Ulepszenia dźwięku są dozwolone na $($on.Count) urządzeniach. Wyłączaj je tylko wtedy, gdy dźwięk trzeszczy."

#@ overlays_check check
#s 1
#t Zweryfikuj nakładki Steam i Discord
#t Sprawdź nakładki aplikacji
#d Sprawdza, ile nakładek działa teraz naraz.
$known = [ordered]@{ 'GameOverlayUI' = 'Steam'; 'DiscordOverlayHost' = 'Discord'; 'NVIDIA Overlay' = 'NVIDIA App'; 'nvsphelper64' = 'NVIDIA ShadowPlay'; 'GameBar' = 'Xbox Game Bar'; 'RTSS' = 'RivaTuner'; 'Overwolf' = 'Overwolf'; 'EOSOverlayRenderer-Win64-Shipping' = 'Epic Games' }
$on = @($known.Keys | Where-Object { Get-Process $_ -ErrorAction SilentlyContinue } | ForEach-Object { $known[$_] })
if ($on.Count -ge 3) { Bad "Działają naraz $($on.Count) nakładki: $($on -join ', '). Mogą przycinać gry." 'apps_close' } elseif ($on.Count) { Ok "Działające nakładki: $($on -join ', ')." } else { Ok 'Żadna nakładka teraz nie działa.' }

#@ bench_run check slow
#s 2
#t Wykonaj czysty pomiar FPS przed zmianami
#t Powtórz benchmark w tych samych warunkach
#d Mierzy procesor, pamięć i dysk i porównuje wynik z poprzednim. FPS w grze nie mierzy.
$file = "$env:APPDATA\NEXUS-OPTIMIZER\benchmark.csv"
$w = [Diagnostics.Stopwatch]::StartNew(); $x = 0.0; for ($i = 1; $i -le 1500000; $i++) { $x += [math]::Sqrt($i) }; $cpu = [math]::Round($w.Elapsed.TotalMilliseconds)
$a = New-Object byte[] 64MB; $b = New-Object byte[] 64MB; $w.Restart(); for ($i = 0; $i -lt 20; $i++) { [Buffer]::BlockCopy($a, 0, $b, 0, 64MB) }; $ram = [math]::Round(20 * 64 / 1024 / $w.Elapsed.TotalSeconds, 1)
$t = [IO.Path]::GetTempFileName()
try {
    $s = New-Object IO.FileStream $t, 'Create', 'Write', 'None', 1MB, 'WriteThrough'
    $w.Restart(); for ($i = 0; $i -lt 4; $i++) { $s.Write($a, 0, 64MB) }; $disk = [math]::Round(256 / $w.Elapsed.TotalSeconds)
} finally { if ($s) { $s.Dispose() }; Remove-Item $t -ErrorAction SilentlyContinue }
$old = if (Test-Path $file) { Import-Csv $file | Select-Object -Last 1 }
New-Item -ItemType Directory -Force (Split-Path $file) | Out-Null
[pscustomobject]@{ Data = Get-Date -Format 'yyyy-MM-dd HH:mm'; CpuMs = $cpu; RamGBs = "$ram".Replace(',', '.'); DyskMBs = $disk } | Export-Csv $file -Append -NoTypeInformation -Encoding UTF8
if (-not $old) { Ok 'Zapisano pierwszy pomiar. Następny zostanie z nim porównany.' }
elseif ($cpu -gt [double]$old.CpuMs * 1.3) { Bad "Procesor wypadł o $([math]::Round(100 * $cpu / $old.CpuMs - 100)) % wolniej niż $($old.Data). Zamknij programy w tle." 'apps_close' }
else { Ok "Wynik podobny do poprzedniego albo lepszy ($($old.Data))." }
"Procesor: $cpu ms (mniej znaczy lepiej). Pamięć: $ram GB/s. Zapis na dysk: $disk MB/s."

#@ events_check check
#s 1
#t Sprawdź Podgląd zdarzeń Windows
#t Przejrzyj błędy dziennika System (24 h)
#t Przejrzyj błędy dziennika Aplikacja (24 h)
#t Przejrzyj dziennik błędów systemu
#d Szuka w dziennikach Windows z 7 dni błędów dysku i systemu plików, a resztę tylko liczy.
$e = @(Get-WinEvent -FilterHashtable @{ LogName = 'System', 'Application'; Level = 1, 2; StartTime = (Get-Date).AddDays(-7) } -MaxEvents 1000 -ErrorAction SilentlyContinue)
$disk = @($e | Where-Object { ($_.ProviderName -eq 'disk' -and $_.Id -in 7, 11, 51, 52, 153) -or ($_.ProviderName -match 'Ntfs' -and $_.Id -in 55, 98, 137) })
if ($disk.Count) { Bad "Dziennik ma $($disk.Count) błędów dysku lub systemu plików. Ostatni: $($disk[0].TimeCreated)." 'chkdsk_fix' } else { Ok 'Brak błędów dysku i systemu plików z ostatnich 7 dni.' }
"Pozostałe błędy: $($e.Count - $disk.Count). Takie wpisy ma każdy Windows i nie trzeba z nimi nic robić."

#@ heat_compare check slow
#s 16
#t Porównaj temperatury przed i po zmianach
#d Mierzy temperaturę karty przez 15 sekund i porównuje ją z poprzednim pomiarem.
#include heat
$file = "$env:APPDATA\NEXUS-OPTIMIZER\temperatury.csv"
$s = @(Get-Heat 15)
$now = ($s | Measure-Object GpuTemp -Maximum).Maximum
$old = if (Test-Path $file) { Import-Csv $file | Select-Object -Last 1 }
New-Item -ItemType Directory -Force (Split-Path $file) | Out-Null
[pscustomobject]@{ Data = Get-Date -Format 'yyyy-MM-dd HH:mm'; GpuC = $now; CpuLimit = ($s | Measure-Object CpuLimit -Minimum).Minimum } | Export-Csv $file -Append -NoTypeInformation -Encoding UTF8
if (-not $now) { 'Brak odczytu temperatury karty (działa tylko z kartami NVIDIA).' }
elseif (-not $old -or -not $old.GpuC) { Ok "Zapisano pierwszy pomiar: $now C." }
else { $diff = [math]::Round($now - [double]$old.GpuC); if ($diff -ge 10 -and $now -ge 80) { Bad "Karta jest o $diff C cieplejsza niż $($old.Data)." 'fan_app' } else { Ok "Karta ma $now C, poprzednio $($old.GpuC) C ($($old.Data))." } }

#@ changes_check check
#s 1
#t Testuj pojedynczą zmianę naraz
#d Pokazuje aktywne zmiany NEXUS od najnowszej.
$file = "$env:APPDATA\NEXUS-OPTIMIZER\state.json"
$t = if (Test-Path $file) { (ConvertFrom-Json (Get-Content $file -Raw -Encoding UTF8)).tweaks }
$list = @(if ($t) { $t.PSObject.Properties | Sort-Object { $_.Value.appliedAt } -Descending })
$drift = @($list | Where-Object { $_.Value.driftDetected })
if ($drift.Count) { "Ktoś zmienił poza NEXUS: $(($drift | ForEach-Object Name) -join ', '). Zobacz Tweaki." }
Ok "Aktywne zmiany NEXUS: $($list.Count). Wszystkie cofniesz w Tweakach."
$list | ForEach-Object { "$($_.Value.appliedAt)   $($_.Name)" }

#@ gpu_usage check
#s 4
#t Zweryfikuj wykorzystanie GPU
#d Sprawdza, które programy używają teraz karty graficznej.
$load = Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine | Where-Object { $_.UtilizationPercentage -gt 0 -and $_.Name -match '^pid_(\d+)_' } | ForEach-Object { [pscustomobject]@{ Id = [int]([regex]::Match($_.Name, '^pid_(\d+)_').Groups[1].Value); Use = [int]$_.UtilizationPercentage } }
$apps = @($load | Group-Object Id | ForEach-Object { [pscustomobject]@{ Use = ($_.Group | Measure-Object Use -Maximum).Maximum; Name = (Get-Process -Id $_.Name -ErrorAction SilentlyContinue).ProcessName } } | Sort-Object Use -Descending | Select-Object -First 5)
if ($apps.Count) { "Najwięcej używa teraz: $($apps[0].Name), $($apps[0].Use) %. Podczas gry to normalne."; $apps | ForEach-Object { "$($_.Use) %   $($_.Name)" } } else { Ok 'Żaden program nie obciąża teraz karty graficznej.' }

#@ cores_usage check
#s 3
#t Sprawdź obciążenie poszczególnych rdzeni
#d Sprawdza, czy wszystkie wątki procesora pracują.
$all = @(Get-CimInstance Win32_PerfFormattedData_Counters_ProcessorInformation | Where-Object Name -match '^\d+,\d+$')
$have = (Get-CimInstance Win32_Processor | Measure-Object NumberOfLogicalProcessors -Sum).Sum
if ($have -and $all.Count -ge $have) { Ok "Windows używa wszystkich $have wątków procesora." } else { "Windows pokazuje $($all.Count) z $have wątków procesora." }

#@ comm_device check
#s 2
#t Zweryfikuj domyślne urządzenie komunikacyjne
#d Sprawdza domyślny mikrofon i jego głośność.
#include audio
$mics = @(Get-Mics)
if (-not $mics.Count) { 'Nie ma podłączonego mikrofonu.'; exit }
$name = Get-MicName ([Mic]::Id(2)); $level = [math]::Round([Mic]::Level * 100)
if ([Mic]::Muted) { Bad "Mikrofon $name jest wyciszony." 'mic_level' } elseif ($level -lt 40) { Bad "Mikrofon $name jest bardzo cichy: $level %." 'mic_level' } else { Ok "Mikrofon do rozmów: $name, głośność $level %." }

#@ disk_heat check admin
#s 4
#t Sprawdź temperaturę NVMe
#t Sprawdź temperatury dysków
#r Sprawdź kondycję dysku
#d Sprawdza temperaturę, zużycie i stan dysków.
foreach ($d in Get-PhysicalDisk) {
    $r = $d | Get-StorageReliabilityCounter
    $t = [int]$r.Temperature
    if ("$($d.HealthStatus)" -ne 'Healthy') { Bad "$($d.FriendlyName) zgłasza zły stan. Zrób teraz kopię ważnych plików." 'backup_open' }
    elseif ($r.Wear -ge 90) { Bad "$($d.FriendlyName) jest zużyty w $($r.Wear) %. Zrób kopię plików i zaplanuj wymianę." 'backup_open' }
    elseif ($t -ge 75) { Bad "$($d.FriendlyName) ma $t C. To za dużo." 'fan_app' }
    else { Ok "$($d.FriendlyName): stan dobry$(if ($t) { ", $t C" })." }
}

#@ sprawdz_integralnosc_plikow_systemowych check admin slow
#s 300
#t Sprawdź integralność plików systemowych
#d Sprawdza, czy pliki Windows nie są uszkodzone.
[Console]::OutputEncoding = [Text.Encoding]::Unicode
$o = (sfc.exe /verifyonly | Out-String) -replace "`0", ''
[Console]::OutputEncoding = [Text.Encoding]::UTF8
if ($o -match 'did not find any|nie znalaz\S* .{0,12}narusze') { Ok 'Pliki systemowe Windows są w porządku.' }
elseif ($o -match 'found integrity|found corrupt|znalaz\S* (naruszenia|uszkodzone)') { Bad 'Część plików systemowych Windows jest uszkodzona.' 'sfc_repair' }
else { ($o -split "`n" | Where-Object { $_.Trim() } | Select-Object -Last 2) }

#@ sprawdz_magazyn_skladnikow_windows_dism check admin slow
#s 240
#t Sprawdź magazyn składników Windows (DISM)
#d Sprawdza magazyn, z którego Windows naprawia swoje pliki.
$s = "$((Repair-WindowsImage -Online -ScanHealth).ImageHealthState)"
if ($s -eq 'Healthy') { Ok 'Magazyn składników Windows jest w porządku.' } elseif ($s -eq 'Repairable') { Bad 'Magazyn składników Windows jest uszkodzony, ale da się go naprawić.' 'dism_repair' } else { Bad "Magazyn składników Windows: $s." 'dism_repair' }

#@ zweryfikuj_system_plikow check admin slow
#s 120
#t Zweryfikuj system plików
#d Szuka błędów systemu plików na dysku Windows. Niczego nie naprawia.
$r = "$(Repair-Volume -DriveLetter $env:SystemDrive[0] -Scan)"
if ($r -eq 'NoErrorsFound') { Ok 'System plików nie ma błędów.' } else { Bad "Dysk Windows ma błędy systemu plików ($r)." 'chkdsk_fix' }

#@ sprawdz_stan_zdrowia_dyskow_windows check
#s 1
#t Sprawdź stan zdrowia dysków (Windows)
#d Sprawdza, czy któryś dysk zgłasza awarię.
$d = @(Get-PhysicalDisk)
$bad = @($d | Where-Object { "$($_.HealthStatus)" -ne 'Healthy' })
if ($bad.Count) { Bad "Dysk zgłasza zły stan: $(($bad | ForEach-Object FriendlyName) -join ', '). Zrób teraz kopię ważnych plików." 'backup_open' } elseif ($d.Count) { Ok "Wszystkie dyski ($($d.Count)) zgłaszają dobry stan." } else { 'Windows nie podał stanu dysków.' }

#@ sprawdz_trim_dla_ssd check
#s 1
#t Sprawdź TRIM dla SSD
#d Sprawdza, czy Windows dba o dyski SSD (TRIM).
$o = fsutil.exe behavior query DisableDeleteNotify | Out-String
if ($o -match 'NTFS DisableDeleteNotify = 1') { Bad 'TRIM jest wyłączony, więc dysk SSD z czasem zwalnia.' 'trim_on' } elseif ($o -match '= 0') { Ok 'TRIM jest włączony.' } else { $o.Trim() }

#@ sprawdz_opoznienia_do_routera check
#s 4
#t Sprawdź opóźnienia do routera
#t Sprawdź utratę pakietów
#d Sprawdza ping do routera i utratę pakietów w internecie.
$g = (Get-NetRoute -DestinationPrefix '0.0.0.0/0' -ErrorAction SilentlyContinue | Sort-Object { $_.RouteMetric + $_.InterfaceMetric } | Select-Object -First 1).NextHop
if (-not $g) { Bad 'Komputer nie ma połączenia z siecią.' 'net_refresh'; exit }
$p = New-Object Net.NetworkInformation.Ping
function Test-Host($to, $n) { for ($i = 0; $i -lt $n; $i++) { try { $r = $p.Send($to, 1000); if ("$($r.Status)" -eq 'Success') { $r.RoundtripTime } } catch { }; Start-Sleep -Milliseconds 100 } }
$router = @(if ($g -ne '0.0.0.0') { Test-Host $g 5 }); $web = @(Test-Host '1.1.1.1' 10)
if ($router.Count) { $ms = ($router | Measure-Object -Average).Average; if ($ms -gt 15) { "Router odpowiada wolno, w $([math]::Round($ms)) ms. Przy Wi-Fi pomaga kabel albo bliższe miejsce." } else { Ok "Router odpowiada w $([math]::Round($ms, 1)) ms." } }
$lost = 100 - 10 * $web.Count
if ($lost -ge 30) { Bad "Internet gubi $lost % pakietów." 'net_refresh' } elseif ($lost) { "Zgubiono $lost % pakietów. Dokładniej pokaże to 60-sekundowy test w zakładce Sieć i DNS." } else { Ok "Internet nie gubi pakietów, ping $([math]::Round(($web | Measure-Object -Average).Average)) ms." }

#@ zweryfikuj_dns check
#s 1
#t Zweryfikuj DNS
#d Sprawdza, czy adresy stron zamieniają się na IP i jak szybko.
Clear-DnsClientCache
$ms = foreach ($h in 'www.microsoft.com', 'store.steampowered.com', 'www.cloudflare.com') { try { (Measure-Command { Resolve-DnsName $h -Type A -DnsOnly -ErrorAction Stop }).TotalMilliseconds } catch { } }
$ms = @($ms)
if (-not $ms.Count) { Bad 'DNS nie działa, więc strony się nie otworzą.' 'net_refresh' } else { $avg = [math]::Round(($ms | Measure-Object -Average).Average); if ($avg -gt 200) { "DNS działa, ale wolno: $avg ms. Szybszy wybierzesz w zakładce Sieć i DNS." } else { Ok "DNS działa, średnio $avg ms." } }

#@ sprawdz_ochrone_w_czasie_rzeczywistym_de check
#s 1
#t Sprawdź ochronę w czasie rzeczywistym Defendera
#d Sprawdza, czy antywirus działa i ma świeże definicje.
$other = @(Get-CimInstance -Namespace root/SecurityCenter2 AntiVirusProduct -ErrorAction SilentlyContinue | Where-Object { $_.displayName -notmatch 'Defender' -and ($_.productState -band 0x1000) })
if ($other.Count) { Ok "Chroni Cię $($other[0].displayName)."; exit }
$s = Get-MpComputerStatus
if (-not $s.RealTimeProtectionEnabled) { Bad 'Ochrona w czasie rzeczywistym jest wyłączona.' 'protection_on' } else { Ok 'Ochrona w czasie rzeczywistym działa.' }
if ($s.AntivirusSignatureAge -gt 7) { Bad "Definicje wirusów mają $($s.AntivirusSignatureAge) dni." 'defender_update' } else { Ok 'Definicje wirusów są aktualne.' }

#@ sprawdz_stan_zapory_windows check
#s 1
#t Sprawdź stan zapory Windows
#d Sprawdza, czy zapora działa we wszystkich sieciach.
$off = @(Get-NetFirewallProfile | Where-Object { "$($_.Enabled)" -ne 'True' })
$other = @(Get-CimInstance -Namespace root/SecurityCenter2 FirewallProduct -ErrorAction SilentlyContinue)
if ($off.Count -and $other.Count) { Ok "Zaporą zajmuje się $($other[0].displayName)." } elseif ($off.Count) { Bad "Zapora jest wyłączona dla sieci: $(($off | ForEach-Object Name) -join ', ')." 'protection_on' } else { Ok 'Zapora działa we wszystkich sieciach.' }

#@ sprawdz_historie_ochrony_windows check
#s 1
#t Sprawdź historię ochrony Windows
#d Sprawdza, czy Defender miał ostatnio zagrożenie, którego nie usunął.
$since = (Get-Date).AddDays(-30)
$fail = @(Get-WinEvent -FilterHashtable @{ LogName = 'Microsoft-Windows-Windows Defender/Operational'; Id = 1008, 1118, 1119; StartTime = $since } -ErrorAction SilentlyContinue)
$found = @(Get-WinEvent -FilterHashtable @{ LogName = 'Microsoft-Windows-Windows Defender/Operational'; Id = 1116; StartTime = $since } -ErrorAction SilentlyContinue)
if ($fail.Count) { Bad "Defender nie poradził sobie z zagrożeniem $($fail[0].TimeCreated). Uruchom skanowanie." 'defender_scan' } elseif ($found.Count) { Ok "Defender wykrył w 30 dni zagrożenia ($($found.Count)) i zgłosił, że się nimi zajął." } else { Ok 'Brak zagrożeń w ostatnich 30 dniach.' }

#@ sprawdz_stan_smartscreen check
#s 1
#t Sprawdź stan SmartScreen
#d Sprawdza, czy SmartScreen ostrzega przed groźnymi plikami.
$a = (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer' -ErrorAction SilentlyContinue).SmartScreenEnabled
$b = (Get-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\System' -ErrorAction SilentlyContinue).EnableSmartScreen
if ($a -eq 'Off' -or $b -eq 0) { Bad 'SmartScreen jest wyłączony, więc Windows nie ostrzega przed groźnymi plikami.' 'smartscreen_on' } else { Ok 'SmartScreen jest włączony.' }

#@ sprawdz_bledy_urzadzen_w_menedzerze_urza check
#s 1
#t Sprawdź błędy urządzeń w Menedżerze urządzeń
#d Sprawdza, czy któreś urządzenie nie działa.
$d = @(Get-PnpDevice -PresentOnly | Where-Object { $_.Status -eq 'Error' -and "$($_.Problem)" -ne 'CM_PROB_DISABLED' })
if ($d.Count) { Bad "Nie działa: $(($d | ForEach-Object { if ($_.FriendlyName) { $_.FriendlyName } else { 'nieznane urządzenie' } }) -join ', ')." 'devices_fix' } else { Ok 'Wszystkie urządzenia działają.' }

#@ sprawdz_oczekujacy_restart_windows check
#s 1
#t Sprawdź oczekujący restart Windows
#d Sprawdza, czy Windows czeka na restart po aktualizacji.
$wait = @('HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending', 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired' | Where-Object { Test-Path $_ })
if ($wait.Count) { Bad 'Windows czeka na restart, żeby dokończyć aktualizację.' 'restart_pc' } else { Ok 'Windows nie czeka na restart.' }

#@ sprawdz_aktualizacje_windows check
#s 12
#t Sprawdź aktualizacje Windows
#d Sprawdza, czy są nowe aktualizacje Windows.
$r = (New-Object -ComObject Microsoft.Update.Session).CreateUpdateSearcher().Search("IsInstalled=0 and IsHidden=0 and Type='Software' and BrowseOnly=0")
# definicje Defendera przychodzą kilka razy dziennie i instalują się same
$list = @($r.Updates | Where-Object Title -notmatch 'KB2267602')
if ($list.Count) { Bad "Czekające aktualizacje Windows: $($list.Count)." 'wu_install'; $list | ForEach-Object Title } else { Ok 'Windows jest aktualny.' }

#@ sprawdz_sterownik_lan_i_wi_fi check
#s 12
#t Sprawdź sterownik LAN i Wi-Fi
#t Sprawdź sterownik audio
#t Zweryfikuj datę sterownika chipsetu
#t Zweryfikuj sterownik kontrolera pamięci
#d Sprawdza w Windows Update, czy są nowsze sterowniki.
$r = (New-Object -ComObject Microsoft.Update.Session).CreateUpdateSearcher().Search("IsInstalled=0 and IsHidden=0 and Type='Driver'")
if ($r.Updates.Count) { Bad "Windows Update ma nowsze sterowniki: $($r.Updates.Count)." 'driver_all'; foreach ($u in $r.Updates) { $u.Title } } else { Ok 'Windows Update nie ma nowszych sterowników.' }

#@ sprawdz_sterowniki_bez_podpisu_cyfrowego check
#s 3
#t Sprawdź sterowniki bez podpisu cyfrowego
#t Sprawdź podpis cyfrowy sterownika
#d Sprawdza, czy wszystkie sterowniki mają podpis cyfrowy.
$d = @(Get-CimInstance Win32_PnPSignedDriver | Where-Object { $_.IsSigned -eq $false -and $_.DriverVersion })
if ($d.Count) { "Sterowniki bez podpisu: $(($d | ForEach-Object DeviceName) -join ', '). To częste przy niszowym sprzęcie." } else { Ok 'Wszystkie sterowniki mają podpis cyfrowy.' }

#@ zrob_inwentaryzacje_autostartu check
#s 1
#t Zrób inwentaryzację autostartu
#t Przejrzyj aplikacje z uprawnieniami startowymi
#t Przejrzyj aplikacje uruchamiane przy starcie
#t Sprawdź konflikty aplikacji startowych
#d Sprawdza, ile programów startuje razem z Windows.
$on = { param($root, $name) $v = (Get-Item "$root\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run" -ErrorAction SilentlyContinue); $b = if ($v) { $v.GetValue($name) }; -not $b -or ($b[0] -band 1) -eq 0 }
$apps = @(foreach ($root in 'HKCU:', 'HKLM:') { $k = Get-Item "$root\Software\Microsoft\Windows\CurrentVersion\Run" -ErrorAction SilentlyContinue; if ($k) { $k.GetValueNames() | Where-Object { $_ -and (& $on $root $_) } | ForEach-Object { [pscustomobject]@{ Name = $_; Mine = $root -eq 'HKCU:' } } } })
$mine = @($apps | Where-Object Mine)
if ($mine.Count -gt 6) { Bad "Z Windows startuje $($apps.Count) programów, z czego $($mine.Count) możesz łatwo wyłączyć." 'startup_pick' } else { Ok "Z Windows startuje $($apps.Count) programów. To rozsądna liczba." }
$apps | ForEach-Object Name

#@ sprawdz_wykorzystanie_ram check
#s 1
#t Sprawdź wykorzystanie RAM
#t Sprawdź zapas wolnej pamięci
#t Sprawdź procesy z największym użyciem RAM
#t Zidentyfikuj procesy zużywające pamięć
#d Sprawdza, czy nie brakuje wolnej pamięci RAM.
$o = Get-CimInstance Win32_OperatingSystem
$free = [math]::Round(100 * $o.FreePhysicalMemory / $o.TotalVisibleMemorySize)
$top = @(Get-Process | Group-Object ProcessName | ForEach-Object { [pscustomobject]@{ Name = $_.Name; MB = [math]::Round(($_.Group | Measure-Object WorkingSet64 -Sum).Sum / 1MB) } } | Sort-Object MB -Descending | Select-Object -First 5)
if ($free -lt 12) { Bad "Zostało tylko $free % wolnego RAM-u. Najwięcej zajmuje $($top[0].Name): $($top[0].MB) MB." 'apps_close' } else { Ok "Wolne jest $free % RAM-u." }
$top | ForEach-Object { "$($_.MB) MB   $($_.Name)" }

#@ sprawdz_plik_stronicowania check
#s 1
#t Sprawdź plik stronicowania
#t Sprawdź konfigurację pliku stronicowania
#d Sprawdza, czy Windows ma plik stronicowania. Bez niego gry potrafią się wyłączać.
$auto = (Get-CimInstance Win32_ComputerSystem).AutomaticManagedPagefile
$u = @(Get-CimInstance Win32_PageFileUsage)
if (-not $u.Count) { Bad 'Plik stronicowania jest wyłączony. Gry mogą się przez to wyłączać.' 'pagefile_auto' } else { Ok "Plik stronicowania działa$(if ($auto) { ', zarządza nim Windows' })." }

#@ sprawdz_bledy_pamieci_w_podgladzie_zdarz check
#s 1
#t Sprawdź błędy pamięci w Podglądzie zdarzeń
#d Sprawdza wynik ostatniego testu pamięci Windows.
$e = Get-WinEvent -FilterHashtable @{ LogName = 'System'; ProviderName = 'Microsoft-Windows-MemoryDiagnostics-Results' } -MaxEvents 1 -ErrorAction SilentlyContinue
if (-not $e) { Ok 'Brak zgłoszonych błędów pamięci.' } elseif ($e.Id -in 1102, 1202) { Bad "Test pamięci z $($e.TimeCreated) znalazł błędy. Wczytaj domyślne ustawienia BIOS-u i powtórz test." 'bios_restart' } else { Ok "Ostatni test pamięci ($($e.TimeCreated)) nie znalazł błędów." }

#@ sprawdz_wolne_miejsce_na_woluminach check
#s 1
#t Sprawdź wolne miejsce na woluminach
#t Sprawdź wolne miejsce na SSD
#d Sprawdza, czy na dyskach nie kończy się miejsce.
foreach ($v in Get-Volume | Where-Object { $_.DriveLetter -and "$($_.DriveType)" -eq 'Fixed' -and $_.Size } | Sort-Object DriveLetter) {
    $p = [math]::Round(100 * $v.SizeRemaining / $v.Size); $gb = [math]::Round($v.SizeRemaining / 1GB)
    $sys = "$($v.DriveLetter):" -eq $env:SystemDrive
    if ("$($v.HealthStatus)" -ne 'Healthy' -and $sys) { Bad "Dysk $($v.DriveLetter): zgłasza błędy systemu plików." 'chkdsk_fix' }
    if ($sys -and ($p -lt 10 -or $gb -lt 15)) { Bad "Na dysku Windows zostało $gb GB ($p %)." 'temp_clean' }
    elseif ($p -lt 5) { Bad "Na dysku $($v.DriveLetter): zostało $gb GB ($p %)." 'archive_move' }
    else { Ok "Dysk $($v.DriveLetter): $gb GB wolnego ($p %)." }
}

#@ przejrzyj_folder_pobrane check
#s 1
#t Przejrzyj folder Pobrane
#d Sprawdza, czy stare pliki w Pobranych nie zajmują dużo miejsca.
$old = @(Get-ChildItem "$env:USERPROFILE\Downloads" -Recurse -File -ErrorAction SilentlyContinue | Where-Object { $_.Length -gt 100MB -and $_.LastWriteTime -lt (Get-Date).AddDays(-180) -and $_.LastAccessTime -lt (Get-Date).AddDays(-180) })
$gb = [math]::Round(($old | Measure-Object Length -Sum).Sum / 1GB, 1)
if ($gb -ge 10) { Bad "W Pobranych leży $gb GB dużych plików nieużywanych od pół roku." 'archive_move' } else { Ok "Stare duże pliki w Pobranych zajmują $gb GB." }

#@ znajdz_duze_pliki_uzytkownika check
#s 7
#t Znajdź duże pliki użytkownika
#d Szuka największych plików na Pulpicie, w Dokumentach i Pobranych.
$dirs = @('Desktop', 'MyDocuments' | ForEach-Object { [Environment]::GetFolderPath($_) }) + "$env:USERPROFILE\Downloads" | Where-Object { Test-Path $_ }
$f = @(Get-ChildItem $dirs -File -Recurse -ErrorAction SilentlyContinue | Where-Object Length -gt 500MB | Sort-Object Length -Descending | Select-Object -First 15)
if ($f.Count) { "Pliki większe niż 500 MB: $($f.Count)"; $f | ForEach-Object { "$([math]::Round($_.Length / 1GB, 1)) GB   $($_.FullName)" } } else { Ok 'Nie ma plików większych niż 500 MB.' }

#@ sprawdz_konfiguracje_ip_i_dns_kart_sieci check
#s 2
#t Sprawdź konfigurację IP i DNS kart sieciowych
#t Sprawdź tablicę routingu sieci
#d Sprawdza, czy komputer ma prawidłowy adres IP, bramę i DNS.
$c = @(Get-NetIPConfiguration -ErrorAction SilentlyContinue | Where-Object { $_.IPv4DefaultGateway })
if (-not $c.Count) { Bad 'Żadna karta nie ma połączenia z internetem.' 'net_refresh'; exit }
foreach ($n in $c) {
    $ip = @($n.IPv4Address.IPAddress)[0]; $dns = @($n.DNSServer | ForEach-Object ServerAddresses)
    if ("$ip" -like '169.254.*' -or -not $dns.Count) { Bad "$($n.InterfaceAlias): router nie podał adresu lub DNS." 'net_refresh' } else { Ok "$($n.InterfaceAlias): adres $ip, brama $(@($n.IPv4DefaultGateway.NextHop)[0])." }
}

#@ sprawdz_konfiguracje_proxy_windows check
#s 1
#t Sprawdź konfigurację proxy Windows
#d Sprawdza, czy ruch nie idzie przez serwer proxy. Złośliwe programy czasem go ustawiają.
$u = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings'
if ($u.ProxyEnable -eq 1) { Bad "Ruch idzie przez proxy $($u.ProxyServer). Jeśli to nie Twoje ustawienie, wyłącz je." 'proxy_off' } else { Ok 'Windows nie używa proxy.' }

#@ sprawdz_dostepne_punkty_przywracania check admin
#s 2
#t Sprawdź dostępne punkty przywracania
#d Sprawdza, czy masz świeży punkt przywracania.
$p = @(Get-ComputerRestorePoint -ErrorAction SilentlyContinue)
$last = $p | ForEach-Object { $_.ConvertToDateTime($_.CreationTime) } | Sort-Object -Descending | Select-Object -First 1
if (-not $last) { Bad 'Nie masz żadnego punktu przywracania.' 'restore_point' } elseif ($last -lt (Get-Date).AddDays(-30)) { Bad "Ostatni punkt przywracania jest z $($last.ToString('dd.MM.yyyy'))." 'restore_point' } else { Ok "Ostatni punkt przywracania: $($last.ToString('dd.MM.yyyy'))." }

#@ zweryfikuj_kopie_zapasowe check
#s 1
#t Zweryfikuj kopie zapasowe
#d Sprawdza, czy działa Historia plików albo OneDrive.
$fh = Test-Path "$env:LOCALAPPDATA\Microsoft\Windows\FileHistory\Configuration\Config*.xml"
$od = Get-Process OneDrive -ErrorAction SilentlyContinue
if ($fh -or $od) { Ok "Kopia plików: $(if ($fh) { 'Historia plików' } else { 'OneDrive' })." } else { 'Nie widać Historii plików ani OneDrive. Ważne pliki warto mieć też w innym miejscu.' }

#@ sprawdz_status_szyfrowania_bitlocker check admin
#s 3
#t Sprawdź status szyfrowania BitLocker
#t Sprawdź szyfrowanie urządzenia
#d Sprawdza, czy dysk Windows jest zaszyfrowany.
$v = Get-BitLockerVolume -MountPoint $env:SystemDrive -ErrorAction SilentlyContinue
if (-not $v) { 'Ta wersja Windows nie ma BitLockera.' } elseif ("$($v.ProtectionStatus)" -eq 'On') { Ok 'Dysk Windows jest zaszyfrowany.' } else { 'Dysk Windows nie jest zaszyfrowany. Na komputerze stacjonarnym to normalne.' }

#@ przejrzyj_funkcje_opcjonalne_windows check admin
#s 5
#t Przejrzyj funkcje opcjonalne Windows
#d Sprawdza, czy nie działa przestarzały i niebezpieczny protokół SMB 1.
$s = (Get-WindowsOptionalFeature -Online -FeatureName SMB1Protocol -ErrorAction SilentlyContinue).State
if ("$s" -eq 'Enabled') { Bad 'Działa SMB 1, stary protokół z groźnymi lukami.' 'smb1_off' } else { Ok 'Nie ma włączonych niebezpiecznych funkcji.' }

#@ sprawdz_urzadzenia_audio check
#s 1
#t Sprawdź urządzenia audio
#t Sprawdź dostępne urządzenia audio
#d Sprawdza, czy Windows ma działające urządzenie dźwiękowe.
$a = @(Get-PnpDevice -Class AudioEndpoint -PresentOnly -Status OK -ErrorAction SilentlyContinue | Where-Object InstanceId -like '*{0.0.0.*')
if ($a.Count) { Ok "Działające głośniki i słuchawki: $($a.Count)."; $a | ForEach-Object FriendlyName } else { Bad 'Windows nie widzi głośników ani słuchawek.' 'driver_audio' }

#@ sprawdz_opoznienie_audio_bluetooth check
#s 1
#t Sprawdź opóźnienie audio Bluetooth
#d Sprawdza, czy używasz słuchawek Bluetooth, które w grach opóźniają dźwięk.
$b = @(Get-PnpDevice -Class AudioEndpoint -PresentOnly -Status OK -ErrorAction SilentlyContinue | Where-Object FriendlyName -match 'Bluetooth|Hands-Free|AirPods')
if ($b.Count) { "Dźwięk przez Bluetooth: $($b[0].FriendlyName). Ma zwykle 100-300 ms opóźnienia, do gier lepszy jest kabel." } else { Ok 'Dźwięk nie idzie przez Bluetooth.' }

#@ zweryfikuj_ustawienia_powiadomien check
#s 1
#t Zweryfikuj ustawienia powiadomień
#d Sprawdza, czy powiadomienia są włączone.
$v = (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\PushNotifications' -ErrorAction SilentlyContinue).ToastEnabled
if ($v -eq 0) { 'Wszystkie powiadomienia są wyłączone.' } else { Ok 'Powiadomienia działają. NEXUS może je wyciszać podczas gry (zakładka Gaming).' }

#@ sprawdz_ustawienia_game_dvr check
#s 1
#t Sprawdź ustawienia Game DVR
#d Sprawdza, czy Windows nie nagrywa gier w tle.
$a = (Get-ItemProperty 'HKCU:\System\GameConfigStore' -ErrorAction SilentlyContinue).GameDVR_Enabled
$b = (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\GameDVR' -ErrorAction SilentlyContinue).HistoricalCaptureEnabled
if ($b -eq 1 -and $a -ne 0) { Bad 'Windows stale nagrywa grę w tle, co zabiera FPS.' 'tweak:game_mode_on' } else { Ok 'Windows nie nagrywa gier w tle.' }

#@ sprawdz_preferowany_procesor_graficzny_a check
#s 1
#t Sprawdź preferowany procesor graficzny aplikacji
#d Sprawdza, czy żaden program nie jest ustawiony na słabszą kartę.
$k = Get-Item 'HKCU:\Software\Microsoft\DirectX\UserGpuPreferences' -ErrorAction SilentlyContinue
$weak = @(if ($k) { $k.GetValueNames() | Where-Object { $_ -like '*.exe' -and "$($k.GetValue($_))" -match 'GpuPreference=1;' } })
if ($weak.Count) { Bad "Na słabszej karcie działa: $(($weak | Split-Path -Leaf) -join ', ')." 'gpu_prefs_reset' } else { Ok 'Żaden program nie jest ustawiony na słabszą kartę.' }

#@ zweryfikuj_plan_zasilania check
#s 1
#t Zweryfikuj plan zasilania
#d Sprawdza, czy plan zasilania nie ogranicza komputera.
$o = powercfg.exe /getactivescheme
$name = [regex]::Match("$o", '\((.+)\)').Groups[1].Value
if ("$o" -match 'a1841308-3541-4fab-bc81-f71556f20b4a') { Bad 'Działa plan oszczędzania energii, który spowalnia gry.' 'power_high' } else { Ok "Plan zasilania: $name. Nie ogranicza gier." }

#@ sprawdz_jakosc_polaczenia_przewodowego check
#s 1
#t Sprawdź jakość połączenia przewodowego
#d Sprawdza prędkość połączenia kablem.
$a = @(Get-NetAdapter -Physical | Where-Object { "$($_.Status)" -eq 'Up' -and "$($_.MediaType)" -eq '802.3' })
if (-not $a.Count) { 'Komputer nie jest podłączony kablem.' }
foreach ($n in $a) { if ($n.Speed -le 100000000) { Bad "$($n.Name) działa tylko z $($n.LinkSpeed). Zwykle winny jest kabel: odśwież połączenie, a jeśli to nie pomoże, wymień go." 'net_refresh' } else { Ok "$($n.Name): $($n.LinkSpeed)." } }

#@ zweryfikuj_sile_sygnalu_wi_fi check
#s 1
#t Zweryfikuj siłę sygnału Wi-Fi
#t Sprawdź zajętość kanałów Wi-Fi
#d Sprawdza siłę sygnału Wi-Fi i liczbę sieci w okolicy.
$info = netsh.exe wlan show interfaces | Out-String
$s = [regex]::Match($info, '(\d+)%')
if (-not $s.Success) { Ok 'Nie używasz teraz Wi-Fi.'; exit }
$p = [int]$s.Groups[1].Value
if ($p -lt 50) { "Sygnał Wi-Fi jest słaby: $p %. Pomoże kabel albo mniejsza odległość od routera." } else { Ok "Sygnał Wi-Fi: $p %." }
$ch = [regex]::Match($info, '(?m)^\s*(Channel|Kana.|Canal)\s*:\s*(\d+)')
if ($ch.Success -and [int]$ch.Groups[2].Value -le 14 -and $info -notmatch '6 GHz') { "Pasmo 2,4 GHz (kanał $($ch.Groups[2].Value)). Jeśli router ma też sieć 5 GHz, połącz się z nią: zwykle jest szybsza i mniej zatłoczona." }
"Sieci w okolicy: $(@((netsh.exe wlan show networks) -match '^SSID').Count)"

#@ sprawdz_obciazenie_sieci_przez_aplikacje check
#s 3
#t Sprawdź obciążenie sieci przez aplikacje
#d Przez 2 sekundy sprawdza, czy coś nie pobiera danych w tle.
$a = Get-NetAdapterStatistics | Measure-Object ReceivedBytes, SentBytes -Sum
Start-Sleep 2
$b = Get-NetAdapterStatistics | Measure-Object ReceivedBytes, SentBytes -Sum
$mb = [math]::Round((($b | Measure-Object Sum -Sum).Sum - ($a | Measure-Object Sum -Sum).Sum) * 8 / 2 / 1MB, 1)
if ($mb -gt 20) { Bad "Coś używa teraz internetu z prędkością $mb Mb/s." 'apps_close' } else { Ok "Sieć jest prawie wolna: $mb Mb/s." }

#@ przejrzyj_uprawnienia_lokalizacji_aplika check
#s 1
#t Przejrzyj uprawnienia lokalizacji aplikacji
#t Przejrzyj uprawnienia mikrofonu
#t Przejrzyj uprawnienia kamery
#d Pokazuje, które aplikacje używały w ostatnim tygodniu lokalizacji, mikrofonu i kamery.
$root = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore'
$since = (Get-Date).AddDays(-7).ToFileTimeUtc()
foreach ($c in ([ordered]@{ location = 'Lokalizacja'; microphone = 'Mikrofon'; webcam = 'Kamera' }).GetEnumerator()) {
    $used = @(Get-ChildItem "$root\$($c.Key)" -Recurse -ErrorAction SilentlyContinue | Where-Object { [int64]$_.GetValue('LastUsedTimeStart') -gt $since } | ForEach-Object { (($_.PSChildName -split '#')[-1] -split '_')[0] } | Sort-Object -Unique)
    "$($c.Value): $(if ($used.Count) { $used -join ', ' } else { 'nikt nie używał' })"
}

#@ sprawdz_uprawnienia_aplikacji_dzialajacy check
#s 1
#t Sprawdź uprawnienia aplikacji działających w tle
#d Sprawdza, czy przeglądarki nie działają po zamknięciu.
$v = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\BackgroundAccessApplications' -ErrorAction SilentlyContinue
if ($v.GlobalUserDisabled -eq 1) { Ok 'Aplikacje ze Sklepu nie działają w tle.' } else { 'Aplikacje ze Sklepu mogą działać w tle. Zużywają mało zasobów, więc możesz to zostawić.' }

#@ przejrzyj_dane_diagnostyczne_windows check
#s 1
#t Przejrzyj dane diagnostyczne Windows
#d Sprawdza, ile danych diagnostycznych wysyła Windows.
$p = (Get-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\DataCollection' -ErrorAction SilentlyContinue).AllowTelemetry
if ($null -ne $p -and $p -le 1) { Ok 'Windows wysyła tylko wymagane dane.' } else { Bad 'Windows może wysyłać więcej danych diagnostycznych, niż musi.' 'tweak:telemetry_min' }

#@ sprawdz_synchronizacje_ustawien check
#s 1
#t Sprawdź synchronizację ustawień
#d Sprawdza, czy Windows synchronizuje ustawienia z kontem Microsoft.
$v = (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\SettingSync' -ErrorAction SilentlyContinue).SyncPolicy
if ($v -eq 5) { Ok 'Ustawienia zostają na tym komputerze.' } else { 'Windows może synchronizować ustawienia z kontem Microsoft. Jeśli masz kilka komputerów, to wygodne.' }

#@ przejrzyj_zainstalowane_programy check
#s 1
#t Przejrzyj zainstalowane programy
#d Szuka programów znanych z psucia Windows: „aktualizatorów sterowników” i „czyścicieli”.
$k = 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\*'
$a = @(Get-ItemProperty $k -ErrorAction SilentlyContinue | Where-Object DisplayName | ForEach-Object DisplayName | Sort-Object -Unique)
$bad = @($a | Where-Object { $_ -match 'Driver ?Booster|DriverPack|Driver ?Easy|Driver Updater|Reimage|Restoro|Fortect|PC Cleaner|Registry Cleaner|Segurazo|ByteFence|Web ?Companion|PC Accelerate' })
if ($bad.Count) { Bad "Te programy lepiej odinstalować: $($bad -join ', ')." 'apps_remove_open' } else { Ok "Wśród $($a.Count) programów nie ma znanych szkodników." }

#@ sprawdz_logi_awarii_aplikacji check
#s 1
#t Sprawdź logi awarii aplikacji
#d Sprawdza, czy któryś program często się wyłącza.
$e = @(Get-WinEvent -FilterHashtable @{ LogName = 'Application'; ProviderName = 'Application Error'; Id = 1000; StartTime = (Get-Date).AddDays(-7) } -ErrorAction SilentlyContinue)
$g = @($e | Group-Object { "$($_.Properties[0].Value)" } | Sort-Object Count -Descending)
if ($g.Count -and $g[0].Count -ge 3) { "Najczęściej w tym tygodniu wyłączał się $($g[0].Name): $($g[0].Count) razy. Zainstaluj go ponownie, jeśli Ci to przeszkadza." } else { Ok 'Żaden program nie wyłącza się regularnie.' }

#@ cs2_vsync_off change
#s 1
#n Wyłącz V-Sync w CS2
#d Wyłącza V-Sync w CS2. Zamknij wcześniej grę.
#include undo
#include cs2
Set-Cs2Value (Get-Cs2File 'cs2_video.txt') 'setting.mat_vsync' '0'
#undo
#include undo
#include cs2
Restore-Cs2

#@ cs2_reflex_on change
#s 1
#n Włącz NVIDIA Reflex w CS2
#d Włącza NVIDIA Reflex w CS2. Zamknij wcześniej grę.
#include undo
#include cs2
Set-Cs2Value (Get-Cs2File 'cs2_video.txt') 'setting.r_low_latency' '1'
#undo
#include undo
#include cs2
Restore-Cs2

#@ shader_clean change
#s 20
#n Wyczyść shadery gier
#d Usuwa zapisane shadery DirectX, NVIDIA i AMD. Gry utworzą je ponownie.
#w Pierwsze uruchomienie każdej gry może przez chwilę przycinać. Zamknij wcześniej gry.
$dirs = "$env:LOCALAPPDATA\D3DSCache", "$env:LOCALAPPDATA\NVIDIA\DXCache", "$env:LOCALAPPDATA\NVIDIA\GLCache", "$env:USERPROFILE\AppData\LocalLow\NVIDIA\PerDriverVersion\DXCache", "$env:LOCALAPPDATA\AMD\DxCache", "$env:LOCALAPPDATA\AMD\VkCache" | Where-Object { Test-Path $_ }
$files = @(Get-ChildItem $dirs -Recurse -File -ErrorAction SilentlyContinue); $before = ($files | Measure-Object Length -Sum).Sum
$files | Remove-Item -Force -ErrorAction SilentlyContinue
$after = (Get-ChildItem $dirs -Recurse -File -ErrorAction SilentlyContinue | Measure-Object Length -Sum).Sum
"Zwolniono $([math]::Round(($before - $after) / 1GB, 1)) GB. Pliki używane przez działające programy zostały."

#@ services_fix change admin
#s 5
#n Przywróć ważne usługi Windows
#d Przywraca wyłączonym ważnym usługom Windows ich zwykły sposób uruchamiania i je włącza.
#include undo
$normal = [ordered]@{ RpcSs = 'Automatic'; Dhcp = 'Automatic'; Dnscache = 'Automatic'; BFE = 'Automatic'; mpssvc = 'Automatic'; EventLog = 'Automatic'; Winmgmt = 'Automatic'; CryptSvc = 'Automatic'; wuauserv = 'Manual'; BITS = 'Manual'; Audiosrv = 'Automatic'; AudioEndpointBuilder = 'Automatic'; Schedule = 'Automatic'; ProfSvc = 'Automatic'; PlugPlay = 'Manual'; TrustedInstaller = 'Manual'; AppXSvc = 'Manual' }
foreach ($n in $normal.Keys) {
    $s = Get-Service $n -ErrorAction SilentlyContinue
    if (-not $s -or "$($s.StartType)" -ne 'Disabled') { continue }
    Add-Undo @{ key = $n }
    try { Set-Service $n -StartupType $normal[$n]; if ($normal[$n] -eq 'Automatic') { Start-Service $n }; "Przywrócono: $($s.DisplayName)" } catch { "Nie udało się: $($s.DisplayName). $($_.Exception.Message)" }
}
#undo
#include undo
foreach ($i in (Read-Undo)) { if ($i.key -match '^\w+$') { Set-Service $i.key -StartupType Disabled; "Wyłączono ponownie: $($i.key)" } }

#@ sfc_repair change admin
#s 600
#n Napraw pliki systemowe Windows
#d Naprawia uszkodzone pliki systemowe Windows.
[Console]::OutputEncoding = [Text.Encoding]::Unicode
$o = (sfc.exe /scannow | Out-String) -replace "`0", ''
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$o -split "`n" | Where-Object { $_.Trim() } | Select-Object -Last 3

#@ dism_repair change admin
#s 600
#n Napraw magazyn składników Windows
#d Naprawia magazyn składników Windows. Może pobrać pliki z Windows Update.
$s = "$((Repair-WindowsImage -Online -RestoreHealth).ImageHealthState)"
if ($s -ne 'Healthy') { throw "Windows nie naprawił magazynu ($s)." }
'Naprawiono magazyn składników Windows.'

#@ chkdsk_fix change admin
#s 10
#n Napraw system plików
#d Naprawia znalezione błędy systemu plików na dysku Windows. Część napraw kończy się przy restarcie.
#w Przed naprawą zrób kopię ważnych plików.
"Wynik: $(Repair-Volume -DriveLetter $env:SystemDrive[0] -SpotFix)"
'Uruchom komputer ponownie, żeby dokończyć naprawę.'

#@ trim_on change admin
#s 1
#n Włącz TRIM
#d Włącza TRIM dla dysków SSD.
fsutil.exe behavior set DisableDeleteNotify NTFS 0 | Out-Null
if ((fsutil.exe behavior query DisableDeleteNotify | Out-String) -match 'NTFS DisableDeleteNotify = 1') { throw 'Windows nie zapisał ustawienia.' }
'Włączono TRIM.'

#@ net_refresh change admin
#s 12
#n Odśwież połączenie z siecią
#d Uruchamia ponownie kartę sieciową i czyści pamięć DNS.
#w Internet zniknie na kilka sekund. Nie uruchamiaj podczas gry ani pobierania.
$a = @(Get-NetAdapter -Physical | Where-Object { "$($_.Status)" -in 'Up', 'Disconnected' -and "$($_.AdminStatus)" -eq 'Up' })
foreach ($n in $a | Where-Object { "$($_.Status)" -eq 'Up' }) { Restart-NetAdapter -Name $n.Name -Confirm:$false; "Uruchomiono ponownie: $($n.Name)" }
Clear-DnsClientCache
for ($i = 0; $i -lt 15 -and -not (Get-NetRoute -DestinationPrefix '0.0.0.0/0' -ErrorAction SilentlyContinue); $i++) { Start-Sleep 1 }
if (Get-NetRoute -DestinationPrefix '0.0.0.0/0' -ErrorAction SilentlyContinue) { 'Połączenie wróciło.' } else { throw 'Połączenie nie wróciło. Uruchom ponownie router.' }

#@ defender_scan change
#s 180
#n Przeskanuj komputer Defenderem
#d Uruchamia szybkie skanowanie Microsoft Defender.
Start-MpScan -ScanType QuickScan
$t = @(Get-MpThreat -ErrorAction SilentlyContinue | Where-Object IsActive)
if ($t.Count) { throw "Aktywne zagrożenia: $(($t | ForEach-Object ThreatName) -join ', '). Otwórz Zabezpieczenia Windows." }
'Skanowanie zakończone. Brak aktywnych zagrożeń.'

#@ smartscreen_on change admin
#s 1
#n Włącz SmartScreen
#d Włącza ostrzeżenia SmartScreen.
#include undo
#include reg
Set-Reg 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer' 'SmartScreenEnabled' 'Warn' 'String'
$p = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\System'
if ((Get-ItemProperty $p -ErrorAction SilentlyContinue).EnableSmartScreen -eq 0) { Set-Reg $p 'EnableSmartScreen' 1 }
'Włączono SmartScreen.'
#undo
#include undo
#include reg
Restore-Reg

#@ restart_pc restart
#s 60
#n Uruchom komputer ponownie
#d Uruchamia komputer ponownie w wybranym momencie, raz dla wszystkich zmian.
#w Zapisz pracę. „Cofnij” przerywa odliczanie.
$delay = 60
shutdown.exe /r /t $delay /c 'NEXUS: ponowne uruchomienie'
if ($LASTEXITCODE -ne 0) { throw 'Windows nie przyjął restartu.' }
New-Item -ItemType Directory -Force (Split-Path $undoFile) | Out-Null
Set-Content $undoFile '[]'
"Komputer uruchomi się ponownie o $((Get-Date).AddSeconds($delay).ToString('HH:mm'))."
#undo
shutdown.exe /a
if ($LASTEXITCODE -eq 0) { 'Restart anulowany.' } else { 'Nie było czego anulować.' }

#@ wu_install change admin
#s 600
#n Zainstaluj aktualizacje Windows
#d Pobiera i instaluje czekające aktualizacje Windows.
#w Może potrwać kilkanaście minut i wymagać restartu.
$session = New-Object -ComObject Microsoft.Update.Session
$found = $session.CreateUpdateSearcher().Search("IsInstalled=0 and IsHidden=0 and Type='Software' and BrowseOnly=0").Updates
$list = New-Object -ComObject Microsoft.Update.UpdateColl
foreach ($u in $found) { if ($u.EulaAccepted) { [void]$list.Add($u) } else { "Pominięto, wymaga zgody na licencję: $($u.Title)" } }
if (-not $list.Count) { 'Nie ma nic do zainstalowania.'; exit }
$d = $session.CreateUpdateDownloader(); $d.Updates = $list; [void]$d.Download()
$i = $session.CreateUpdateInstaller(); $i.Updates = $list; $r = $i.Install()
for ($n = 0; $n -lt $list.Count; $n++) { "$($list.Item($n).Title): $(if ($r.GetUpdateResult($n).ResultCode -eq 2) { 'zainstalowano' } else { 'nie udało się' })" }
if ($r.RebootRequired) { 'Uruchom komputer ponownie.' }

#@ driver_all change admin
#s 240
#n Zainstaluj nowsze sterowniki
#d Instaluje nowsze sterowniki z Windows Update. Wcześniej tworzy punkt przywracania.
#w Ekran, dźwięk lub internet mogą na chwilę zniknąć.
#include driver
Install-Drivers '*'

#@ pagefile_auto change admin
#s 2
#n Włącz plik stronicowania
#d Oddaje Windows zarządzanie plikiem stronicowania. Działa po restarcie.
$c = Get-CimInstance Win32_ComputerSystem
$c | Set-CimInstance -Property @{ AutomaticManagedPagefile = $true }
if (-not (Get-CimInstance Win32_ComputerSystem).AutomaticManagedPagefile) { throw 'Windows nie zapisał ustawienia.' }
'Włączono. Uruchom komputer ponownie.'

#@ smb1_off change admin
#s 30
#n Wyłącz SMB 1
#d Wyłącza stary protokół SMB 1.
#w Bardzo stare dyski sieciowe i drukarki mogą przestać działać.
#include undo
#include smb1
$on = @(Get-Smb1)
if (-not $on.Count) { 'Już wyłączone, nic nie zmieniono.'; exit }
Add-Undo @{ key = 'smb1'; on = $on }
Disable-WindowsOptionalFeature -Online -FeatureName SMB1Protocol -NoRestart -WarningAction SilentlyContinue | Out-Null
if (@(Get-Smb1).Count) { throw 'Windows nie wyłączył SMB 1.' }
'Wyłączono SMB 1. Zadziała w pełni po restarcie.'
#undo
#include undo
#include smb1
foreach ($i in (Read-Undo)) {
    $on = @($i.on | Where-Object { $_ -match '^SMB1Protocol(-\w+)?$' })
    # starsze wersje NEXUS nie zapisywały, które części działały
    $all = -not $on.Count
    if ($all) { $on = @('SMB1Protocol') }
    Enable-WindowsOptionalFeature -Online -FeatureName $on -All -NoRestart -WarningAction SilentlyContinue | Out-Null
    # Windows włącza też części, których wcześniej nie było
    $extra = @(Get-Smb1 | Where-Object { $_ -notin $on })
    if ($extra.Count -and -not $all) { Disable-WindowsOptionalFeature -Online -FeatureName $extra -NoRestart -WarningAction SilentlyContinue | Out-Null }
    $now = @(Get-Smb1)
    if (@($on | Where-Object { $_ -notin $now }).Count) { throw 'Windows nie włączył SMB 1.' }
}
'Włączono SMB 1.'

#@ proxy_off change
#s 1
#n Wyłącz proxy
#d Wyłącza proxy w ustawieniach Windows.
#w W sieci firmowej lub szkolnej proxy może być potrzebne.
#include undo
#include reg
Set-Reg 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings' 'ProxyEnable' 0
'Wyłączono proxy.'
#undo
#include undo
#include reg
Restore-Reg

#@ backup_open open
#s 1
#n Otwórz ustawienia kopii zapasowej
#d Otwiera ustawienia kopii zapasowej Windows.
Start-Process 'ms-settings:backup'
'Otwarto ustawienia kopii zapasowej.'

#@ apps_remove_open open
#s 1
#n Odinstaluj te programy
#d Otwiera listę programów do odinstalowania.
Start-Process 'ms-settings:appsfeatures'
'Otwarto Ustawienia > Aplikacje.'

#@ big_clean change admin
#s 240
#n Posprzątaj po aktualizacjach Windows
#d Usuwa Windows.old, resztki aktualizacji, stare sterowniki i duże zrzuty pamięci narzędziem Oczyszczanie dysku, które jest częścią Windows.
#w Po usunięciu Windows.old nie wrócisz do poprzedniej wersji Windows.
$tool = "$env:SystemRoot\System32\cleanmgr.exe"
if (-not (Test-Path $tool)) { throw 'Ten Windows nie ma narzędzia Oczyszczanie dysku.' }
$root = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\VolumeCaches'
$flag = 'StateFlags0707'
$names = 'Previous Installations', 'Update Cleanup', 'Windows Upgrade Log Files', 'Temporary Setup Files', 'Delivery Optimization Files', 'Device Driver Packages', 'System error memory dump files'
$before = (Get-PSDrive $env:SystemDrive.TrimEnd(':')).Free
try {
    foreach ($n in $names) { if (Test-Path "$root\$n") { New-ItemProperty "$root\$n" -Name $flag -Value 2 -PropertyType DWord -Force | Out-Null } }
    Start-Process $tool -ArgumentList '/sagerun:707' -Wait
} finally {
    Get-ChildItem $root | ForEach-Object { Remove-ItemProperty $_.PSPath -Name $flag -ErrorAction SilentlyContinue }
}
$gb = [math]::Round(((Get-PSDrive $env:SystemDrive.TrimEnd(':')).Free - $before) / 1GB, 1)
if ($gb -ge 0.1) { "Zwolniono $gb GB." } else { 'Nie było czego sprzątać.' }

#@ big_check check
#s 8
#n Sprawdź, co Windows zostawił na dysku
#d Mierzy Windows.old, resztki aktualizacji i zrzuty pamięci. Niczego nie usuwa.
$total = 0
$places = [ordered]@{ 'Windows.old' = "$env:SystemDrive\Windows.old"; 'Pobrane aktualizacje' = "$env:SystemRoot\SoftwareDistribution\Download"; 'Zrzut pamięci' = "$env:SystemRoot\MEMORY.DMP"; 'Resztki instalacji' = "$env:SystemDrive\`$WINDOWS.~BT" }
foreach ($p in $places.GetEnumerator()) {
    if (-not (Test-Path -LiteralPath $p.Value)) { continue }
    $size = (Get-ChildItem -LiteralPath $p.Value -Recurse -Force -File -ErrorAction SilentlyContinue | Measure-Object Length -Sum).Sum
    $total += $size
    "$($p.Key): $([math]::Round($size / 1GB, 1)) GB"
}
$gb = [math]::Round($total / 1GB, 1)
if ($gb -ge 3) { Bad "Windows zostawił na dysku $gb GB, których nie potrzebuje." 'big_clean' } else { Ok "Windows nie zostawił na dysku dużych resztek ($gb GB)." }

#@ boot_check check admin
#s 4
#n Sprawdź, co spowalnia start Windows
#d Czyta z dziennika Windows, ile trwały ostatnie starty i które programy je wydłużały.
$log = 'Microsoft-Windows-Diagnostics-Performance/Operational'
function Get-Data($e) { $h = @{}; ([xml]$e.ToXml()).Event.EventData.Data | ForEach-Object { $h[$_.Name] = $_.'#text' }; $h }
$boots = @(Get-WinEvent -FilterHashtable @{ LogName = $log; Id = 100 } -MaxEvents 5 -ErrorAction SilentlyContinue | ForEach-Object { [math]::Round([double](Get-Data $_).BootTime / 1000) })
if (-not $boots.Count) { 'Windows nie zapisał czasu żadnego startu.'; exit }
$avg = [math]::Round(($boots | Measure-Object -Average).Average)
"Ostatnie starty: $($boots -join ', ') s"
Get-WinEvent -FilterHashtable @{ LogName = $log; Id = 101, 102, 103 } -MaxEvents 60 -ErrorAction SilentlyContinue | ForEach-Object { $d = Get-Data $_; [pscustomobject]@{ Name = $(if ($d.FriendlyName) { $d.FriendlyName } else { $d.Name }); Ms = [double]$d.DegradationTime } } |
    Group-Object Name | ForEach-Object { [pscustomobject]@{ Name = $_.Name; S = [math]::Round(($_.Group | Measure-Object Ms -Maximum).Maximum / 1000, 1) } } | Sort-Object S -Descending | Select-Object -First 6 | ForEach-Object { "   $($_.Name): +$($_.S) s" }
if ($avg -gt 60) { Bad "Windows startuje średnio $avg s." 'startup_pick' } else { Ok "Windows startuje średnio $avg s." }

#@ ssd_check check admin
#s 3
#n Sprawdź zużycie dysków SSD
#d Pokazuje zużycie, temperaturę i przepracowane godziny, które podaje sam dysk.
foreach ($d in Get-PhysicalDisk) {
    $c = $d | Get-StorageReliabilityCounter -ErrorAction SilentlyContinue
    if (-not $c -or ($null -eq $c.Wear -and $null -eq $c.PowerOnHours)) { "$($d.FriendlyName): brak odczytu."; continue }
    if ($c.Temperature) { "$($d.FriendlyName): $($c.Temperature) C" }
    if ($c.PowerOnHours) { "   Godzin pracy: $($c.PowerOnHours)" }
    if ($d.MediaType -ne 'SSD') { continue }
    if ($c.Wear -ge 80) { Bad "$($d.FriendlyName): zużycie $($c.Wear) %. Zrób kopię plików i zaplanuj wymianę." 'backup_open' } else { Ok "$($d.FriendlyName): zużycie $($c.Wear) %." }
}

#@ battery_check check
#s 4
#n Sprawdź stan baterii
#d Porównuje obecną pojemność baterii z fabryczną.
if (-not (Get-CimInstance Win32_Battery -ErrorAction SilentlyContinue)) { Ok 'Ten komputer nie ma baterii.'; exit }
$file = Join-Path $env:TEMP "nexus-battery-$PID.xml"
powercfg.exe /batteryreport /xml /output $file | Out-Null
$b = ([xml](Get-Content $file -Raw)).BatteryReport.Batteries.Battery | Select-Object -First 1
Remove-Item $file -ErrorAction SilentlyContinue
$p = [math]::Round(100 * [double]$b.FullChargeCapacity / [double]$b.DesignCapacity)
"Cykle ładowania: $($b.CycleCount)"
if ($p -lt 60) { Bad "Bateria ma już tylko $p % fabrycznej pojemności." 'power_high' } else { Ok "Bateria ma $p % fabrycznej pojemności." }

#@ explorer_restart change
#s 3
#n Uruchom ponownie pasek zadań i Eksplorator
#d Wiele przełączników działa od razu po tym, bez wylogowania. Otwarte okna folderów się zamkną.
Get-Process explorer -ErrorAction SilentlyContinue | Where-Object SessionId -eq (Get-Process -Id $PID).SessionId | Stop-Process -Force
Start-Sleep -Seconds 2
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe }
'Pasek zadań i Eksplorator działają od nowa.'

#@ uptime_check check
#s 1
#n Sprawdź, od kiedy działa Windows
#d Windows bez ponownego uruchomienia przez wiele dni bywa wolniejszy i odkłada aktualizacje.
$boot = (Get-CimInstance Win32_OperatingSystem).LastBootUpTime
$days = [math]::Floor(((Get-Date) - $boot).TotalDays)
"Ostatnie uruchomienie: $($boot.ToString('dd.MM.yyyy HH:mm'))"
$fast = (Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Session Manager\Power' -ErrorAction SilentlyContinue).HiberbootEnabled -eq 1
$hib = (Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Power' -ErrorAction SilentlyContinue).HibernateEnabled -ne 0
if ($fast -and $hib) { 'Szybkie uruchamianie jest włączone: Zamknij nie zeruje tego czasu, robi to tylko Uruchom ponownie.' }
if ($days -ge 7) { Bad "Windows działa bez ponownego uruchomienia od $days dni." 'restart_pc' } else { Ok 'Windows był uruchomiony ponownie w ostatnim tygodniu.' }

#@ power_mode_check check
#s 1
#n Sprawdź tryb zasilania Windows
#d W planie Zrównoważony Windows ma jeszcze suwak trybu zasilania. Najlepsza efektywność energetyczna przy ładowarce obniża taktowanie w grach.
$k = Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Power\User\PowerSchemes' -ErrorAction SilentlyContinue
if (-not $k -or $k.ActivePowerScheme -ne '381b4222-f694-41f0-9685-ff5bb260df2e') { Ok 'Używasz innego planu niż Zrównoważony, więc tryb zasilania Windows nie działa.'; exit }
function Get-ModeName($g) {
    switch ($g) { '961cc777-2547-4f9d-8174-7d86181b8a7a' { 'Najlepsza efektywność energetyczna' } 'ded574b5-45a0-4f42-8737-46345c09c238' { 'Najlepsza wydajność' } default { 'Zrównoważony' } }
}
if (Get-CimInstance Win32_Battery -ErrorAction SilentlyContinue) { "Na baterii: $(Get-ModeName $k.ActiveOverlayDcPowerScheme)" }
$ac = $k.ActiveOverlayAcPowerScheme
if ($ac -eq '961cc777-2547-4f9d-8174-7d86181b8a7a') { Bad 'Przy ładowarce: Najlepsza efektywność energetyczna. To obniża wydajność w grach.' 'power_mode_open' } else { Ok "Przy ładowarce: $(Get-ModeName $ac)." }

#@ power_mode_open open
#s 2
#n Otwórz ustawienia trybu zasilania
#d Otwiera Ustawienia, w których wybierasz tryb zasilania, np. Najlepsza wydajność.
Start-Process 'ms-settings:powersleep'
'Otwarto Ustawienia > System > Zasilanie.'

#@ display_gpu_check check
#s 2
#n Sprawdź, do której karty podłączony jest monitor
#d W komputerze z osobną kartą graficzną monitor powinien być w złączu karty, nie płyty głównej. Inaczej gry tracą dużo FPS.
#include display
$strong = 'NVIDIA|Radeon RX|Radeon Pro|Arc\(TM\) [AB]\d|Arc [AB]\d'
if (-not @(Get-CimInstance Win32_VideoController | Where-Object { $_.Name -match $strong })) { Ok 'Nie ma osobnej karty graficznej, więc nie ma czego sprawdzać.'; exit }
if (Get-CimInstance Win32_Battery -ErrorAction SilentlyContinue) { Ok 'To laptop: ekrany łączy z kartą sam producent, więc tu nic nie przełożysz.'; exit }
$wrong = 0
foreach ($s in [Screens]::Active()) {
    $a = [Screens]::Adapter($s)
    $name = $s -replace '^\\\\\.\\', ''
    if ($a -match $strong) { "${name}: $a" } else { $wrong++; "${name}: $a. To złącze na płycie głównej. Przełóż kabel do złącza karty graficznej, niżej z tyłu obudowy." }
}
if (-not $wrong) { Ok 'Każdy monitor jest podłączony do karty graficznej.' }

#@ windows_support_check check
#s 1
#n Sprawdź, czy Windows dostaje poprawki
#d Wersja Windows po końcu wsparcia nie dostaje już poprawek bezpieczeństwa.
$v = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
$build = [int]$v.CurrentBuildNumber
"Windows $(if ($build -ge 22000) { '11' } else { '10' }) $($v.DisplayVersion) ($build), $($v.EditionID)"
if ($v.EditionID -match 'LTSC|EnterpriseS|IoT|Server') { Ok 'To wydanie ma własny, dłuższy czas wsparcia.'; exit }
if ($build -lt 19045) { Bad 'Ta wersja Windows od dawna nie dostaje poprawek bezpieczeństwa.' 'wu_open'; exit }
$long = $v.EditionID -match 'Enterprise|Education'
$end = switch ($build) {
    19045 { '2025-10-14' }
    22621 { if ($long) { '2025-10-14' } else { '2024-10-08' } }
    22631 { if ($long) { '2026-11-10' } else { '2025-11-11' } }
    26100 { if ($long) { '2027-10-12' } else { '2026-10-13' } }
    26200 { if ($long) { '2028-10-10' } else { '2027-10-12' } }
}
if (-not $end) { Ok 'To nowa wersja Windows.'; exit }
$end = [datetime]::ParseExact($end, 'yyyy-MM-dd', $null)
$date = $end.ToString('dd.MM.yyyy')
if ((Get-Date) -lt $end) { Ok "Poprawki bezpieczeństwa do $date." }
elseif ($build -lt 22000) { Bad "Windows 10 nie dostaje poprawek od $date, chyba że komputer ma płatne rozszerzone wsparcie (ESU). Sprawdź, czy da się przejść na Windows 11." 'wu_open' }
else { Bad "Ta wersja nie dostaje poprawek od $date. Windows Update powinien zaproponować nowszą." 'wu_open' }

#@ wu_open open
#s 2
#n Otwórz Windows Update
#d Otwiera Windows Update, gdzie Windows proponuje nowszą wersję systemu.
Start-Process 'ms-settings:windowsupdate'
'Otwarto Ustawienia > Windows Update.'

#@ secure_boot_check check
#s 2
#n Sprawdź Secure Boot i TPM
#d Gry z ochroną przed oszustami, np. Valorant i Battlefield 6, wymagają włączonych Secure Boot i TPM 2.0.
Add-Type -Name Firmware -Namespace Nexus -MemberDefinition '[DllImport("kernel32.dll")] public static extern bool GetFirmwareType(ref uint t);'
$type = [uint32]0
[void][Nexus.Firmware]::GetFirmwareType([ref]$type)
$sb = (Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\SecureBoot\State' -ErrorAction SilentlyContinue).UEFISecureBootEnabled -eq 1
if ($sb) { Ok 'Secure Boot jest włączony.' }
elseif ($type -eq 2) { Bad 'Secure Boot jest wyłączony. W BIOS-ie szukaj: Secure Boot, zwykle w zakładce Boot albo Security.' 'bios_restart' }
else { 'Windows działa w starym trybie BIOS (Legacy, CSM). Samo włączenie Secure Boot go nie uruchomi: najpierw trzeba zamienić dysk na GPT narzędziem mbr2gpt. Rób to tylko z kopią zapasową.' }
$tpm = @(Get-CimInstance Win32_PnPEntity -Filter "Service='TPM'" -ErrorAction SilentlyContinue | Where-Object { $_.DeviceID -like 'ACPI\MSFT0101*' -and $_.Status -eq 'OK' })
if ($tpm) { Ok 'Moduł TPM 2.0 działa.' } else { Bad 'Nie widać modułu TPM 2.0. W BIOS-ie włącz fTPM (AMD) albo PTT, czyli Intel Platform Trust (Intel).' 'bios_restart' }

#@ gpu_driver_age_check check
#s 1
#n Sprawdź wiek sterownika karty graficznej
#d Nowe gry często potrzebują świeżego sterownika. Ten z ostatniego pół roku zwykle wystarcza.
$cards = @(Get-CimInstance Win32_VideoController | Where-Object { $_.Name -match 'NVIDIA|Radeon|Arc' -and $_.DriverDate })
if (-not $cards) { Ok 'Nie znaleziono karty NVIDIA, AMD ani Intel Arc.'; exit }
foreach ($c in $cards) {
    $days = [math]::Floor(((Get-Date) - $c.DriverDate).TotalDays)
    $text = "$($c.Name): sterownik $($c.DriverVersion) z $($c.DriverDate.ToString('dd.MM.yyyy'))"
    if ($days -gt 180) { Bad "$text, sprzed $days dni." 'driver_gpu' } else { Ok "$text." }
}

#@ games_hdd_check check
#s 3
#n Sprawdź, czy gry są na dysku SSD
#d Gry na dysku HDD dłużej się wczytują i częściej przycinają, gdy doczytują świat.
$steam = (Get-ItemProperty 'HKCU:\Software\Valve\Steam' -ErrorAction SilentlyContinue).SteamPath
if (-not $steam -or -not (Test-Path "$steam\steamapps\libraryfolders.vdf")) { Ok 'Nie znaleziono bibliotek Steam.'; exit }
$libs = [regex]::Matches((Get-Content "$steam\steamapps\libraryfolders.vdf" -Raw), '"path"\s+"([^"]+)"') | ForEach-Object { $_.Groups[1].Value -replace '\\\\', '\' }
$slow = 0
foreach ($l in $libs) {
    $n = @(Get-ChildItem "$l\steamapps\appmanifest_*.acf" -ErrorAction SilentlyContinue).Count
    if (-not $n) { continue }
    $disk = Get-Partition -DriveLetter $l[0] -ErrorAction SilentlyContinue | Get-Disk | Get-PhysicalDisk -ErrorAction SilentlyContinue | Select-Object -First 1
    $kind = if ("$($disk.MediaType)" -eq 'SSD') { 'SSD' } elseif ("$($disk.MediaType)" -eq 'HDD' -or $disk.FriendlyName -match 'HDD') { 'HDD' } elseif ("$($disk.BusType)" -eq 'USB') { 'USB' } elseif ("$($disk.BusType)" -eq 'NVMe') { 'SSD' } else { '?' }
    "${l}: $kind, $($disk.FriendlyName), gier: $n"
    if ($kind -in 'HDD', 'USB') { $slow += $n }
}
if ($slow) { Bad "Gier na dysku HDD lub USB: $slow. Przenieś te, w które grasz, na wewnętrzny SSD." 'games_disk' } else { Ok 'Gry Steam są na szybkich dyskach.' }

#@ cpu_microcode_check check
#s 1
#n Sprawdź BIOS i mikrokod procesora
#d Procesory Intel Core 13. i 14. generacji potrzebują BIOS-u z mikrokodem 0x12B lub nowszym. Bez niego mogą się trwale uszkodzić.
$key = Get-ItemProperty 'HKLM:\HARDWARE\DESCRIPTION\System\CentralProcessor\0'
$cpu = "$($key.ProcessorNameString)".Trim()
$bios = Get-CimInstance Win32_BIOS
"Procesor: $cpu"
if ($bios.ReleaseDate) {
    "BIOS: $($bios.SMBIOSBIOSVersion) z $($bios.ReleaseDate.ToString('dd.MM.yyyy'))"
    if (((Get-Date) - $bios.ReleaseDate).TotalDays -gt 3 * 365) { 'BIOS ma ponad 3 lata. Nowszy często poprawia stabilność i zgodność pamięci: sprawdź stronę producenta płyty.' }
}
if ($cpu -notmatch 'i[3579]-1[34]\d{3}' -or $cpu -match 'i[3579]-1[34]\d{3}(HX|H|U|P)\b') { Ok 'Ten procesor nie potrzebuje poprawki Intela na degradację.'; exit }
$raw = $key.'Update Revision'
$rev = if ($raw -and $raw.Length -ge 8) { [BitConverter]::ToUInt32($raw, 4) } else { 0 }
"Mikrokod: 0x$('{0:X}' -f $rev)"
if ($rev -ge 0x12B) { Ok 'Mikrokod ma poprawkę Intela na degradację procesora.' } else { Bad 'Mikrokod jest starszy niż 0x12B. Zaktualizuj BIOS ze strony producenta płyty, inaczej procesor może się trwale uszkodzić.' 'maker_open' }

#@ antivirus_count_check check
#s 1
#n Sprawdź, czy nie działają dwa antywirusy
#d Dwa antywirusy naraz spowalniają komputer i potrafią się nawzajem blokować.
$on = @(Get-CimInstance -Namespace root/SecurityCenter2 AntiVirusProduct -ErrorAction SilentlyContinue | Where-Object { $_.productState -band 0x1000 })
foreach ($a in $on) { "Działa: $($a.displayName)" }
if ($on.Count -gt 1) { Bad "Działają naraz antywirusy: $($on.Count). Zostaw jeden, resztę odinstaluj." 'apps_remove_open' }
elseif ($on.Count -eq 1) { Ok 'Działa jeden antywirus, tak jak powinno.' }
else { Bad 'Nie działa żaden antywirus.' 'protection_on' }
