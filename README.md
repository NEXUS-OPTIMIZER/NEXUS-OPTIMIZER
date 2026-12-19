# NEXUS OPTIMIZER

Minimalistyczna aplikacja diagnostyczna dla Windows 10/11 x64, tworzona w Rust.

## Aktualny stan projektu — v0.3.23

- Biblioteka ma czytelny układ kafelków w dwóch kolumnach, osobne przyciski zaznaczania wszystkich obsługiwanych pozycji i zaznaczania rzeczywistych automatycznych zmian. Kafelek „Zobacz więcej” wyświetla opis działania automatu, informację o diagnostyce tylko do odczytu albo instrukcję ręczną krok po kroku.
- Widok biblioteki ukrywa duży nagłówek pulpitu, aby przeznaczyć więcej miejsca na listę narzędzi.

- Osobny skan systemu i sprzętu.

- Nowe ekrany Intelligence: Hardware Intelligence (karty podzespołów), Smart Gaming Mode (wykrywanie wybranych procesów gier bez ich zamykania i bez automatycznych zmian), Privacy Center (odczyt wybranych ustawień), App Manager (inwentaryzacja aplikacji i autostart), Network Optimizer (podstawowe testy łączności), Storage Cleaner (bezpieczna konserwacja), Benchmark Center (krótki test CPU, nie pomiar FPS w grach) oraz Recovery Center (skrót do rollbacku).
- Nawigacja ma przewijany panel i przełącznik języka Polski/English; wybór języka jest zapisywany lokalnie. Angielski obejmuje nowe ekrany i nawigację w tym wydaniu; część starszych widoków, katalogu oraz komunikatów diagnostycznych nadal może wyświetlać tekst po polsku.
- Biblioteka 170 pozycji ma teraz wybór i zbiorcze zastosowanie pozycji, które mają rzeczywistą implementację. Pozycje bez bezpiecznego automatu są oznaczone jako diagnostyczne lub wymagające ręcznej konfiguracji.
- Biblioteka udostępnia 80 skryptów diagnostycznych tylko do odczytu, w tym SFC, DISM ScanHealth, testy dysków i sieci, logi błędów, Windows Update, procesy CPU/RAM/GPU, usługi, autostart, Game DVR, Wi-Fi, sterowniki, SmartScreen, prywatność, audio i monitory. Wyniki są wyświetlane po zatwierdzeniu; diagnostyka nie zmienia ustawień. Dodatkowo dostępne są Windows Game Mode, konserwacja TEMP/DNS i aktualizacja sygnatur Defendera.
- Pasek postępu oraz informacja o bieżącym i następnym kroku.
- Rozwijane wyniki diagnostyczne.
- Automatyczne sprawdzanie wydań GitHub przy starcie i ręcznie; pobieranie EXE w tle, weryfikacja SHA-256, instalacja po potwierdzeniu oraz kopia poprzedniej wersji i rollback.
- Ekran User Agreement przy pierwszym uruchomieniu; akceptacja jest zapisywana lokalnie w profilu użytkownika.
- Odświeżony ciemny interfejs z panelem nawigacji po prawej stronie, kartą nagłówkową biblioteki i licznikami pozycji: osobne zakładki skanu systemu, skanu sprzętu, zaleceń, Rollback, Driver Center, Live Monitor, Gaming Mode, profili i aktualizacji.
- Pasek postępu skanowania umieszczony na dole okna; procesy PowerShell uruchamiane do odczytów działają bez widocznego okna konsoli.
- Live Monitor zachowuje ostatnie odczyty podczas odświeżania i aktualizuje CPU z licznika wydajności Windows.
- Driver Center: odczytowa inwentaryzacja sterowników PnP, urządzeń z kodami błędów i pakietów Driver Store; sprawdzanie i instalowanie aktualizacji sterowników przez Windows Update po osobnej zgodzie; przed instalacją tworzony jest punkt przywracania Windows i eksport pakietów Driver Store.
- Live Monitor: automatyczne odświeżanie co 5 sekund dla obciążenia CPU, pamięci RAM, miejsca na dyskach, informacji o GPU i stanu łączy sieciowych. Ostatnie dane pozostają widoczne w trakcie odświeżania.
- Eksport raportu diagnostycznego do lokalnego pliku TXT.
- Wstępne zalecenia generowane na podstawie wykrytych problemów (obecnie tylko stan Defendera i błędy urządzeń).
- Gaming Mode: po osobnym potwierdzeniu tworzy kopię kluczy rejestru bieżącego użytkownika, włącza wybrane ustawienia Game Mode i wyłącza Game DVR.
- Rollback: przywraca kopię rejestru Gaming Mode i może ponownie dodać pakiety INF z ostatniego eksportu sterowników przez pnputil.
- Profile Balanced i Gaming są zapisywane lokalnie; przełączanie używa kopii/rollbacku Gaming Mode. Profile Performance i Custom pozostają wyłączone do czasu wdrożenia bezpiecznych ustawień.

## Ważne ograniczenie obecnej wersji

Biblioteka zawiera 150 pozycji, ale 80 pozycji ma teraz uruchamialny skrypt diagnostyczny. To automatyczne kontrole odczytowe, a nie automatyczne zmiany ustawień. Część pozycji nadal wymaga ręcznej decyzji, bo zależy od gry, urządzenia, BIOS-u, routera lub preferencji użytkownika. Nie wykonujemy automatycznie zmian w zabezpieczeniach, usługach systemowych ani ustawieniach sprzętowych. Liczba pozycji w katalogu nie oznacza gwarantowanego wzrostu FPS.



**To nadal wersja diagnostyczno-prototypowa.** Skanowanie jest tylko do odczytu. Zalecenia są informacyjne i ograniczone do kilku wykrywalnych problemów; nie są jeszcze listą automatycznie wykonywanych optymalizacji. Aplikacja wykonuje wyłącznie ograniczoną zmianę Gaming Mode w rejestrze HKCU po osobnym potwierdzeniu i utworzeniu kopii. Rollback obsługuje kopię Gaming Mode oraz ponowne dodanie wyeksportowanych pakietów sterowników. Eksport sterowników nie jest pełnym obrazem systemu; do cofnięcia aktualizacji sterowników służy również punkt przywracania Windows. Pozostałe optymalizacje, kopie Wi-Fi i ogólny system przywracania nie są jeszcze dostępne. Driver Center sprawdza aktualizacje przez Windows Update i może je instalować wyłącznie po osobnym potwierdzeniu. Przed instalacją wymaga utworzenia punktu przywracania Windows oraz eksportu obecnych pakietów sterowników; jeśli kopie nie powstaną, instalacja zostaje przerwana. Aktualizacje wymagające niezaakceptowanej licencji są pomijane. Porównanie wersji z katalogami producentów nie jest jeszcze dostępne. Live Monitor nie udostępnia wiarygodnych temperatur ani obciążenia GPU na każdej konfiguracji. Ogólny podgląd backupu dla przyszłych optymalizacji rejestru/Wi-Fi nie tworzy kopii. Rzeczywiste kopie są obecnie tworzone tylko w modułach Gaming Mode i aktualizacji sterowników.

To wydanie jest wersją beta. Zmiany systemowe ograniczają się do Gaming Mode i aktualizacji sterowników przez Windows Update, zawsze po osobnym potwierdzeniu. Pozostałe optymalizacje nie są aktywne i nie powinny być traktowane jako gotowe.

## Bezpieczeństwo — plan rozwoju

- Rekomendacje oparte na faktycznych wynikach skanowania, z opisem korzyści, ryzyka i zakresu zmian.
- Driver Center: wykrywanie wersji i problemów, porównanie z katalogami producentów, weryfikacja podpisu i sumy kontrolnej oraz pobieranie/instalacja wyłącznie po osobnej zgodzie użytkownika.
- Sterowniki są pobierane przez Windows Update. Instalacja wszystkich dostępnych aktualizacji wymaga osobnego potwierdzenia, punktu przywracania i eksportu Driver Store. Automatyczna instalacja bez zgody użytkownika jest wykluczona.
- Domyślne zaznaczenie wyłącznie bezpiecznych, standardowych propozycji; rejestr i Wi-Fi zawsze domyślnie odznaczone.
- Podsumowanie zmian przed wykonaniem oraz osobna zgoda użytkownika.
- Weryfikacja kopii przed zmianą (Gaming Mode); eksport sterowników jest sprawdzany pod kątem obecności pakietów INF.
- Rollback pojedynczej operacji i przywracanie zestawu zmian.
- Dziennik operacji: czas, nazwa zmiany, wynik, lokalizacja kopii.
- Brak telemetrii bez osobnej, dobrowolnej zgody.
- Odmowa wykonywania zmian, gdy stan systemu jest nieznany albo kopia nie powiodła się.

## User Agreement

Pełny dokument: [USER_AGREEMENT.md](USER_AGREEMENT.md). Warunki są również prezentowane w aplikacji przy pierwszym uruchomieniu.

## Budowanie lokalne

Zainstaluj stabilny Rust z https://rustup.rs/ oraz wymagane narzędzia kompilacyjne dla Windows.

```powershell
cargo check
cargo run --release
cargo build --release
```

Plik wykonywalny: `target\release\nexus-optimizer.exe`.

## Wydania

Tag w formacie `vX.Y.Z` uruchamia GitHub Actions, które sprawdza projekt, buduje aplikację dla Windows i dołącza plik EXE oraz sumę SHA-256 do wydania.

## Zgłaszanie błędów

https://github.com/jakiszjeb/NEXUS-OPTIMIZER/issues

- Performance Overlay: osobne przezroczyste okno always-on-top z odczytem obciążenia i częstotliwości CPU oraz RAM przez sysinfo oraz GPU NVIDIA (użycie, temperatura, zegar, VRAM) przez nvidia-smi, odświeżane co sekundę. Uruchomienie narzędzia nie otwiera dodatkowego okna konsoli; NEXUS sprawdza też typowe lokalizacje instalacji NVIDIA. FPS i frametime są oznaczone jako niedostępne do czasu integracji z API gier; overlay nie wstrzykuje kodu do procesów gier. Wykres CPU/GPU pokazuje historię z ostatnich 60 sekund. Weryfikacja SHA-256 pobranych aktualizacji również uruchamia narzędzie bez okna konsoli. Wszystkie narzędzia konsolowe uruchamiane przez NEXUS (rejestr, plan zasilania, czyszczenie DNS i weryfikacja aktualizacji) działają bez wyskakujących okien konsoli.
