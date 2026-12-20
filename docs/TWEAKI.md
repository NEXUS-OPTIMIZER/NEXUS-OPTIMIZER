# Tweaki i DNS: jak to działa

## Przebieg zmiany

1. **Detekcja:** odczyt bieżących wartości. Jeśli cel jest już ustawiony, NEXUS niczego nie rusza i nie przypisuje tego sobie.
2. **Backup:** poprzednie wartości trafiają do `state.json` ze statusem `pending`, zanim cokolwiek się zmieni.
3. **Zapis:** najpierw zmiany wymagające admina (jedno okno UAC na całą grupę), potem zmiany użytkownika.
4. **Weryfikacja:** każda wartość jest odczytywana po zapisie. Gdy któraś się nie zgadza, NEXUS cofa całą grupę.
5. **Cofnięcie:** przywraca pierwotne wartości. Wartości zmienionej później poza NEXUS nie nadpisuje.

Przy starcie NEXUS porównuje `state.json` z systemem. Różnicę oznacza jako `driftDetected`, a przerwany zapis (`pending`) rozstrzyga na podstawie stanu systemu.

| Plik | Rola |
|---|---|
| `assets/tweaks.json` | Definicje tweaków, wbudowane w EXE |
| `assets/dns-presets.json` | Lista serwerów DNS |
| `src/tweaks/defs.rs` | Wczytanie definicji, wersje Windows, uprawnienia |
| `src/tweaks/system.rs` | Odczyt i zapis rejestru, hibernacja |
| `src/tweaks/engine.rs` | `live` (detekcja), `apply`, `verify`, `revert`, `revert_all`, `apply_dns`, `revert_dns` |
| `src/tweaks/state.rs` | `state.json` |
| `src/tweaks/elevate.rs` | Pomocnik z uprawnieniami admina |
| `src/dns.rs` | Karty sieciowe, benchmark, zmiana DNS |
| `src/games.rs` | Lista gier, tryb gry, wybór karty graficznej |
| `src/cache.rs` | Czyszczenie cache |
| `src/ui_tweaks.rs` | Ekrany |

## Definicja tweaka

```json
{
  "id": "recall_off",
  "category": "ai",
  "icon": "👁",
  "title": "Wyłącz Windows Recall",
  "titleEn": "Turn off Windows Recall",
  "description": "Blokuje zapisywanie zrzutów ekranu przez Recall i usuwa sam składnik z systemu. Dotyczy komputerów Copilot+.",
  "descriptionEn": "Stops Recall from saving screen snapshots and removes the component. Relevant to Copilot+ PCs.",
  "supportedVersions": [
    "win11"
  ],
  "minOsBuild": 26100,
  "tags": [
    "restart"
  ],
  "warning": "Windows skasuje zapisane dotąd migawki Recall. Cofnięcie przywróci ustawienia, ale nie migawki.",
  "warningEn": "Windows deletes the Recall snapshots saved so far. Undo restores the settings, not the snapshots.",
  "ops": [
    {
      "hive": "HKLM",
      "key": "SOFTWARE\\Policies\\Microsoft\\Windows\\WindowsAI",
      "name": "DisableAIDataAnalysis",
      "target": {
        "kind": "dword",
        "value": 1
      }
    },
    {
      "hive": "HKLM",
      "key": "SOFTWARE\\Policies\\Microsoft\\Windows\\WindowsAI",
      "name": "AllowRecallEnablement",
      "target": {
        "kind": "dword",
        "value": 0
      }
    }
  ]
}
```

- `target.kind`: `dword` albo `string`.
- `flag` (opcjonalnie): jeden element `nazwa=wartość;` wewnątrz tekstu. Reszta tekstu zostaje bez zmian.
- `maxOsBuild` (opcjonalnie, na pojedynczej operacji): ostatnia wersja Windows, na której klucz istnieje.
- `tags`: `test`, `restart`, `signout`, `power`. Etykiety Admin, Odwracalne i Win 11 program wylicza sam.
- Nie usuwaj opublikowanej definicji: jest potrzebna do cofnięcia zmiany.

## Wpis w `state.json`

Plik: `%APPDATA%\NEXUS-OPTIMIZER\state.json`. Uszkodzonego pliku NEXUS nie nadpisuje, tylko wstrzymuje zmiany.

```json
{
  "schemaVersion": 1,
  "tweaks": {
    "advertising_id_off": {
      "status": "applied",
      "driftDetected": false,
      "appliedAt": "2026-12-20T09:30:00Z",
      "lastVerifiedAt": "2026-12-20T18:05:12Z",
      "source": "NEXUS",
      "nexusVersion": "0.5.0",
      "osBuild": 26200,
      "changes": [
        {
          "hive": "HKCU",
          "key": "Software\\Microsoft\\Windows\\CurrentVersion\\AdvertisingInfo",
          "name": "Enabled",
          "before": { "kind": "dword", "value": 1 },
          "after": { "kind": "dword", "value": 0 }
        }
      ]
    }
  },
  "dns": {
    "{GUID karty}": {
      "status": "applied",
      "driftDetected": false,
      "appliedAt": "2026-12-20T09:31:00Z",
      "adapterName": "Ethernet",
      "preset": "Quad9",
      "before": { "ipv4": [], "ipv6": [] },
      "after": { "ipv4": ["9.9.9.9", "149.112.112.112"], "ipv6": [] }
    }
  },
  "customDns": [],
  "history": [
    { "at": "2026-12-20T09:30:00Z", "action": "applied", "id": "advertising_id_off", "detail": "Wartości: 1. Zapis sprawdzony." }
  ]
}
```

`before.kind: "absent"` oznacza, że wartości nie było, więc cofnięcie ją usuwa. Pusta lista DNS oznacza DHCP. Wartości `action`: `applied`, `reverted`, `drift`, `failed`, `cleaned`.

## Uprawnienia

Klucze `HKCU\Software\Policies` i `HKCU\...\CurrentVersion\Policies` też wymagają admina, choć dotyczą jednego użytkownika. Zmiana DNS również. Test DNS i czyszczenie pamięci DNS działają bez admina.

| Tweak | Identyfikator | Uprawnienia | Windows |
|---|---|---|---|
| Wyłącz Windows Recall | `recall_off` | Admin | Win 11, od 26100 |
| Wyłącz Click to Do | `click_to_do_off` | Admin | Win 11, od 26100 |
| Wyłącz Windows Copilot | `copilot_off` | Admin | Win 10 i 11, od 19045 |
| Wyłącz AI w Notatniku | `notepad_ai_off` | Admin | Win 11, od 22621 |
| Wyłącz AI w Paint | `paint_ai_off` | Admin | Win 11, od 22621 |
| Ogranicz telemetrię | `telemetry_min` | Admin | Win 10 i 11, od 19041 |
| Wyłącz identyfikator reklamowy | `advertising_id_off` | Użytkownik | Win 10 i 11, od 19041 |
| Wyłącz historię aktywności | `activity_history_off` | Admin | Win 10 i 11, od 19041 |
| Wyłącz Bing w menu Start | `bing_search_off` | Admin | Win 10 i 11, od 19041 |
| Wyłącz sugestie i reklamy Windows | `suggestions_off` | Użytkownik | Win 10 i 11, od 19041 |
| Nie wysyłaj aktualizacji innym komputerom | `delivery_p2p_off` | Admin | Win 10 i 11, od 19041 |
| Włącz tryb gry Windows | `game_mode_on` | Użytkownik | Win 10 i 11, od 19041 |
| Optymalizacje gier w oknie | `windowed_games` | Użytkownik | Win 11, od 22621 |
| Zmienne odświeżanie (VRR) | `vrr_on` | Użytkownik | Win 11, od 22000 |
| Planowanie GPU (HAGS) | `hags_on` | Admin | Win 10 i 11, od 19041 |
| Wyłącz nagrywanie w tle Game Bar | `gamebar_capture_off` | Użytkownik | Win 10 i 11, od 19041 |
| Wyłącz ograniczanie sieci przy multimediach | `network_throttling_off` | Admin | Win 10 i 11, od 19041 |
| Ogranicz pobieranie aktualizacji w tle | `update_bandwidth` | Admin | Win 10 i 11, od 19041 |
| Bez restartów po aktualizacji od 8 do 2 w nocy | `update_active_hours` | Admin | Win 10 i 11, od 19041 |
| Wyłącz opóźnienie autostartu | `startup_delay_off` | Użytkownik | Win 10 i 11, od 19041 |
| Nie trzymaj przeglądarek w tle | `browsers_background_off` | Admin | Win 10 i 11, od 19041 |
| Wyłącz akcelerację myszy | `mouse_accel_off` | Użytkownik | Win 10 i 11, od 19041 |
| Szybsze menu Windows | `menu_delay_short` | Użytkownik | Win 10 i 11, od 19041 |
| Wyłącz animacje okien | `animations_off` | Użytkownik | Win 10 i 11, od 19041 |
| Wyłącz hibernację | `hibernation_off` | Admin | Win 10 i 11, od 19041 |

Pomocnik z uprawnieniami admina to ten sam EXE uruchomiony przez UAC na jedną operację. Przyjmuje tylko miejsca z wbudowanych definicji i sprawdzone adresy DNS. Zapisuje do gałęzi konta, z którego działa NEXUS, nawet jeśli zgodę dał inny administrator.

## Wszystkie wartości

- **Wyłącz Windows Recall**
  - `HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsAI\DisableAIDataAnalysis` = `1` (admin)
  - `HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsAI\AllowRecallEnablement` = `0` (admin)
- **Wyłącz Click to Do**
  - `HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsAI\DisableClickToDo` = `1` (admin)
- **Wyłącz Windows Copilot**
  - `HKCU\Software\Policies\Microsoft\Windows\WindowsCopilot\TurnOffWindowsCopilot` = `1` (admin)
  - `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced\ShowCopilotButton` = `0`
- **Wyłącz AI w Notatniku**
  - `HKLM\SOFTWARE\Policies\WindowsNotepad\DisableAIFeatures` = `1` (admin)
- **Wyłącz AI w Paint**
  - `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Paint\DisableImageCreator` = `1` (admin)
  - `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Paint\DisableCocreator` = `1` (admin)
  - `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Paint\DisableGenerativeFill` = `1` (admin)
- **Ogranicz telemetrię**
  - `HKLM\SOFTWARE\Policies\Microsoft\Windows\DataCollection\AllowTelemetry` = `0` (admin)
- **Wyłącz identyfikator reklamowy**
  - `HKCU\Software\Microsoft\Windows\CurrentVersion\AdvertisingInfo\Enabled` = `0`
- **Wyłącz historię aktywności**
  - `HKLM\SOFTWARE\Policies\Microsoft\Windows\System\EnableActivityFeed` = `0` (admin)
  - `HKLM\SOFTWARE\Policies\Microsoft\Windows\System\PublishUserActivities` = `0` (admin)
  - `HKLM\SOFTWARE\Policies\Microsoft\Windows\System\UploadUserActivities` = `0` (admin)
- **Wyłącz Bing w menu Start**
  - `HKCU\Software\Policies\Microsoft\Windows\Explorer\DisableSearchBoxSuggestions` = `1` (admin)
- **Wyłącz sugestie i reklamy Windows**
  - `HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager\SubscribedContent-310093Enabled` = `0`
  - `HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager\SubscribedContent-338387Enabled` = `0`
  - `HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager\SubscribedContent-338388Enabled` = `0`
  - `HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager\SubscribedContent-338389Enabled` = `0`
  - `HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager\SubscribedContent-338393Enabled` = `0`
  - `HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager\SubscribedContent-353694Enabled` = `0`
  - `HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager\SubscribedContent-353696Enabled` = `0`
  - `HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager\SystemPaneSuggestionsEnabled` = `0`
  - `HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager\SilentInstalledAppsEnabled` = `0`
  - `HKCU\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager\SoftLandingEnabled` = `0`
- **Nie wysyłaj aktualizacji innym komputerom**
  - `HKLM\SOFTWARE\Policies\Microsoft\Windows\DeliveryOptimization\DODownloadMode` = `0` (admin)
- **Włącz tryb gry Windows**
  - `HKCU\Software\Microsoft\GameBar\AutoGameModeEnabled` = `1`
  - `HKCU\Software\Microsoft\GameBar\AllowAutoGameMode` = `1`
  - `HKCU\System\GameConfigStore\GameDVR_Enabled` = `0`
- **Optymalizacje gier w oknie**
  - `HKCU\Software\Microsoft\DirectX\UserGpuPreferences\DirectXUserGlobalSettings [SwapEffectUpgradeEnable]` = `1`
- **Zmienne odświeżanie (VRR)**
  - `HKCU\Software\Microsoft\DirectX\UserGpuPreferences\DirectXUserGlobalSettings [VRROptimizeEnable]` = `1`
- **Planowanie GPU (HAGS)**
  - `HKLM\SYSTEM\CurrentControlSet\Control\GraphicsDrivers\HwSchMode` = `2` (admin)
- **Wyłącz nagrywanie w tle Game Bar**
  - `HKCU\Software\Microsoft\Windows\CurrentVersion\GameDVR\AppCaptureEnabled` = `0`
- **Wyłącz ograniczanie sieci przy multimediach**
  - `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile\NetworkThrottlingIndex` = `4294967295` (admin)
- **Ogranicz pobieranie aktualizacji w tle**
  - `HKLM\SOFTWARE\Policies\Microsoft\Windows\DeliveryOptimization\DOPercentageMaxBackgroundBandwidth` = `10` (admin)
- **Bez restartów po aktualizacji od 8 do 2 w nocy**
  - `HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\SetActiveHours` = `1` (admin)
  - `HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\ActiveHoursStart` = `8` (admin)
  - `HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\ActiveHoursEnd` = `2` (admin)
- **Wyłącz opóźnienie autostartu**
  - `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Serialize\StartupDelayInMSec` = `0`
- **Nie trzymaj przeglądarek w tle**
  - `HKLM\SOFTWARE\Policies\Microsoft\Edge\StartupBoostEnabled` = `0` (admin)
  - `HKLM\SOFTWARE\Policies\Microsoft\Edge\BackgroundModeEnabled` = `0` (admin)
  - `HKLM\SOFTWARE\Policies\Google\Chrome\BackgroundModeEnabled` = `0` (admin)
- **Wyłącz akcelerację myszy**
  - `HKCU\Control Panel\Mouse\MouseSpeed` = `0`
  - `HKCU\Control Panel\Mouse\MouseThreshold1` = `0`
  - `HKCU\Control Panel\Mouse\MouseThreshold2` = `0`
- **Szybsze menu Windows**
  - `HKCU\Control Panel\Desktop\MenuShowDelay` = `100`
- **Wyłącz animacje okien**
  - `HKCU\Control Panel\Desktop\WindowMetrics\MinAnimate` = `0`
  - `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced\TaskbarAnimations` = `0`
- **Wyłącz hibernację**
  - `powercfg /hibernate` = `0` (admin)

## Gry i tryb gry

- Lista gier jest w `state.json` (`games`, `quietGames`). Co 4 sekundy NEXUS sprawdza, czy działa któryś z tych plików EXE.
- **Wyciszenie powiadomień:** wpis `session`, `HKCU\Software\Microsoft\Windows\CurrentVersion\PushNotifications\ToastEnabled = 0`. Cofa się po zamknięciu gry, po wyjściu z NEXUS albo przy następnym starcie, jeśli program lub komputer padł w trakcie. Gdy NEXUS po awarii nie zostanie uruchomiony, powiadomienia zostają wyłączone.
- **Wydajna karta graficzna:** wpis `gpu:<ścieżka>`, `GpuPreference=2` dla jednego pliku EXE. Inne ustawienia tej gry zostają.

## Czyszczenie cache

`src/cache.rs`: shadery DirectX, NVIDIA i AMD, miniatury, Discord. Program najpierw pokazuje rozmiar, pomija pliki w użyciu i nie wchodzi w dowiązania do innych folderów. Usunięcia nie da się cofnąć, w historii zostaje wpis `cleaned`.

## Czym różni się od pierwotnej specyfikacji

- **`TurnOffSavingSnapshots`:** pominięte. Takiej wartości nie ma w dokumentacji Microsoftu, migawki wyłącza `DisableAIDataAnalysis`.
- **Polityki Painta:** leżą w `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\Paint`, nie w `SOFTWARE\Policies`.
- **`TurnOffWindowsCopilot` w HKLM:** pominięte, bo Microsoft opisuje tę politykę tylko dla użytkownika. Jest też oznaczona jako przestarzała i nie usuwa nowej aplikacji Copilot.
- **`NetworkThrottlingIndex`:** dodane z etykietą „Przetestuj”, bo zysk w grach nie jest potwierdzony.
- **Pobieranie aktualizacji podczas gry:** limit pobierania i godziny aktywne to stałe, odwracalne tweaki, a nie część trybu gry. Wymagają admina, więc przełączanie ich przy każdej grze pokazywałoby okno UAC w trakcie rozgrywki.
- **Cache czcionek:** pominięty, bo wymaga zatrzymania usługi systemowej.
- **Control D:** bez IPv6, bo adresu dla wersji z filtrem nie udało się potwierdzić.

Źródła: [Policy CSP WindowsAI](https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-windowsai), [lista dostawców DNS](https://adguard-dns.io/kb/general/dns-providers/), [DNS4EU](https://www.joindns4.eu/for-public).

## Poza wspólną historią

Plan zasilania, autostart, sterowniki i czyszczenie TEMP mają własne kopie w „Kopie i przywracanie”. Gaming Mode, akceleracja myszy i opóźnienie menu z Zaleceń zapisują się już w `state.json`. Kopie tych trzech zmian ze starszych wersji nadal da się przywrócić.

## Zmienne do testów

`NEXUS_TEST_INSTANCE=1` pozwala uruchomić drugą kopię (używaj z osobnym `APPDATA`). `NEXUS_TEST_PAGE` otwiera ekran: `tweaks`, `tweaks:<id>`, `confirm:<id>`, `history`, `applied`, `dns`, `games`, `cache`.
