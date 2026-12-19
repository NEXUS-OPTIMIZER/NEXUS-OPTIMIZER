# NEXUS OPTIMIZER

Aplikacja diagnostyczno-optymalizacyjna dla Windows 10/11 x64, tworzona w Rust.

## Stan projektu — v0.3.38

### Skanowanie i diagnostyka
- Skan systemu, podzespołów, sterowników i urządzeń PnP.
- Biblioteka 170 pozycji: 35 obsługiwanych zmian automatycznych, 50 pozycji diagnostycznych w bibliotece oraz pozycje wymagające ręcznej decyzji. Osobny zestaw diagnostyczny zawiera 80 kontroli tylko do odczytu.
- Raporty diagnostyczne, testy systemu plików, dysków, sieci, usług, zdarzeń Windows, pamięci, sterowników, zabezpieczeń, audio i monitorów.
- Diagnostyka nie zmienia ustawień systemu.

### Istniejące automatyczne działania
- Windows Game Mode — kopia rejestru, zmiana ustawień bieżącego użytkownika i weryfikacja.
- Bezpieczna konserwacja — przed uruchomieniem pokazuje liczbę i szacowany rozmiar plików, a następnie usuwa tylko pliki z głównego folderu TEMP użytkownika starsze niż 7 dni; pliki używane są pomijane. Czyści również pamięć DNS. Usuniętych plików nie można odzyskać z kopii NEXUS.
- Aktualizacja sygnatur Microsoft Defender — po zgodzie użytkownika, z weryfikacją raportowanej wersji.
- Punkt przywracania Windows — dla istniejących pozycji katalogu, po potwierdzeniu UAC. Wymaga aktywnej Ochrony systemu i może podlegać ograniczeniom Windows (np. limitowi częstotliwości). Nie zastępuje kopii plików.
- Zalecenia systemowe obejmują również plan wysokiej wydajności, wyłączenie akceleracji myszy i skrócenie opóźnienia menu. Każda zmiana ma kopię i kontrolę wyniku.
- Startup Manager pozwala wybrać wpisy Run/RunOnce bieżącego użytkownika, zapisać ich kopię, wyłączyć je i przywrócić.

### Sterowniki i odzyskiwanie
- Driver Center odczytuje urządzenia i pakiety Driver Store. Wynik instalacji rozróżnia sukces, sukces z błędami, częściowe niepowodzenie i przerwanie dla każdej pozycji osobno.
- Aktualizacje sterowników są wyszukiwane i instalowane przez Windows Update wyłącznie po osobnej zgodzie.
- Przed instalacją NEXUS próbuje utworzyć punkt przywracania Windows i eksportuje obecne pakiety sterowników. Gdy wymagane kopie nie powstaną, instalacja zostaje przerwana.
- Rollback obsługuje kopie rejestru, planu zasilania, ustawień myszy i autostartu oraz eksport pakietów sterowników. Odtwarzanie rejestru akceptuje tylko znane klucze i pliki kopii NEXUS; ścieżki z zewnątrz katalogu kopii są odrzucane. Przywracanie autostartu ograniczono do Run/RunOnce bieżącego użytkownika. Przywracanie Gaming Mode wybiera wyłącznie kopię Gaming Mode, a ogólny Rollback pozostaje osobną operacją. Aktualizator EXE porównuje SHA-256 po podmianie i weryfikuje sumę przywróconej wersji przed jej uruchomieniem. Zakres przywracania zależy od wykonanej operacji; kopia rejestru ani eksport sterowników nie są pełnym obrazem systemu.

### Performance Overlay
- Przezroczyste okno always-on-top.
- CPU: obciążenie i częstotliwość; RAM: wykorzystanie.
- NVIDIA: użycie GPU, temperatura, zegar i VRAM przez nvidia-smi, jeśli narzędzie jest dostępne.
- Wykres CPU/GPU z historią ostatnich 60 sekund.
- FPS i frametime nie są jeszcze mierzone — wymagają osobnej integracji z API graficznym gier. NEXUS nie wstrzykuje kodu do procesów gier.
- Narzędzia konsolowe uruchamiane przez aplikację nie powinny otwierać dodatkowych okien konsoli.

### Pozostałe moduły i interfejs
- Hardware Intelligence, Smart Gaming, Privacy Center, App Manager, Network Optimizer, Storage Cleaner, Benchmark Center i Recovery Center.
- Ciemny interfejs z nawigacją po prawej stronie oraz przełącznikiem Polski/English. Tłumaczenie angielskie jest częściowe; część starszych widoków i komunikatów nadal może być po polsku.
- Live Monitor odświeża dostępne odczyty systemu.
- Automatyczne sprawdzanie wydań GitHub, pobieranie EXE, weryfikacja SHA-256, instalacja po potwierdzeniu oraz kopia poprzedniej wersji i rollback.
- Zmiany wymagające zgody użytkownika nie są wykonywane po cichu.

## Ograniczenia

- 80 kontroli diagnostycznych to odczyty, a nie automatyczne optymalizacje.
- Ustawienia BIOS/UEFI, routera i poszczególnych gier pozostają poza automatycznym zakresem.
- Telemetria GPU w overlayu korzysta obecnie z nvidia-smi; dostępność danych zależy od sterownika i sprzętu.
- Nie ma gwarancji wzrostu FPS. Efekt ustawień zależy od komputera, gry i konfiguracji.
- Aplikacja nie wyłącza Defendera, zapory ani innych zabezpieczeń w celu uzyskania wydajności.
- Przed każdą zmianą sprawdzaj opis i zakres potwierdzenia. Nie każda operacja jest odwracalna.

## Budowanie lokalne

Zainstaluj stabilny Rust z https://rustup.rs/ oraz wymagane narzędzia kompilacyjne dla Windows.

```powershell
cargo check
cargo test
cargo clippy
cargo build --release
```

Plik wykonywalny: `target\\release\\nexus-optimizer.exe`.

## Wydania

GitHub Actions sprawdza projekt, uruchamia testy i Clippy, buduje aplikację dla Windows oraz dołącza plik EXE i sumę SHA-256 do wydania.

## Zgłaszanie błędów

https://github.com/jakiszjeb/NEXUS-OPTIMIZER/issues
