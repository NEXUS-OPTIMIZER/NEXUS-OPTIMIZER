# NEXUS OPTIMIZER

Minimalistyczna aplikacja diagnostyczna dla Windows 10 LTSC x64, tworzona w Rust.

## Aktualny etap — v0.1.0

- Osobny skan systemu i skan hardware.
- Pasek postępu w procentach.
- Rozwijane szczegóły: aktualnie sprawdzany element i następny krok.
- Wyniki prezentowane w rozwijanych sekcjach.
- Kontrola dostępności wydań GitHub.

Skanowanie jest obecnie wyłącznie odczytowe. Nie zmienia rejestru, usług, sterowników, planów zasilania ani konfiguracji sieci.

## Plan rozwoju

- Rekomendacje optymalizacji generowane na podstawie wyników skanowania.
- Zatwierdzanie zmian przez użytkownika, opisy skutków i poziomu ryzyka.
- Kopie zapasowe zmian rejestru oraz możliwość przywrócenia poprzednich wartości.
- Wi-Fi Optimizer: diagnostyka adaptera, połączenia i parametrów sieci; zmiany dopiero po zatwierdzeniu.
- Centrum przywracania i dziennik wykonanych zmian.

## Budowanie lokalne

Zainstaluj stabilny Rust z https://rustup.rs/ oraz Microsoft C++ Build Tools (Desktop development with C++ workload).

```powershell
cargo run --release
cargo build --release
```

Plik wykonywalny: `target\release\nexus-optimizer.exe`.

## Wydania

Tag w formacie `vX.Y.Z` uruchamia workflow GitHub Actions, który buduje aplikację dla Windows i dołącza plik EXE oraz sumę SHA-256 do wydania.
