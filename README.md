<div align="center">

# NEXUS OPTIMIZER

Aplikacja diagnostyczno-optymalizacyjna dla Windows 10/11 x64, tworzona w Rust.

<br>

<a href="https://github.com/NEXUS-OPTIMIZER/NEXUS-OPTIMIZER/releases/latest/download/NEXUS-Optimizer-Setup.exe">
  <img src="https://img.shields.io/badge/%E2%AC%87%EF%B8%8F%20POBIERZ%20NEXUS%20OPTIMIZER-Windows%2010%20%2F%2011-0A84FF?style=for-the-badge&logo=windows&logoColor=white" alt="Pobierz NEXUS Optimizer" height="56">
</a>

<br>

### [👉 Kliknij tutaj, żeby pobrać instalator (NEXUS-Optimizer-Setup.exe) 👈](https://github.com/NEXUS-OPTIMIZER/NEXUS-OPTIMIZER/releases/latest/download/NEXUS-Optimizer-Setup.exe)

🌐 **Strona projektu: [nexus-optimizer.github.io/NEXUS-OPTIMIZER](https://nexus-optimizer.github.io/NEXUS-OPTIMIZER/)**

📰 Wywiad z nami na PC Boomer: [31 pytań o NEXUSA](https://www.pcboomer.pl/artykul/nexus-optimizer-wywiad-tworcami)

<img src="https://img.shields.io/github/v/release/NEXUS-OPTIMIZER/NEXUS-OPTIMIZER?display_name=release&label=najnowsza%20wersja&style=flat-square" alt="Najnowsza wersja">
<img src="https://img.shields.io/github/downloads/NEXUS-OPTIMIZER/NEXUS-OPTIMIZER/total?label=pobrania&style=flat-square" alt="Pobrania">

</div>

## In English

NEXUS Optimizer is a free, open source (MIT) tool for Windows 10 and 11. It checks the computer, explains the problems it finds and repairs them after you confirm. Registry changes keep the previous values and can be undone. It also has hardware stability tests, an FPS counter, game profiles and tuning for NVIDIA cards. The program speaks English, Polish, German and Spanish.

[Website](https://nexus-optimizer.github.io/NEXUS-OPTIMIZER/) · [Download](https://github.com/NEXUS-OPTIMIZER/NEXUS-OPTIMIZER/releases/latest) · [Code signing policy](CODE_SIGNING.md) · [Privacy policy](PRIVACY.md)

## Windows ostrzega albo Defender usuwa plik?

NEXUS jest nowy i nie ma jeszcze podpisu cyfrowego, dlatego Windows bywa ostrożny. Kod jest otwarty, a pliki buduje GitHub, więc każdy może to sprawdzić.

- Pobieraj tylko z tej strony wydań i porównaj sumę z `SHA256SUMS.txt`.
- Nie wyłączaj Defendera. Jeśli usunął plik, podaj nam nazwę zagrożenia z Historii ochrony w zakładce Issues, a zgłosimy fałszywy alarm.

Więcej: `docs/PODPIS-I-ANTYWIRUSY.md`.

## Jak zainstalować (3 kroki)

1. **Kliknij niebieski przycisk „POBIERZ”** powyżej. Pobierze się plik `NEXUS-Optimizer-Setup.exe`.
2. **Otwórz pobrany plik.** Jeśli Windows pokaże niebieskie okno *„System Windows ochronił ten komputer”*, kliknij **Więcej informacji** → **Uruchom mimo to**. To normalne dla programów bez płatnego podpisu cyfrowego.
3. **Kliknij „Dalej” → „Zainstaluj”.** Nie trzeba uprawnień administratora.

Nie musisz instalować niczego więcej: ani Rusta, ani Pythona, ani dodatkowych bibliotek. Wszystko jest w programie.

Gotowe — NEXUS pojawi się **na pulpicie** i w **menu Start**, a po uruchomieniu także jako ikonka obok zegara. Kolejne wersje program pobiera sam (SHA-256) — wystarczy potwierdzić albo włączyć *Automatyczne aktualizacje*. Odinstalowanie: *Ustawienia → Aplikacje → NEXUS Optimizer → Odinstaluj*.

> Wolisz bez instalacji? Pobierz [`nexus-optimizer.exe`](https://github.com/NEXUS-OPTIMIZER/NEXUS-OPTIMIZER/releases/latest/download/nexus-optimizer.exe) (wersja przenośna). Wszystkie pliki i sumy kontrolne: [Releases](https://github.com/NEXUS-OPTIMIZER/NEXUS-OPTIMIZER/releases/latest).

---

## Stan projektu

### Skanowanie i diagnostyka
- Skan systemu, podzespołów, sterowników i urządzeń PnP.
- Biblioteka 172 pozycji: 44 wykonują zmiany, 116 sprawdza, a 12 otwiera właściwe okno lub wymaga restartu.
- Raporty diagnostyczne, testy systemu plików, dysków, sieci, usług, zdarzeń Windows, pamięci, sterowników, zabezpieczeń, audio i monitorów.
- Diagnostyka nie zmienia ustawień systemu.

### Tweaki i DNS
- Zakładka Tweaki: odwracalne zmiany prywatności, AI, gier i systemu. Każda zapisuje poprzednią wartość, jest sprawdzana po zapisie i da się ją cofnąć osobno albo razem z innymi.
- Historia zmian z wyszukiwaniem, filtrem i eksportem CSV. Przy starcie NEXUS sprawdza, czy ustawienia nie zmieniły się poza programem.
- Twoje gry: wyciszenie powiadomień na czas gry i wybór wydajnej karty graficznej dla każdej gry.
- Czyszczenie cache shaderów, miniatur i Discorda z podglądem rozmiaru.
- Test łącza: pobieranie, wysyłanie, ping pod obciążeniem oraz 60-sekundowy wykres pingu, wahań i strat z historią i eksportem ([opis](docs/TEST-LACZA.md)).
- Języki: polski, angielski, niemiecki i hiszpański, do wyboru w instalatorze i w programie. Opis: `docs/JEZYKI.md`.
- Gaming: licznik FPS z pomiarem przed i po, undervolting i podkręcanie kart NVIDIA (na życzenie włączane same po starcie Windows albo skrótem z pulpitu), obrazek z wynikiem do wysłania znajomym, zapis klatek do CSV dla CapFrameX, sprawdzanie, czy nagranie z OBS gubiło klatki i czy anticheat wpuści do gry, krzywa wentylatorów karty, temperatura procesora i obroty wentylatorów płyty, profile gier, ustawienia NVIDIA dla gry i konfigi graczy CS2. Opis: `docs/GAMING.md`.
- Wyjaśnianie niebieskich ekranów oraz poradnik dla procesora i RAM.
- Testy sprzętu: obciążenie procesora, RAM, karty (także w DirectX 12) i jej pamięci z wykrywaniem błędów, wykresy na żywo oraz benchmark. Opis: `docs/TESTY-SPRZETU.md`.
- Zakładka „Ukryte koparki”: test, który sprawdza, czy obciążenie spada po otwarciu Menedżera zadań, i czujka w tle do włączenia. NEXUS tylko mierzy, nie jest antywirusem.
- Automatyczna kontrola: NEXUS sam sprawdza i ocenia komputer, pokazuje tylko problemy i naprawia je na kliknięcie.
- Skrypty: każda pozycja Biblioteki i każde zalecenie ma skrypt PowerShell, który można obejrzeć, uruchomić i zapisać, a program podaje szacowany czas i pamięta datę oraz wynik ostatniego uruchomienia; wiele zmian da się też cofnąć. Opis: `docs/SKRYPTY.md`.
- Game Ping Test: ping do europejskich serwerów lub miast FACEIT, CS2, Fortnite, Valoranta, LoL-a i innych gier oraz do własnych adresów, z edytowalną listą i oceną połączenia.
- Wygląd: osiem motywów, kolor przycisków, wyłącznik poświaty pod myszką i ruchu tła. Plik konfiguracji przenosi ustawienia na inny komputer, bez konta i anonimowo. Opis: `docs/KONFIGURACJA.md`.
- DNS Switcher: test szybkości serwerów DNS prawdziwymi zapytaniami, zmiana, własne serwery i przywracanie.
- Szczegóły: [docs/TWEAKI.md](docs/TWEAKI.md).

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
- FPS i 1% low gry, gdy włączony jest licznik FPS (wymaga zgody administratora). NEXUS czyta je z Windows i nie wstrzykuje kodu do procesów gier.
- Narzędzia konsolowe uruchamiane przez aplikację nie powinny otwierać dodatkowych okien konsoli.

### Pozostałe moduły i interfejs
- Hardware Intelligence, Smart Gaming, Privacy Center, App Manager, Network Optimizer, Storage Cleaner i Recovery Center.
- Interfejs w stylu Apple Liquid Glass z nawigacją po lewej stronie, „wyspą” statusu, dziennikiem zdarzeń i czterema językami. Szklany overlay załamuje obraz pod sobą (widoczny w OBS/Discordzie). Ikona w zasobniku obok zegara z mini monitorem.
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

https://github.com/NEXUS-OPTIMIZER/NEXUS-OPTIMIZER/issues
