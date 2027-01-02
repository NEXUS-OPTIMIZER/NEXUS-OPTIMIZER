# NEXUS OPTIMIZER — NOTATKI PROJEKTU (status funkcji)

> **Wspólne notatki dla wszystkich modeli i osób pracujących nad projektem.**
> Po każdej sesji pracy zaktualizuj statusy poniżej i dopisz wpis w „Dzienniku zmian” na końcu pliku
> (data, kto/jaki model, co zmieniono, co zostało do zrobienia). Nie usuwaj starych wpisów.

**Ostatnia aktualizacja:** 19.12.2026  
**Repozytorium:** https://github.com/NEXUS-OPTIMIZER/NEXUS-OPTIMIZER  
**Najnowsze sprawdzone wydanie:** v0.3.38 (nowy interfejs opisany w sekcji 7 nie jest jeszcze w wydaniu)

## LEGENDA

- ✅ ZROBIONE — funkcja istnieje w kodzie.
- 🟡 CZĘŚCIOWO — działa część funkcji, ale brakuje pełnej implementacji.
- 🔵 PLAN — funkcja zaplanowana, ale nieukończona.
- 🔴 BLOKADA — próba implementacji nie przeszła kompilacji lub nie została scalona.
- ⚠️ OGRANICZENIE — funkcja wymaga decyzji użytkownika lub nie powinna być automatyzowana.

---

# 1. PODSUMOWANIE PROJEKTU

- Najnowsza sprawdzona wersja: v0.3.38.
- Biblioteka zawiera 170 pozycji w 15 kategoriach.
- 50 pozycji ma status diagnostyki automatycznej.
- 120 pozycji ma status instrukcji ręcznej.
- README deklaruje 35 obsługiwanych zmian automatycznych.
- Osobny zestaw diagnostyczny obejmuje 80 kontroli tylko do odczytu.
- Dostępny jest plik EXE w najnowszym wydaniu.

**Ważne:** diagnostyki nie są tweakami zwiększającymi FPS. Sprawdzają stan systemu, ale same nie zmieniają ustawień.

**Uwaga o „AI”:** Smart Scan / rekomendacje działają obecnie na regułach (`recommendations_from_scan` w `main.rs`), a nie na modelu AI. 🔵 Integracja modelu AI oceniającego wyniki skanu jest planowana — UI (Smart Scan → Zalecenia → potwierdzenie) jest na to gotowe.

# 2. GŁÓWNE FUNKCJE

### ✅ Skan systemu
- Informacje o wersji Windows, czas pracy systemu.
- Informacje o procesorze i pamięci RAM, dyskach.
- Odczyt planu zasilania.
- Kontrola usług, Defendera i Windows Update.

### ✅ Skan sprzętu
- CPU, GPU, płyta główna i BIOS, moduły RAM, dyski, karty sieciowe.
- Wykrywanie błędów urządzeń PnP.
- Odczyt informacji o sterownikach.

### ✅ Smart Scan (nowe UI)
- Jeden przycisk uruchamia po kolei: skan systemu → skan sprzętu → skan sterowników (tylko odczyt).
- Po zakończeniu przechodzi do „Zaleceń”, łącząc wyniki wszystkich trzech skanów i zachowując zaznaczenia użytkownika.

### ✅ System rekomendacji
- Analizuje wyniki skanowania, wykrywa określone problemy, przygotowuje zalecenia.
- Pozwala wybrać zmiany do zastosowania (przełączniki), obsługuje potwierdzanie operacji.
- Podział na „Automatyczne — z kopią i cofaniem” oraz „Ręczne — tylko wskazówki”.

### ✅ Biblioteka optymalizacji
170 pozycji w 15 kategoriach:

1. Windows i system. 2. Gaming i opóźnienia. 3. Grafika i GPU. 4. CPU i procesor. 5. RAM i pamięć.
6. Dyski i pliki. 7. Sieć i ping. 8. Sterowniki. 9. Bezpieczeństwo. 10. Prywatność.
11. Zasilanie i temperatury. 12. Monitor i obraz. 13. Audio. 14. Aplikacje i autostart. 15. Diagnostyka i stabilność.

### 🟡 Zaznaczanie i zbiorcze zastosowanie
- Wybór wielu pozycji, potwierdzanie operacji.
- Wykonywanie obsługiwanych zmian i diagnostyk.
- Próby cofania wcześniejszych zmian po błędzie.
- ✅ Zastosowanie zaznaczonych zmian i konserwacja działają w wątku w tle — interfejs nie zamarza (nowe UI).

Do dopracowania: kolejka wielu zadań, postęp per operacja, anulowanie (patrz sekcja 8).

### 🟡 Profile
- Moduł profili jest dostępny (Balanced / Gaming), zapisywanie i odczytywanie profili.
- Brakuje potwierdzenia pełnej automatyzacji wszystkich ustawień gier i systemu.

---

# 3. AUTOMATYCZNE ZMIANY SYSTEMOWE

### ✅ Gaming Mode
- Włącza AutoGameModeEnabled i AllowAutoGameMode, wyłącza GameDVR_Enabled.
- Tworzy kopię rejestru, weryfikuje zapisane wartości, próbuje przywrócić poprzednie ustawienia w razie błędu.

### ✅ Plan wysokiej wydajności
- Zapisuje GUID poprzedniego planu, przełącza plan, weryfikuje, obsługuje przywracanie.
- Uwaga: może zwiększyć temperatury i pobór energii. Nie gwarantuje wzrostu FPS.

### ✅ Wyłączenie akceleracji myszy
- Kopia rejestru; MouseSpeed, MouseThreshold1, MouseThreshold2 = 0; weryfikacja; próba rollbacku.

### ✅ Skrócenie opóźnienia menu Windows
- Kopia rejestru; MenuShowDelay = 100 ms; weryfikacja. Poprawia responsywność interfejsu, nie FPS.

### ✅ Bezpieczne czyszczenie TEMP
- Usuwa pliki z głównego folderu TEMP użytkownika starsze niż 7 dni, pomija pliki używane, czyści DNS.
- Pokazuje podgląd i ostrzeżenie o nieodwracalnym usunięciu.

### ✅ Aktualizacja definicji Defendera
- Aktualizuje definicje, sprawdza wersję sygnatur, wymaga zgody użytkownika.

### ✅ Punkt przywracania Windows
- Wymaga aktywnej Ochrony systemu. Nie zastępuje kopii ważnych plików.

### ✅ Startup Manager
- Wpisy Run i RunOnce bieżącego użytkownika, wybór do wyłączenia, kopia, odtwarzanie.

---

# 4. STEROWNIKI I AKTUALIZACJE

### ✅ Driver Center
- Odczyt urządzeń i pakietów Driver Store, aktualizacje przez Windows Update.
- Instalacja dopiero po zgodzie; punkt przywracania i eksport sterowników przed instalacją; raport wyników.

### ✅ Automatyczny updater NEXUS
- Sprawdza wydanie GitHub, pobiera EXE i SHA-256, weryfikuje, instaluje po potwierdzeniu, kopia poprzedniej wersji i rollback.

---

# 5. DIAGNOSTYKA I MONITOROWANIE

### ✅ 80 diagnostyk tylko do odczytu
Integralność plików systemowych, magazyn składników, dyski i wolne miejsce, TRIM, system plików, ping i utrata pakietów,
DNS i routing, karty sieciowe, Defender i zapora, SmartScreen i BitLocker, zdarzenia Windows, błędy aplikacji, autostart,
usługi i procesy, CPU i RAM, plik stronicowania, sterowniki, urządzenia PnP, sterowniki bez podpisu, odświeżanie monitora,
urządzenia audio, kopie zapasowe, punkty przywracania. Niektóre testy wymagają administratora lub dłuższego czasu.

### ✅ Live Monitor
- CPU (obciążenie, taktowanie), RAM, GPU NVIDIA (jeśli dostępne), historia wykresów, cykliczne odświeżanie.
- ✅ Wykres 60 s przewija się płynnie co klatkę (interpolacja między próbkami, wygładzone krzywe) — nowe UI.
- ✅ Metryki CPU/RAM są zbierane przez całą sesję (nie tylko na stronie Monitora) — zasila widżety pulpitu.

### 🟡 Performance Overlay
- Okno zawsze na wierzchu: CPU (z taktowaniem), RAM, GPU (temperatura, zegar), VRAM, płynny wykres CPU/GPU.
- ✅ NAPRAWIONE (19.12.2026): włączenie overlaya zamrażało całą aplikację, a ✕ nie działał. Przyczyną było okno typu
  `show_viewport_deferred` (glow/Windows). Teraz jest to `show_viewport_immediate`, rysowany w tej samej klatce co główne okno.
  Gdy overlay jest otwarty, aplikacja odświeża się w ~60 FPS także w tle (np. podczas gry).
- ✅ Wygląd przezroczystego Liquid Glass (jak widżety iOS / zegar): okno jest naprawdę przezroczyste (per-pixel alpha),
  tło za nim widać ostro, bez rozmycia. Szkło pokazuje się samą optyką (`paint_clear_glass` w `ui.rs`): jasne pasmo „grubości”
  przy krawędziach, ostry refleks u góry z lewej i odbicie na dole z prawej, połysk górnej powierzchni, miękkie przyciemnienie
  tylko pod tekstem. Moduł `win_glass` usuwa systemowy pasek tytułu (przebijałby przez szkło) i ramkę Windows 11.
  Przeciąganie za nagłówek, okrągły ✕ (na czerwono przy najechaniu).
- ✅ PRAWDZIWE SZKŁO NA GPU (`src/glass.rs`, przełącznik „Prawdziwe szkło (załamanie na GPU)” w Monitorze, domyślnie włączony):
  wątek w tle przechwytuje (GDI BitBlt, ~60/s) obszar ekranu pod overlayem + 48 px marginesu; overlay jest wykluczony
  z przechwytywania (`SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)`), więc nie załamuje sam siebie. Obraz idzie jako
  tekstura na GPU i jest rysowany na gęstej siatce (44×50) z przesuniętymi UV: soczewka przy krawędzi (pole odległości
  od zaokrąglonego prostokąta, profil (1−t)^2.4, pobiera światło spoza krawędzi), lekkie powiększenie środka i dyspersja
  kolorów (3 przebiegi R/G/B z różną siłą, łączone addytywnie). Na wierzchu tylko delikatne wykończenie (`paint_glass_finish`):
  cienka krawędź z refleksem, lekki połysk, opcjonalny odcień z suwaka; czytelność tekstu przez miękkie cienie pod wierszami
  (`text_halo`), bez „dymu”.
  ✅ AKTUALIZACJA: szkło jest teraz WIDOCZNE w OBS / Discordzie / na zrzutach. Obraz pod oknem pobierany jest przez
  Magnification API z filtrem wykluczającym (`MagSetWindowFilterList` + `MagSetImageScalingCallback`, ładowane dynamicznie
  z Magnification.dll), więc nasze przechwytywanie pomija overlay, a inne programy go widzą. Sprawdzone na żywo (overlay
  widoczny na zrzucie z prawdziwym załamaniem). Gdy Magnification API nie działa na danym systemie, automatyczny powrót do
  starego trybu (wykluczenie z przechwytywania + GDI) — wtedy overlay jest ukryty w OBS; UI pokazuje, który tryb działa.
  Test: zmienna środowiskowa `NEXUS_GLASS_DEBUG_DX=<px>` zostawia overlay widoczny dla zrzutów i próbkuje obszar przesunięty w bok;
  `NEXUS_OVERLAY_POS=x,y` ustawia pozycję startową overlaya i otwiera go od razu po starcie.
  ✅ Kanciaste rogi wokół overlaya (prostokątna ramka/cień Windows) usunięte: zdjęty styl WS_THICKFRAME
  i wyłączone rysowanie ramki przez DWM (`DWMWA_NCRENDERING_POLICY = DISABLED`).
  🔵 Pomysł: „tryb zrzutu” — przycisk, który na kilka sekund zamraża obraz szkła i pokazuje overlay dla zrzutów/OBS.
  Sprawdzone biblioteki z listy użytkownika: `rust-glass` i `liquid-rust` (wgpu 30 — inna wersja niż w egui 0.31, i załamują tylko
  własną scenę, nie obraz innych okien), `macos-liquid-glass`/`liquid-glass-rs` (tylko macOS), `liquid-glass-renderer` (brak w crates.io).
- ✅ Suwak „Przezroczystość overlaya” w Monitorze na żywo (pole `overlay_tint` w `App`, domyślnie 88%) — zapamiętywany
  w `settings.txt` razem z przełącznikiem szkła. 🔵 Do zrobienia: zapamiętywanie pozycji overlaya.
- (Wcześniej testowany akryl Windows z rozmyciem — zastąpiony na prośbę użytkownika, który chce szkła przezroczystego, nie mlecznego.)
- ⚠️ Gry w trybie pełnoekranowym wyłącznym (exclusive fullscreen) mogą przykrywać każde okno; overlay działa w trybie okienkowym/bez ramki.
- Brakuje pełnego pomiaru rzeczywistego FPS i frametime w głównej gałęzi.

### 🔴 PresentMon — FPS i frametime
- Osobna gałąź i Pull Request; planowana integracja PresentMon 2.6.1 (FPS, frametime, 1% low, proces gry na pierwszym planie).
- Status: PR nie jest scalony, powiązany workflow zakończył się błędem.

---

# 6. MODUŁY APLIKACJI

### ✅ Hardware Intelligence — skanowanie sprzętu, podzespoły, urządzenia.
### 🟡 Smart Gaming — wykrywanie gier, Gaming Mode; brak automatycznej optymalizacji ustawień każdej gry.
### 🟡 Privacy Center — odczyt części ustawień prywatności, kontrola uprawnień; wiele zmian to instrukcje ręczne.
### 🟡 App Manager — lista programów, narzędzia autostartu; brak bezpiecznego odinstalowywania z rollbackiem.
### 🟡 Network Optimizer — ping, utrata pakietów, DNS, routing, karty sieciowe; brak automatycznego strojenia routera.
### 🟡 Storage Cleaner — ograniczone czyszczenie TEMP i DNS; reszta wymaga ręcznej decyzji.
### 🟢 Testy sprzętu — stabilność i benchmark CPU, RAM, GPU, VRAM; brak testów w grach.
### 🟡 Recovery Center — przywracanie: kopie rejestru, plan zasilania, mysz, autostart, pakiety sterowników, poprzednia wersja NEXUS. Nie jest to pełny obraz systemu.

---

# 7. INTERFEJS

Kod interfejsu: `src/ui.rs` (cały wygląd, strony, okna potwierdzeń). Logika zmian systemowych pozostaje w `src/main.rs`.

### ✅ Interfejs Rust/egui 0.31
### ✅ Wygląd „Liquid Glass” w stylu Apple (zastąpił „ciemny gamingowy wygląd”)
- Animowana tapeta liczona analitycznie; szklane panele próbkują tapetę pod sobą z lekkim „załamaniem” przy krawędziach.
- Refleks światła na krawędziach (z lewego górnego rogu), brak połysków; płaskie przyciski-kapsuły; płaskie ikony jak w Ustawieniach Apple.
- Duże, grube nagłówki (Segoe UI Bold, ciasne odstępy liter); listy grupowane jak w Ustawieniach (wiersz: ikona · tytuł/opis · przełącznik/strzałka).
- Poświata podążająca za kursorem na szkle i subtelny bloom przycisków przy najechaniu.
  Zasięg skaluje się z wielkością okna (`light_scale` w `ui.rs`) i nie przekracza ~60% panelu, nad którym jest kursor.
- Ograniczenie ⚠️: szkło załamuje tylko tapetę — prawdziwe rozmycie treści pod spodem wymagałoby własnych shaderów GPU.
### ✅ Animacje
- Sprężyny (lekkie „dobicie”): przesuwane zaznaczenie w menu, przełączniki iOS, wciśnięcia przycisków, wysuwany pasek akcji, kontrolka segmentowa.
- Płynne przejścia stron, liczb, pierścieni i pasków postępu; płynne przewijanie kółkiem myszy.
- ~60 FPS gdy okno aktywne, 4 FPS gdy w tle.
### ✅ Nawigacja po lewej stronie (zmienione z prawej)
- 16 stron w 5 grupach (wcześniej 19 przycisków z duplikatami), liczniki (zalecenia, nowe zdarzenia, aktualizacje sterowników), wyszukiwarka menu.
### ✅ Pulpit (ekran startowy)
- Karta Smart Scan z pierścieniem wyniku/postępu i krokami Skan → Przegląd → Zatwierdzenie.
- Widżety CPU / RAM / GPU (duża liczba + własny płynny wykres), szybkie akcje, ostatnie zdarzenia.
### ✅ „Wyspa” statusu (jak Dynamic Island) u góry treści
- Bezczynnie: „Gotowy” + CPU/RAM; podczas pracy rozszerza się: etap, aktualnie sprawdzana rzecz, procent. Kliknięcie → Dziennik zdarzeń.
### ✅ Dziennik zdarzeń + powiadomienia
- Każde sprawdzenie, zmiana, kopia i błąd z godziną; powiadomienia (toasty) w prawym dolnym rogu.
### ✅ Wyszukiwarka biblioteki, filtr typu (Wszystkie/Automatyczne/Diagnostyka/Ręczne), kategorie, zaznaczanie, szczegóły pozycji
### ✅ Potwierdzanie zmian — wszystkie okna dialogowe przeniesione do jednolitego szklanego okna modalnego
### 🟡 Polski i angielski — nowe UI jest w pełni dwujęzyczne; część komunikatów z `main.rs` (statusy, wyniki skanów) nadal tylko po polsku.
### ✅ Ikona okna / logo — sześciokąt z literą „N” (rysowany kodem). 🔵 Lepsza grafika logo do zrobienia.

### 🟡 Biblioteka — dalsze poprawki
- ✅ Pełna szerokość list (pogrupowane wg kategorii), wyszukiwarka i filtry w osobnym panelu.
- 🔵 Stały (przyklejony) nagłówek z wyszukiwarką i przyciskami zaznaczania podczas przewijania.
- 🔵 Testy na aktualnym EXE z wydania.

### ✅ Integracja z Windows (19.12.2026)
- **Ikona w EXE:** `assets/nexus.ico` (16–256 px, generowana z logo: `cargo test write_app_icon -- --ignored`) + opis pliku
  („NEXUS Optimizer”, wersja z Cargo.toml) wbudowane przez `build.rs` (`embed-resource`, plik `assets/nexus.rc`).
  Pasek zadań, skróty i Eksplorator pokazują logo NEXUS.
- **Instalacja i skróty** (Aktualizacje → „Instalacja i skróty”, `src/install.rs`): kopia do `%LOCALAPPDATA%\Programs\NEXUS Optimizer`
  (bez admina), skrót na pulpicie i w menu Start (WScript.Shell, ścieżki przez zmienne środowiskowe), „Uruchamiaj z Windows”
  (HKCU Run, start z `--tray`), „Zamykanie chowa do zasobnika”. Stan sprawdzany w tle.
  ⚠️ Pasek zadań: Windows nie pozwala aplikacjom przypinać się samodzielnie — UI pokazuje instrukcję (prawy klik → Przypnij).
- **Zasobnik systemowy** (`src/tray.rs`, czysty Win32): ikona obok zegara (Windows 11 wrzuca nowe ikony do „ukrytych ikon”),
  lewy klik → szklany mini monitor (CPU/RAM/GPU, wykres, „Otwórz NEXUS”, przełącznik overlaya; zamyka się po utracie fokusu/Esc),
  podwójny klik → otwórz, prawy klik → menu (Otwórz, Monitor, Overlay, Zakończ). Odtwarzanie ikony po restarcie Eksploratora.
  Okno główne „w zasobniku” jest wysunięte poza ekran + usunięte z paska zadań przez `ITaskbarList` (egui potrzebuje żywego
  okna głównego do rysowania popupu/overlaya; style WS_EX_LAYERED były nadpisywane przez winit). W zasobniku: odświeżanie co 3 s,
  zbieranie metryk (w tym nvidia-smi) wstrzymane — zmierzone ~0% CPU.
- **Jedna instancja:** ponowne uruchomienie (skrót, menu Start) tylko wywołuje działającą kopię (mutex + wiadomość do okna zasobnika).
- **Automatyczne aktualizacje** (opcja, domyślnie WYŁĄCZONA zgodnie z umową użytkownika — tekst umowy zaktualizowany):
  zweryfikowana aktualizacja instaluje się po zamknięciu NEXUS (`on_exit`, bez restartu) albo od razu, gdy NEXUS jest w zasobniku
  (restart z `--tray`); ponowne sprawdzanie co 6 h. `schedule_self_update_with(path, restart)` w `main.rs`.
- Test hooki: `NEXUS_TRAY_TEST=1` (start w zasobniku + otwarty mini monitor), `NEXUS_OVERLAY_POS=x,y`, `NEXUS_GLASS_DEBUG_DX=px`.
- 🔵 Nie przetestowane na żywo: sam klik w ikonę zasobnika (zmodyfikowany pasek zadań na komputerze testowym), tworzenie skrótów
  i autostart (nie zmieniano pulpitu/rejestru użytkownika podczas testów), pełny cykl automatycznej aktualizacji (wymaga nowszego wydania).

---

# 8. FUNKCJE DO DOKOŃCZENIA

### 🔵 Pełniejsza automatyzacja biblioteki
- Więcej bezpiecznych zmian automatycznych, kopie przed zmianami, weryfikacja, rollback.
- Jasne statusy: AUTOMATYCZNY, DIAGNOSTYKA AUTO, INSTRUKCJA (w UI już widoczne jako ikony/podpisy).

### 🔵 Instrukcje krok po kroku
Każda ręczna pozycja: dokładna ścieżka w Windows, kroki, oczekiwany rezultat, sposób sprawdzenia.

### 🟡 Dopracowanie masowego wykonywania
- ✅ Wykonanie w tle bez blokowania interfejsu; ✅ nazwa zadania w „wyspie” i pasku; ✅ raport końcowy (powiadomienie + dziennik).
- 🔵 Kolejka wielu zadań, postęp per operacja, możliwość anulowania kolejnych zadań.

### 🔵 Dokończenie PresentMon — naprawa kompilacji, integracja z Overlay, FPS, frametime, 1% low, testy w grach.
### 🔵 Rozbudowa Network Optimizer — więcej testów, opóźnienia, stabilność, bezpieczne zmiany adaptera po zgodzie.
### 🔵 Rozbudowa App Manager — analiza autostartu, bezpieczne zarządzanie aplikacjami, kopie i potwierdzenia.
### 🔵 Rozbudowa Benchmark Center — testy CPU, GPU, pamięci, porównanie przed/po.
### 🔵 Model AI w Smart Scan — ocena wyników skanu i dobór zaleceń (z zachowaniem zasady: nic bez potwierdzenia).

---

# 9. FUNKCJE, KTÓRYCH NIE NALEŻY AUTOMATYZOWAĆ W CIEMNO ⚠️

- BIOS/UEFI i podkręcanie CPU/RAM.
- Ustawienia routera bez znajomości modelu i konfiguracji.
- Zmiany ustawień każdej gry bez sprawdzenia konkretnej gry.
- Wyłączanie Defendera i zapory dla FPS.
- Usuwanie plików osobistych.
- Odinstalowywanie aplikacji bez zgody.
- Wyłączanie nieznanych usług systemowych.

Każda zmiana powinna mieć kopię, zgodę użytkownika i weryfikację.

---

# 10. PRIORYTETY DALSZEJ PRACY

1. Przyklejony nagłówek biblioteki (wyszukiwarka + przyciski zaznaczania stałe podczas przewijania).
2. Ujednolicić statusy wszystkich pozycji.
3. Dodać indywidualne instrukcje krok po kroku.
4. Dokończyć rzeczywisty pomiar FPS i frametime (PresentMon).
5. Kolejka zadań w tle z postępem i anulowaniem.
6. Rozbudować Benchmark Center.
7. Rozbudować Network Optimizer.
8. Rozbudować App Manager.
9. Rozbudować Recovery Center.
10. Rozszerzać automatyzację wyłącznie tam, gdzie jest bezpieczna i możliwa do zweryfikowania.
11. Przetłumaczyć komunikaty z `main.rs` na angielski.
12. Model AI w Smart Scan.

---

# PLAN DOCELOWY (z dokumentu użytkownika „NEXUS OPTIMIZER — Docelowy plan rozwoju”, 19.12.2026)

Priorytety projektu: 1. stabilność, 2. bezpieczeństwo, 3. funkcjonalność, 4. wydajność, 5. czytelny interfejs,
6. łatwość obsługi, 7. automatyzacja, 8. możliwość przywracania zmian. Bezpieczeństwo jest nadrzędne wobec wydajności.

Każda pozycja biblioteki: status AUTOMATYCZNY / DIAGNOSTYKA AUTO / INSTRUKCJA, wpływ na system, skutki uboczne,
wymagane uprawnienia, weryfikacja, kopia ustawień i cofnięcie (jeśli możliwe). Każda operacja: sprawdzenie wymagań →
opis zmiany → zgoda → kopia → wykonanie → weryfikacja → zapis w historii → możliwość przywrócenia.

| Etap planu | Zakres | Stan (19.12.2026) |
|---|---|---|
| 1. Stabilność podstaw | brak zawieszania UI, kolejka zadań w tle, komunikaty błędów, statusy biblioteki, szerokość/przewijanie biblioteki | 🟡 UI nie zamarza (zadania w tle, overlay naprawiony), pełna szerokość biblioteki; brak kolejki z anulowaniem i przyklejonego nagłówka |
| 2. Monitoring | PresentMon (FPS, frametime, 1% low), Live Monitor, Overlay | 🟡 Live Monitor i overlay (szkło, OBS) gotowe; PresentMon 🔴 nie scalony |
| 3. Optymalizacje | więcej automatyzacji, instrukcje, kopie i weryfikacja, Smart Gaming | 🔵 |
| 4. Zarządzanie systemem | Driver Center, App Manager, Storage Cleaner, Privacy Center, Network Optimizer | 🟡 częściowo (patrz sekcja 6) |
| 5. Zaawansowane narzędzia | Benchmark, Recovery, historia, raporty, profile gier | 🔵 (Dziennik zdarzeń w UI to zalążek historii — jeszcze nie zapisywany na dysk) |
| 6. Finalne dopracowanie | pełne tłumaczenia, testy Win10/11 i sprzętu, zużycie zasobów, testy aktualizatora | 🔵 (tryb zasobnika: ~0% CPU) |

Wymagania z planu, których jeszcze brak: overlay — zmiana rozmiaru i wybór parametrów/wyglądu; historia zapisywana
na dysk z wyszukiwaniem, filtrowaniem i eksportem; profile gier z przywracaniem ustawień po zakończeniu gry;
analiza zajętości dysku i dużych plików; App Manager z wydawcą, wersją, datą i przejściem do deinstalatora.

---

# PRZEGLĄD KONKURENCJI I OPTYMALIZACJI (19.12.2026)

Źródła: Hone (hone.gg, support.hone.gg), Chris Titus WinUtil, Atlas OS, valleyofdoom/PC-Tuning, poradniki PC Gamer /
tier1settings. Większość twierdzeń producentów (Hone) to ich własne deklaracje — brak niezależnych testów.

**Co robi Hone (wzorce UX warte skopiowania):** optymalizacje pogrupowane wg efektu (FPS, input lag, sieć, dysk,
tło, prywatność); etykiety „Beta” i „Power Hungry” (więcej prądu); przycisk „cofnij wszystko”; „Boost/Game Mode”
aktywny tylko w czasie gry; presety per gra (LoL, CS2, Roblox, Minecraft…); czyszczenie cache (miniatury, czcionki,
Discord); wprost ostrzega, że część zaawansowanych opcji może dać BSOD. WinUtil: podział Essential (bezpieczne) /
Advanced (ostrożnie) + punkt przywracania przed zmianami. Atlas: nie robi tweaków „placebo / marginalnych”.

**Wiarygodność (konsensus źródeł):** ~1/3 popularnych tweaków daje mierzalny efekt, ~1/3 to placebo na nowym Windows,
~1/3 naprawiało problemy dawno załatane. Zalecenie wszystkich: A/B test (benchmark w grze, średni FPS + 1% low).
→ NEXUS powinien przy każdej zmianie FPS proponować pomiar „przed/po” (Benchmark Center + PresentMon).

### ✅ Do dodania — sprawdzone i odwracalne (AUTOMATYCZNY z kopią)
1. **Optymalizacje gier w oknie** (Win11, `HKCU\Software\Microsoft\DirectX\UserGpuPreferences` → `DirectXUserGlobalSettings`
   `SwapEffectUpgradeEnable=1;`) — niższe opóźnienie DX10/11 w trybie okna/bez ramki.
2. **HAGS** (`HKLM\SYSTEM\CurrentControlSet\Control\GraphicsDrivers\HwSchMode=2`, restart, admin) — WARUNKOWE: wymagane
   do generowania klatek DLSS/FSR; u części osób stuttering → etykieta „przetestuj”, z pomiarem przed/po.
3. **Przechwytywanie w tle Xbox Game Bar wył.** (`HKCU\...\GameDVR\AppCaptureEnabled=0`) — uzupełnienie Gaming Mode.
4. **Efekty wizualne: animacje wył.** (VisualFXSetting / MinAnimate) — drobny, bezpieczny zysk responsywności.
5. **Czyszczenie cache shaderów** (DirectX Shader Cache, `%LOCALAPPDATA%\NVIDIA\DXCache`, `D3DSCache`) z podglądem —
   pomaga przy stutterach po aktualizacji sterownika; cache odbuduje się sam (pierwsze uruchomienie gry wolniejsze).
6. **Cache miniatur / czcionek / Discorda** (jak Hone) — tylko z podglądem i rozmiarem.
7. **Prywatność „Essential” (WinUtil):** identyfikator reklamowy wył., porady/sugestie w Start wył., wyniki Bing w
   wyszukiwarce Start wył., Optymalizacja dostarczania P2P → tylko sieć lokalna. Wszystko HKCU/odwracalne.

### 🩺 Do dodania — diagnostyka z wysokim realnym zyskiem (DIAGNOSTYKA AUTO + INSTRUKCJA)
> ✅ ZROBIONE (19.12.2026) punkty 8, 9, 10 i 14: kontrola „Monitor, pamięć i zasilanie (gaming)” w skanie systemu
> (`GAMING_HW_CHECK` + `gaming_hw_advice` w `main.rs`, test `gaming_hw_advice_detects_real_issues_only`). Tylko odczyt;
> wyniki trafiają do Zaleceń jako „Ręczne — tylko wskazówki”. Progi: ≤75 Hz przy obsłudze ≥100 Hz; DDR4 ≤2666 /
> DDR5 ≤4800 MT/s (bez laptopów); 1 moduł (bez laptopów); laptop na baterii. Uwaga: `MaxRefreshRate` z WMI bywa
> niedokładny, dlatego opis mówi „karta zgłasza obsługę do…”.

8. **Monitor nie działa z maks. odświeżaniem** (np. 60 Hz na monitorze 144/165 Hz) — częsty i ogromny zysk płynności.
   Odczyt bieżącej vs maks. częstotliwości; instrukcja: Ustawienia → Ekran → Zaawansowane.
9. **RAM bez XMP/EXPO** (`Win32_PhysicalMemory`: `ConfiguredClockSpeed` < `Speed`) — instrukcja włączenia w BIOS
   (NIGDY automatycznie). Realny wzrost FPS/1% low w grach CPU-bound.
10. **RAM w trybie single-channel** (liczba modułów / sloty) — informacja + instrukcja.
11. **G-Sync/FreeSync/VRR i „Zmienna częstotliwość odświeżania” Windows** — sprawdzenie i instrukcja.
12. **NVIDIA Reflex / Low Latency Mode** — instrukcja (w grze / w panelu NVIDIA); nie zmieniamy profili sterownika.
13. **Aplikacje w tle zjadające CPU/RAM w trakcie gry** (overlaye, launchery, przeglądarka) — lista z Live Monitora.
14. **Laptop na zasilaniu z baterii / tryb oszczędzania energii** — ostrzeżenie przed grą.
15. **Izolacja rdzenia / Integralność pamięci (VBS/HVCI)** — tylko DIAGNOSTYKA + uczciwa informacja (kilka % FPS w
    części gier vs bezpieczeństwo). Bez automatycznego wyłączania — zgodnie z zasadami bezpieczeństwa projektu.

### ❌ Nie dodawać (placebo, przestarzałe albo ryzykowne)
- Wyłączanie Nagle'a (gry używają UDP), automatyczne „optymalizatory RAM” w tle / czyszczenie standby list (ręczne kompaktowanie jest, na prośbę właściciela), ręczne TCP/IP autotuning.
- Wyłączanie HPET / dynamic tick przez bcdedit, wymuszanie timer resolution (wyniki sprzeczne, Win11 ogranicza per proces).
- Core parking / interrupt steering / affinity hacki (Hone sam oznacza jako ryzykowne/BSOD).
- Wyłączanie Defendera, zapory, Windows Update, łatek Spectre/Meltdown, masowe wyłączanie usług — sprzeczne z zasadami.
- „Debloat” usuwający komponenty Windows (Store, Edge WebView) — psuje aktualizacje i aplikacje.

### 💡 Pomysły funkcji (z konkurencji)
- Profile per gra: zastosuj przy starcie gry, cofnij po wyjściu (Hone Boost) — zgodne z planem, etap 3/5.
- Etykiety w bibliotece: „Przetestuj”, „Więcej prądu”, „Wymaga restartu”, „Admin”, „Beta”.
- Jeden przycisk „Cofnij wszystkie zmiany NEXUS”.
- Raport „przed/po” po każdej sesji optymalizacji (FPS, 1% low, temperatury).

---

# BUDOWANIE (Windows, toolchain GNU)

- Rust stable `x86_64-pc-windows-gnu`; potrzebny `dlltool` (katalog `self-contained` toolchaina) i `as.exe` (np. WinLibs MinGW) w PATH.
- (28.12.2026) Windows wyczyścił folder Temp razem z MinGW i zbudowanymi zależnościami. Na komputerze właściciela, w folderze `tools/` obok repo, leży zamiennik: własny `as.exe` (źródło `as.rs`, składa kod przez rustc), kopia `dlltool.exe` i `libdwmapi.a`. Wystarcza do profilu debug: `cargo test --offline --bins`, `cargo build --offline --bins`, `cargo clippy`. Profil release i zmiana wersji albo ikony potrzebują gcc i windres, więc wydania buduje CI.
- (2.01.2027) Temp został znów częściowo wyczyszczony. Biblioteka `ring` potrzebuje gcc, więc jej część w C leży teraz gotowa w `tools/lib/libring_core_0_17_14__.a`, a `.cargo/config.toml` obok repo każe cargo jej użyć. Po zmianie wersji `ring` trzeba to zrobić od nowa.
- Zrzuty okna testowego: `tools/shots/shot.sh <NEXUS_TEST_PAGE> <plik.png> [wysokość] [sekundy] [język]`, zatrzymanie `tools/shots/stop.sh`.
- Przy długiej ścieżce projektu ustaw krótki `CARGO_TARGET_DIR` (np. `C:\Temp\nxt`), inaczej linker przekracza limit długości ścieżki.
- `cargo test` — 11 testów; `cargo clippy --all-targets` — `src/ui.rs` bez uwag, stare ostrzeżenia w `main.rs`.
- Do testów UI uruchamiaj z osobnym `APPDATA`, żeby nie ruszać prawdziwych ustawień i akceptacji umowy.

---

# DZIENNIK ZMIAN

### 2.01.2027: Claude (Opus 5.6), ukryte koparki: test z Menedżerem zadań i czujka w tle (wydane jako 1.2.0)
- Osobna zakładka „Ukryte koparki” w menu, grupa Bezpieczeństwo (`src/ui_load.rs`), logika w `src/load/` (`mod.rs` test, czujka i ocena; `meter.rs` pomiar; `program.rs` podpis i miejsce pliku).
- **Test** (około 3 minut, za zgodą w okienku): minuta pomiaru, NEXUS otwiera Menedżera zadań, pomiar przy otwartym, prośba o zamknięcie, pomiar po. Alarm tylko wtedy, gdy obciążenie spadło i wróciło. Menedżera zamyka użytkownik, bo działa z wyższymi uprawnieniami niż NEXUS.
- **Czujka** (`watch_load` w ustawieniach, domyślnie wyłączona): odczyt co 5 s, także w zasobniku. Zapisuje w `load.json` programy, które obciążają komputer po 3 minutach bez myszki i klawiatury, oraz te, które cichną po otwarciu Menedżera zadań i wracają po jego zamknięciu. Program na wierzchu (film, gra na padzie) jest pomijany. Najwyżej 50 programów, przycisk „Wyczyść”. Pliku nie ma w zgłoszeniach ani w pliku konfiguracji.
- Pomiar bez uprawnień administratora i bez otwierania obcych procesów (antycheaty): `NtQuerySystemInformation` i licznik `GPU Engine`. Odczyt trwa 3 ms, czujka w zasobniku zużywa 0,05% jednego rdzenia.
- Zasady: NEXUS nie jest antywirusem, niczego nie kończy, nie usuwa i nie pisze „masz wirusa”. Spokojny komputer to „nie było czego sprawdzić”, a nie „czysto”. Nie dodawać listy innych narzędzi (Process Explorer itp.): taka lista w EXE wygląda dla antywirusów jak ukrywanie się przed nimi.
- Sprawdzone na udawanej koparce (4 procesy, które milkną przy `Taskmgr.exe`): znalazły ją test i czujka, także w zasobniku (`cargo test a_pretended_miner -- --ignored --nocapture --test-threads=1`, około 4,5 minuty). Prawdziwy Menedżer zadań otwiera się, NEXUS go zauważa, a obciążenie spada z 20% do 5% (test `the_real_task_manager_is_opened_and_noticed`, zamyka go człowiek). Gdy nikt go nie zamknie, test kończy się komunikatem po 3 minutach. Niesprawdzone: cały test z prawdziwym Menedżerem aż do wyniku, prawdziwa koparka, Windows 10, karty inne niż NVIDIA.
- Ekrany do obejrzenia: `NEXUS_TEST_PAGE=load:hides | hidden | busy | quiet | watch | ask | run`. Na stronie projektu funkcja ma kartę z obrazkiem `site/img/koparki.jpg` (przykładowe dane).
- Cotygodniowa kontrola czeka, aż test się skończy, żeby nie zaburzać pomiaru.

### 31.12.2026: Claude (Opus 5.6), link do skanu VirusTotal na stronie
- Pod przyciskiem pobierania jest link do raportu VirusTotal (`a.scan`). Pokazuje się tylko wtedy, gdy `SCANNED` w `site/app.js` to suma SHA-256 najnowszego instalatora, więc po nowym wydaniu sam znika.
- Po każdym wydaniu: wrzucić `NEXUS-Optimizer-Setup.exe` na virustotal.com, obejrzeć wynik i dopiero wtedy wpisać jego sumę do `SCANNED`. Alarmy najpierw wyjaśnić (`docs/PODPIS-I-ANTYWIRUSY.md`). Nie pisać na stronie „0 wykryć” ani „bezpieczny na 100%”, bo wynik się zmienia.
- Pierwszy skan instalatora 1.1.1 (31.12.2026): 2 z 69. SecureAge „Malicious” i Skyhigh „BehavesLike.Win32.ObfuscatedPoly.vc”, Microsoft i pozostałe nic. Link czeka (`SCANNED` puste), dopóki alarmy nie znikną albo właściciel nie zdecyduje inaczej. Adresy do zgłoszeń: https://docs.virustotal.com/docs/false-positive-contacts
- Skan instalatora 1.2.0 (2.01.2027): 4 z 70. Doszły Microsoft „Trojan:Win32/Wacatac.B!ml” (ocena modelu) i Arctic Wolf „Unsafe”, zostały SecureAge i Skyhigh. `SCANNED` dalej puste. Przyczyna nieustalona. Podejrzenie: czujka sprawdza, czy działa `Taskmgr.exe` i czy ktoś siedzi przy komputerze, a tak samo robią koparki. Wersja przenośna niesprawdzona (VirusTotal pokazał captchę). Lokalny skan Defendera bez ochrony chmurowej nic nie znalazł, ale to słaby dowód.
- Przez ten alarm właściciel cofnął pobieranie (2.01.2027): na GitHubie „Latest” to 1.1.1, a 1.2.0 zostaje na liście wydań. Po odpowiedzi Microsoftu i czystym skanie: `gh release edit v1.2.0 --latest`, a w `site/index.html` zdjąć `hidden` z karty „Ukryte koparki” i w pytaniu „Czy NEXUS jest już gotowy?” wpisać 1.2 (PL i EN). Zwykły push na main tego nie zmienia, bo znacznik v1.2.0 już istnieje.

### 31.12.2026: Claude (Opus 5.6), link do wywiadu na PC Boomer
- Wywiad ukazał się 30.12.2026: https://www.pcboomer.pl/artykul/nexus-optimizer-wywiad-tworcami. Link jest w README i pod pytaniami na stronie (`site/index.html`). Treść zgadza się z tym, co wysłaliśmy.

### 29.12.2026: Claude (Opus 5.6), opis strony TechManiacHD (wydane w 1.2.0)
- Okno „Przeanalizuj różne profile” ma opis zaproponowany przez autora strony (PL i EN dosłownie, DE i ES przetłumaczone) i dopisane zdanie o reklamach.
- Jego analizator v1.5.3 pokazuje „Pamięć niesprawdzona” dla `load=memory` ze `score` poniżej 5 GB/s albo pustym i pomija fałszywe `idle`. Sprawdzone na logach z GTX 1660 i na sztucznym logu 1.1.1 z pustym `score`. Po wczytaniu pliku strona pobiera tylko własne artykuły, niczego nie wysyła.
- (2.01.2027) v1.5.4 i v1.5.5: przy niesprawdzonej pamięci nie ma już „Stan wzorowy” ani bilansu mocy, na stronie i na karcie PNG. Została ocena „Kondycja: 4/5” w tekście z „Kopiuj raport” (PL i EN), zgłoszona autorowi w mailu.
- `docs/LOG-KARTY.md`: GTX 1660 zgłasza `idle` także pod obciążeniem.

### 29.12.2026: Claude (Opus 5.6), test pamięci karty, brakujące ikony i opis prywatności (wydane jako 1.1.1)
- W „Zaleceniach” przed pierwszą kontrolą i w „Czyszczeniu” zamiast ikony był pusty kwadrat (🩺 i 🧹 nie ma w czcionkach egui). Zamienione, pilnuje tego test `every_icon_is_in_the_fonts`.
- `PRIVACY.md` i pytanie „Czy NEXUS zbiera dane?” na stronie wymieniają teraz też cotygodniową kontrolę: sama sprawdza łącze (router, 1.1.1.1, DNS) i aktualizacje Windows.
- Zmierzone na wydanym 1.1 (Ryzen 9 9900X3D): schowany przy zegarze 0% procesora i 53 MB, okno zwinięte do paska 0,2-0,3% i około 120 MB, bo rysuje się dalej 4 razy na sekundę.
- Komputer z RTX 5060 Ti był przed NEXUSEM zoptymalizowany AtlasOS-em i ręcznie. Wynik CS2 304 → 313 FPS (+3%) to samo podkręcenie karty, więc nie pokazuje, ile dają tweaki. Do tego potrzebny jest czysty Windows.
- Logi z GTX 1660 (stacjonarny, NEXUS 1.1.0, sterownik 621.47), trzecia karta sprawdzona na żywo. Ciszej: zegar do 1800, rdzeń +75: 81 → 60 W, 63 → 57°C, 1,031 → 0,875 V, szybkość −4,4%. Więcej FPS: rdzeń +45, pamięć +750: 85 → 89 W, 64 → 66°C, szybkość +2,9%. `fan_rpm` i hotspot działają.
- **Naprawione w 1.1.1: test pamięci karty, który nic nie sprawdził.** Na tym GTX 1660 (6 GB) test zrobił 0,35–0,53 GB/s zamiast 169, karta była w spoczynku (P5/P8), a oba testy końcowe dostały `ok`. Z tego komputera szedł wtedy stream na Discordzie. Gdy inny program zajmie pamięć karty, Windows przerzuca nasze bloki do RAM. Odtworzone na RTX 5060 Ti testem `a_card_taken_by_another_program`: 377 → 2,7 GB/s, po poprawce wraca do około 250 GB/s na mniejszej ilości pamięci.
  - `stress/gpu.rs`, `Room`: mniej niż 5 GB/s (`CROWDED`) albo mniej niż 1/10 najlepszej szybkości, dwa razy z rzędu po pół sekundy = o połowę mniej pamięci w teście, najmniej 512 MB. Gdy i to się nie mieści, test kończy się `NoMemory`. Karty bez własnej pamięci porównują się tylko ze sobą.
  - `gputune::search`: pomiar pamięci musi mieć co najmniej 5 GB/s i połowę szybkości fabrycznej (`checked`), inaczej jest powtarzany, a potem krok odpada (`Slower`). Podkręcona pamięć, której nie sprawdził test końcowy, wraca do 0 i test końcowy idzie jeszcze raz. `Found::crowded` pokazuje pod wynikiem, co zamknąć. Brak miejsca (`NoMemory`) nie jest już zgłaszany jako błąd karty.
  - Niesprawdzone: całe szukanie na GTX 1660 z tą poprawką.
- `score` tej samej karty na fabrycznych ustawieniach różni się między dwoma plikami z GTX 1660 o 2,7% (4930 i 4800), a na RTX 5060 Ti o 0,2%. Na słabszych kartach porównywać tylko w obrębie jednego pliku.

### 28.12.2026: Claude (Opus 5.6), strona do analizy logów karty (wydane w 1.1.1)
- Przycisk „Przeanalizuj różne profile” na stronie „Podkręcanie karty” jest widoczny: adresy (PL i EN) w `ANALYSER_PL` i `ANALYSER_EN` w `src/ui_gaming.rs`. Prowadzi na stronę TechManiacHD, która czyta logi 1.0 i 1.1 razem z `load=dx12`.
- Sprawdzone na niej: log z 1.1, trzy starsze (quiet-2, cut, porownanie) i dwa sztuczne (błędy w dx12, laptop z `power+heat`). Liczby zgadzają się z naszymi, a po wczytaniu pliku strona nie wysłała żadnego żądania.

### 28.12.2026: Claude (Opus 5.6), karta po starcie, skróty, DirectX 12, obrazek, OBS, anticheaty, CapFrameX (wydane jako 1.1)
- Ustawienia karty mogą włączać się same po starcie Windows (`src/startup.rs`, opis: `docs/GAMING.md`). Domyślnie wyłączone; po nagłym wyłączeniu komputera albo restarcie sterownika karta zostaje na fabrycznych.
- Drugi test karty, w DirectX 12 (`src/stress/gpu12.rs`). Jest na stronie testów i w szukaniu ustawień: 15 s na fabrycznych i 60 s przed testem końcowym. W logu to `load=dx12`.
- Obrazek PNG „przed i po” (`src/share.rs`) dla ustawień karty i pomiaru FPS: kopiowanie do schowka albo zapis. Rysuje go własny mały renderer trójkątów z egui, bez okna i karty graficznej.
- Po niemiecku pamięć karty nie nazywa się już „Arbeitsspeicher”.
- Skróty na pulpicie: ciszej, więcej FPS, fabryczne (`src/startup.rs`, `src/install.rs`). NEXUS pamięta teraz oba wyniki szukania naraz, wcześniej nowy kasował poprzedni.
- „Nagrania z OBS” na stronie licznika FPS (`src/obs.rs`): czy nagranie gubiło klatki i przez co. „Zapisz klatki” przy pomiarze daje CSV dla CapFrameX (`src/fps.rs`).
- „Anticheaty: czy wejdziesz do gry” na stronie „Gry i profile” (`src/anticheat.rs`). Tabela wymagań i źródła: `docs/GAMING.md`. Przy większych wersjach trzeba je sprawdzić i zmienić „grudzień 2026” w tekście.
- Sprawdzone: 183 testy, wykrywanie wstawionych błędów w DirectX 12 na RTX 5060 Ti, odczyt prawdziwych dzienników OBS 32 i zabezpieczeń tego komputera, wygląd po polsku, niemiecku i hiszpańsku.
- Niesprawdzone na żywo: prawdziwe zadania po restarcie Windows i ze skrótów oraz ich usuwanie przez deinstalator, wczytanie pliku w samym CapFrameX, transmisja z OBS ze zgubionymi klatkami (format linii z kodu OBS), komputer bez Secure Boot, TPM albo IOMMU, pełne szukanie z nowym testem, kopiowanie obrazka do Discorda, Windows 10, inne karty.
- Pomysły na współpracę z innymi programami: `docs/POMYSLY.md`, na końcu.

### 20.12.2026: Claude (Opus 5.5), silnik tweaków i DNS
- Nowy silnik odwracalnych zmian (`src/tweaks/`), `state.json`, historia, 25 tweaków, DNS Switcher (`src/dns.rs`), ekrany (`src/ui_tweaks.rs`). Opis i lista braków: `docs/TWEAKI.md`.
- Smart Scan: nowa kontrola dysku systemowego, hibernacji, wirtualizacji, VBS i Resizable BAR (tylko odczyt).
- Naprawione „Otwórz ›”: XMP/EXPO nie otwiera już Menedżera zadań, a laptop na baterii otwiera ustawienia zasilania.
- README: poprawione liczby Biblioteki (5 automatycznych, 80 diagnostycznych, 85 ręcznych).
- Tryb gry (`src/games.rs`): wyciszenie powiadomień odporne na crash, wydajna karta graficzna dla gry. Czyszczenie cache (`src/cache.rs`).
- Test łącza (`src/nettest.rs`, `src/ui_nettest.rs`, opis: `docs/TEST-LACZA.md`): prędkość z wyborem serwera, ping pod obciążeniem, 60 s pingu, wahań i strat, historia, eksport. Sprawdzone na żywo na małej ilości danych; pełny tryb bez limitu jeszcze nie.
- Przebudowane Zalecenia: treść do 1360 pt, komunikaty jako jedno zdanie + etykieta + ścieżka do skopiowania + „Szczegóły techniczne” (`status_view`, `status_card` w `ui.rs`, działa na wszystkich ekranach), etykiety wierszy (`rec_tag`), obrys fokusu klawiatury.
- Gaming Mode, mysz i opóźnienie menu z Zaleceń przechodzą przez nowy silnik i wspólną historię.
- Podkręcanie na GTX 1660 Ti kończyło się błędem (zgłoszenie użytkownika). Poprawione w `src/gputune.rs`, sprawdzone na udawanych kartach, jeszcze nie na prawdziwej 1660 Ti. Wydane w v0.8.2, razem z przełącznikiem „Sprawdzaj nowe wersje”, `PRIVACY.md` i `CODE_SIGNING.md`.
- 0.8.2 na GTX 1660 Ti dalej daje „Karta nie potwierdziła zmiany”: sterownik mówi „tak”, a odczyt jest inny. W v0.8.3 (użytkownik potwierdził, że na 1660 Ti już działa; nie wiadomo, która ze zmian pomogła): trzy sposoby z czekaniem na odczyt, pamięć przed rdzeniem, błąd z wartościami, raport z próbą. Zapis przez NVAPI nie był jeszcze uruchomiony na prawdziwej karcie, odczyt zgadza się z NVML na RTX 5060 Ti.
- 21.12.2026: właściciel zmienił nazwę konta z `jakiszjeb` na `crackahash`, repozytorium jest teraz pod https://github.com/crackahash/NEXUS-OPTIMIZER. Wersje do 0.8.3 przyjmują aktualizacje tylko z adresów `jakiszjeb`, więc nowych wersji nie pobiorą same (trzeba raz pobrać ręcznie). Od v0.8.4 wszędzie jest `crackahash`. Stara nazwa `jakiszjeb` jest wolna: ktoś obcy mógłby ją zająć i podsunąć aktualizację starym wersjom, więc właściciel powinien ją zająć. Strona pobierania po włączeniu Pages: https://crackahash.github.io/NEXUS-OPTIMIZER/.
- 21.12.2026 (później): repozytorium przeniesione do organizacji `NEXUS-OPTIMIZER`: https://github.com/NEXUS-OPTIMIZER/NEXUS-OPTIMIZER. Od v0.8.5 aplikacja przyjmuje aktualizacje tylko z tego adresu (0.8.4 tylko z `crackahash`, ale użytkowników jeszcze nie było). Konto `crackahash` zostaje (osoba w `CODE_SIGNING.md`). Strona pobierania po włączeniu Pages: https://nexus-optimizer.github.io/NEXUS-OPTIMIZER/.
- 21.12.2026: nowe menu (`sidebar` w `src/ui.rs`). Dawne podzakładki są osobnymi stronami: `Page::Fps`, `GpuTune`, `Fans`, `Cs2` (rysuje je `page_gaming` po `Page::gaming_tab`), `Stability`, `Benchmark`, `Crashes`, `Bios` (`page_stress` po `Page::stress_tab`), `GamePing` (`page_network`, który ma już tylko DNS / Test łącza / Diagnostyka). Grupy z nagłówkami: Granie, Podkręcanie i testy, Optymalizacja, Ten komputer, Bezpieczeństwo. Na pulpicie kafelki „Najważniejsze narzędzia”. Wyszukiwarka w menu zna dodatkowe słowa (`Page::keywords`, np. „oc”, „undervolt”, „bsod”). Menu samo przewija się do otwartej strony. Test: `NEXUS_TEST_PAGE=page:<nazwa strony>`, np. `page:gputune`. Nowe napisy w `assets/lang/ui.txt`.
- 21.12.2026: nowe tweaki z realnym efektem. `background_apps_off` (tweaks.json, polityka AppPrivacy LetAppsRunInBackground=2). Skrypty z cofaniem w `library.ps1`: `nic_power_off` (pole „Zezwalaj komputerowi na wyłączanie” przez WMI MSPower_DeviceEnable oraz EEE/Green Ethernet/Power Saving Mode na 0, potem restart karty) i `usb_suspend_off` (powercfg, jak `pcie_power`). Strona „Podkręcanie karty” ma sekcję „Sterownik i BIOS”: stan Resizable BAR (NVML BAR1 > 256 MiB, `Card::rebar`) i przełącznik „Pamięć shaderów bez limitu” (NVAPI, globalny profil, ustawienie 0x00AC8497 = 0xFFFFFFFF, cofanie w `nvidia-originals.json` pod kluczem `*`). Strona BIOS ma kroki włączania Resizable BAR. Nie uruchamiane na prawdziwym komputerze: zapis pamięci shaderów, oba skrypty (odczyty sprawdzone: na komputerze testowym EEE/Green Ethernet i usypianie USB już wyłączone, Resizable BAR włączony).
- 21.12.2026: jeden restart dla wielu zmian (`src/ui_restart.rs`). Pasek „Czeka na restart” na górze każdej strony zbiera zmiany od startu Windows (tweaki z tagiem restart/signout, `memtest`, aktualizacja Windows). Okno „Kiedy uruchomić komputer ponownie?”: za chwilę / 5 / 15 / 30 min / 1 / 2 godz., opcja BIOS, potem odliczanie na pasku i „Anuluj restart”. `restart_pc` i `bios_restart` mają linię `$delay = 60`, którą `scripts::restart_in` podmienia. Pomocnik administratora przyjmuje tryb `in<sekundy>` (≤ 86400) tylko dla tych skryptów. Otwarcie tych skryptów z biblioteki lub naprawy otwiera planer. Nie uruchamiane naprawdę (żeby nie restartować komputera).
- 21.12.2026 (0.8.9): treść każdego okna potwierdzenia (`confirm_modal`) przewija się w wysokości ekranu minus 250 px, więc przyciski zawsze są widoczne (zgłoszenie: 28 zmian na laptopie). Hak testowy `library:changes` zaznacza wszystkie zmieniające skrypty.
- 21.12.2026: zgłoszenie z laptopa (Predator): szukanie granicy rdzenia stało 10 min na +240 MHz. Przyczyna: karta przestała odpowiadać bez błędu, a `stress::run` czeka na wątek karty w `thread::scope`, więc `end` nie przychodziło. `gputune::Real::run` ma teraz strażnika `hung`: po czasie testu + 30 s zatrzymuje obciążenie, czeka do 10 s i uznaje krok za niestabilny. Ta sama blokada może zdarzyć się w „Teście stabilności”.
- 22.12.2026: naprawione u źródła w `stress::run`: wątek karty nie jest już łączony w `thread::scope` (osobny wątek + kanał). `watch` kończy test jako `GpuLost("> 30 s")`, gdy karta od 30 s nie dała wyniku (dopiero po pierwszym wyniku), a po końcu testu `gpu_end` czeka na kartę do 10 s; zawieszony wątek zostaje porzucony. Test `a_card_that_stops_answering_ends_the_test`. Nie sprawdzone na prawdziwie zawieszonej karcie; kolejny test po takim zawieszeniu może nie wystartować (`NotStarted`), dopóki sterownik się nie zresetuje.
- 22.12.2026: speed test. Zgłoszenie: na żywo pokazywał 200 Mb/s, a wynik 50–70. Na żywo była szybkość z ostatniej sekundy, wynik to średnia z chwilowymi przestojami (telefon/Wi-Fi). `nettest::rate` liczy teraz jak Ookla: odczyty co 0,5 s po rozpędzeniu, bez najwolniejszych 30% i najszybszych 10%; przy < 5 odczytach zwykła średnia. Duża liczba w trakcie pokazuje ten sam wynik (`live_mbps = rate(...)`), więc koniec nie odskakuje. Pod wynikiem dopisek, jak liczony. Test `short_stalls_do_not_sink_the_result`. Nie sprawdzone na żywo (łącze z telefonu).
- 22.12.2026: nowe tweaki (wszystkie zwykłe wartości rejestru z kopią i cofaniem): prywatność `start_recommendations_off` (Win11 22621+), `setup_nags_off`, `tailored_experiences_off`, `feedback_requests_off`, `typing_data_off`; system `fast_startup_off`, `autoplay_off`, `remote_assistance_off`. Nowe skrypty: `uptime_check` (Bad po 7 dniach → `restart_pc`; mówi, gdy szybkie uruchamianie jest włączone), `power_mode_check` (suwak trybu zasilania w planie Zrównoważony; Bad przy Najlepszej efektywności na ładowarce → `power_mode_open`), `display_gpu_check` (stacjonarny z osobną kartą: monitor w złączu płyty; sama informacja, bo naprawa jest fizyczna; pomocnik `[Screens]::Adapter`). Sprawdzenie Wi-Fi mówi o paśmie 2,4 GHz. Na stronach: Sprzęt → Stan, Aplikacje → Start Windows. Sprawdzone na żywo na PC (czytają poprawnie); Wi-Fi i laptop nie sprawdzone na sprzęcie.
- 22.12.2026 (po 0.8.11): kolejne tweaki: prywatność `edge_extras_off` (polityki Edge: zakupy, pasek boczny, rekomendacje, raporty personalizacji), `app_tracking_off` (Start_TrackProgs), `language_list_off` (HttpAcceptLanguageOptOut); wygoda `start_more_pins` (Start_Layout, Win11 22621+), `taskbar_never_combine` (TaskbarGlomLevel + MMTaskbarGlomLevel = 2, Win11 22631+). Nowe sprawdzenia: `windows_support_check` (koniec wsparcia wg buildu i wydania: Home/Pro vs Enterprise/Education, LTSC pominięte; Bad → nowy `wu_open`), `secure_boot_check` (Secure Boot z rejestru, UEFI przez kernel32 GetFirmwareType, bo PEFirmwareType nie zawsze istnieje; TPM 2.0 po DeviceID `ACPI\MSFT0101`, bo nazwa jest tłumaczona; przy Legacy BIOS tylko informacja o mbr2gpt, bez Bad), `gpu_driver_age_check` (> 180 dni → `driver_gpu`), `games_hdd_check` (biblioteki Steam; dysk USB często ma MediaType Unspecified, więc liczy się nazwa z „HDD” i złącze USB; → `games_disk`). Na stronach: System → Windows i zabezpieczenia, Sprzęt → Stan. Wszystkie sprawdzone na żywo na PC (u użytkownika D: to Seagate HDD na USB z 18 grami — wykryte).
- 22.12.2026: wynik skryptu dla ludzi zamiast tekstu z konsoli (prośba użytkownika). `scripts::lines` dzieli wynik na `Line::Good / Bad(tekst, naprawa) / Note`; `ui_scripts::friendly_result` rysuje kartę z werdyktem (Wszystko w porządku / Do poprawy: N / Sprawdzone / Gotowe / Nie udało się), każdy punkt z ikoną, przy problemie przycisk Napraw → `open_fix`. Surowy tekst pod zwiniętym „Szczegóły techniczne”, a skrypt pod „Pokaż skrypt”, gdy jest już wynik (Cofnij zmianę zostaje widoczne). `sc.result` trzyma teraz surowy tekst. Test `results_read_line_by_line`. Kliknięcie Napraw w nowej karcie nie sprawdzone myszką (ta sama ścieżka co w karcie kontroli).
- 22.12.2026 (po 0.8.12): **cotygodniowa kontrola** — ustawienie `auto_checkup` (domyślnie włączone, Aktualizacje → Instalacja i skróty). `weekly_checkup` w `update()` (działa też w zasobniku): 3 min po starcie, raz na sesję, gdy najnowszy wynik sprawdzenia ma ponad 7 dni (`weekly_due`), nie w trakcie gry (wpis `games::SESSION` w state → próba za 10 min). Uruchamia szybkie sprawdzenia po cichu; o problemach mówi powiadomieniem, a w zasobniku dymkiem Windows (`Tray::balloon`, NIF_INFO; kliknięcie = NIN_BALLOONUSERCLICK → Open, strona Zalecenia). Sprawdzone na żywo na czystych danych testowych: ruszyła po 180 s, 30 s, „Do naprawy: 2”. Dymek w zasobniku nie sprawdzony (okno testowe nie było schowane). Nowe sprawdzenia: `cpu_microcode_check` (Intel 13./14. gen. stacjonarne, mikrokod z `Update Revision` [bajty 4–7] < 0x12B → `maker_open`; mobilne H/HX/U/P pominięte; do tego wiek BIOS-u > 3 lata jako informacja; ścieżka Intela sprawdzona na symulowanych danych), `antivirus_count_check` (SecurityCenter2, >1 aktywny → `apps_remove_open`, 0 → `protection_on`). Tweaki: `auto_hdr_on` (flaga AutoHDREnable, Win11, test), `lockscreen_notifications_off`. Ikony 🩺 🧬 🦠 🪟 nie istnieją w czcionce — używać tylko ikon już widocznych w UI.
- 21.12.2026: wynik z laptopa (GTX 1660 Ti 6 GB, i7 9. gen 6/12, 32 GB RAM, NEXUS 0.8.7/0.8.8, CS2 na dedykowanych ustawieniach, po jednym przebiegu): przed 16:9 AVG 101,5 / 1% low 59,0; po 16:9 AVG 136,9 / 1% low 69,6 (+35% / +18%); po 4:3 AVG 143,3 / 1% low 65,6. Nie wiadomo, która zmiana dała ile (OC karty, tweaki, zasilanie). Na stronę tylko z dopiskiem „jeden komputer, jeden pomiar”.
- 24.12.2026 (po 1.0, niewydane): **log z szukania ustawień karty** (`src/gpulog.rs`, format: `docs/LOG-KARTY.md`), przycisk „Zapisz log szukania” na stronie Podkręcanie karty. Jeden wiersz CSV na sekundę obciążenia, bez danych osobowych; ma pozwolić zewnętrznym narzędziom porównywać profile, więc nie zmieniać nazw kolumn. Nowy odczyt napięcia (`States::volts`, nieopisana funkcja NVAPI 0x465F9BCF, tylko odczyt), widoczny też w trakcie szukania. Sprawdzone na RTX 5060 Ti: napięcie i trzy krótkie obciążenia (test `log_here`, nic nie zmienia w karcie), okno zapisu (hook `gaming:log`). Pełne szukania na RTX 5060 Ti (24.12.2026, uruchomił właściciel, bez błędów, pierwsze z poprawką `even`): ciszej = zegar do 2670, rdzeń +255: 155 → 103 W, 66 → 54°C, 1,060 → 0,908 V, szybkość −4,7%; więcej FPS = rdzeń +255, pamięć +1250: 153 → 168 W, 63 → 68°C, szybkość +8,7%, pamięć około +7%. Pierwsze logi miały pomiar z limitem opisany jako `factory`; poprawione, pilnuje tego test `every_load_is_shown_with_its_settings`. Do szukania doszedł pomiar lekkiej sceny na ustawieniach fabrycznych (8 s), tylko dla logu; tej zmiany nie było jeszcze na prawdziwej karcie. Log przetrwa zawieszenie komputera (`gpulog::Live` dopisuje i zrzuca na dysk co sekundę, `gpulog::mend` domyka przy starcie). Sprawdzone na karcie przez zabicie procesu w połowie obciążenia: brakowało mniej niż sekundy. Prawdziwego zawieszenia Windows nie sprawdzono. Po uwagach autora zewnętrznego analizatora doszły kolumny `steady`, zegar i temperatura pamięci, `pstate`, wentylator, `limits`, `fps_1pct_low`, `score_median`, fabryczny pomiar pamięci przy „Więcej FPS” i lekka scena zawsze co najmniej 8 s. Do sprawdzenia: w szukaniu „ciszej” FPS spadał o około 1% razem z napięciem (0,98 → 0,89 V), choć `score` i zegar stały. Sprawdzone 24.12 na RTX 5060 Ti: +60 i +255 pod limitem 2670 MHz mierzone na zmianę po 5 razy. +255 daje za każdym razem mniej klatek (średnio 0,7% w pełnej i 0,8% w lekkiej scenie), a `score` prawie się nie różni (0,1% i 0,0%). Efekt jest więc prawdziwy, a nie z czasu czy innego programu; przyczyna (clock stretching albo wolniejsze inne części układu przy niższym napięciu) nieznana. `score_median` tego nie pokazuje, sam skacze o 1,5%. Oba pełne szukania z nową wersją przeszły bez błędów i dały te same ustawienia co wcześniej (ciszej: +255, 155 → 104 W, −4,7%; więcej FPS: 220 W, +255/+1250, 153 → 168 W, +8,8%). Pomysł: ocena szukania mogłaby brać też średni `fps`. 26.12.2026: kolumna `limits` pokazywała zawsze `voltage`, bo sterownik zgłasza bit 0x400 bez przerwy (także w spoczynku, tak samo `nvidia-smi` i NVAPI); teraz `idle` i `clock_setting` liczy NEXUS z obciążenia i zegara, a powody sterownika mają pierwszeństwo. Doszła rozgrzewka (`Stage::Warmup`, w logu `warmup`, 2–4 × 20 s) przed pomiarem fabrycznym. Oba szukania mierzą teraz pamięć na początku i na końcu, a `errors`/`slower` ma tylko to obciążenie, które zawiodło. Okno „Przeanalizuj różne profile” jest gotowe, ale ukryte: pojawi się, gdy stała `ANALYSER` w `src/ui_gaming.rs` dostanie adresy (polski i angielski); podgląd `NEXUS_TEST_PAGE=gaming:analyse`. Przed włączeniem dopisać link w `PRIVACY.md`. Sprawdzone na karcie: rozgrzewka i pomiar fabryczny; pełnego szukania po tych zmianach jeszcze nie było. Pomysły: profil pośredni (fabryczny zegar przy niższym napięciu), lekkie podkręcenie pamięci w „ciszej”, drugi test stabilności w DirectX 12 (obecny jest w DX11 i na RTX 5060 Ti bierze najwyżej 169 W).
- 23.12.2026 (po 0.9.0, wydane w 1.0): automatyczny undervolting sprawdza też wydajność, bo sam brak błędów nie pokazuje clock stretchingu ani pamięci, która powtarza transfery. `gputune::search`: `lost` (ponad 2% mniej pracy na MHz niż fabrycznie albo wolniejsza lekka scena) i `no_gain` (pamięć musi być szybsza o 0,5%), podejrzany krok mierzony drugi raz, wynik kroku to `Outcome`. Żeby wyniki dało się porównywać, wszystkie kroki mają to samo obciążenie (`stress::Config::burn` z pierwszego pomiaru): wahania na RTX 5060 Ti spadły z 3,5% do 0,3%. Liczenie z zewnątrz i tak zawodziło, gdy karty używały tapeta, pulpit 240 Hz i okno NEXUSA: dwa szukania z rzędu dały pamięć +1250 i 0. Dlatego czas mierzy karta (`Config::timed`, `Shared::quickest`, znaczniki czasu D3D11, szybsza ćwiartka): pamięć waha się o 0,07%. Przebieg ostatniego szukania: `gpu-search.txt` w danych aplikacji. Pomiar bez zmian w karcie: test `speed_wavers`. Mikroprzycięć w grach to nie wykrywa. Na żywo na RTX 5060 Ti: dwa szukania starym pomiarem, jedno nowym (rdzeń +255, pamięć +1250, 220 W, obliczenia +9%, lekka scena +8%, bez błędów). Krok pamięci +500 dał tam tylko 0,2–0,6%, a +1000 i +1500 po 4% i 6%, więc jeden krok bez zysku (`even`) jest pomijany i nie kończy szukania. Szukania z tą zmianą jeszcze nie było na prawdziwej karcie.
- 23.12.2026: wydanie **1.0 Release**. `version_label` i `release.yml` dodają „Release” od wersji 1.0, wcześniejsze mają „BETA”. W `Cargo.toml` i w tagu nadal same liczby.
- 23.12.2026 (wydane w 1.0): motywy i plik konfiguracji, opis: `docs/KONFIGURACJA.md`. Osiem motywów, osobny kolor przycisków, wyłącznik poświaty pod myszką i ruchu tła, wybór przy pierwszym uruchomieniu. Plik `.nexus` przenosi ustawienia bez konta i anonimowo. Sprawdzone w oknie testowym: podgląd, wczytanie i cofnięcie wyglądu oraz ustawień programu. Tweaki, DNS i siedem zmian z Biblioteki wczytuje i cofa naprawdę test `a_file_is_loaded_and_taken_back_for_real` na serwerze GitHuba, przed każdym wydaniem. Niesprawdzone na żywo z pliku: pamięć shaderów, sterowanie wentylatorami i karta (serwer nie ma karty NVIDIA). Ten sam test puszczony raz ręcznie na Windows 11 (26200, serwer ARM, program x64): wszystko weszło i wróciło oprócz `widgets_off`, bo ta wersja Windows nie pozwala programom zapisać `Dsh\AllowNewsAndInterests`; blokady nie obchodzimy. Test wykrył też, że „Wyłącz SMB 1” zapisywało cofanie nawet przy wyłączonym SMB 1, więc cofnięcie mogło je włączyć. Teraz pamięta, które części działały.
- 23.12.2026 (wydane w 1.0): komunikat zamiast cichego wyjścia, gdy brakuje sterownika karty lub karta nie ma OpenGL 2.0 (`window_failed` w `src/main.rs`, podgląd: `NEXUS_TEST_NO_WINDOW=1`), jaśniejszy opis FPS w overlayu, obrazek podglądu linku i skromniejszy opis na stronie. Na Radeonach nie działa undervolting i dane karty w monitorze na żywo; test stabilności karty i jej pamięci przeszedł krótko (12 s) na Radeonie wbudowanym w Ryzena, bez odczytu mocy, zegara i obciążenia; na osobnej karcie AMD niesprawdzony.
- 22.12.2026: wydanie **0.9 BETA**. W `Cargo.toml` i w tagu zostają same liczby (0.9.0), bo aktualizacje porównują tylko je; napis „0.9 BETA” robi `version_label` w `main.rs`, a nazwę wydania `release.yml` (wszystko przed 1.0 = BETA). Przy 1.0 usunąć „BETA” z `installer/nexus-setup.iss`.
- 22.12.2026 (po 0.8.14): **kompaktowanie RAM** na prośbę właściciela, takie jak w MSI Center (jego moduł `CC_Engine_x64.exe` używa `EmptyWorkingSet`; sprawdzone po nazwach funkcji). `src/memory.rs` + `src/ui_memory.rs`, karta na stronach Czyszczenie i Monitor. Tylko na kliknięcie, nigdy w tle; pomija antycheaty i gry z folderów sklepów; bez uprawnień administratora (część procesów systemu odmawia). Czeka, aż liczba przestanie spadać. Pomiar tutaj: 12,6 → 7,5 GB po 10 s, 8,4 GB po minucie. Nie obiecywać FPS. Ze strony zniknęło „nie stosuje czyścicieli RAM”. Hook: `memory`, `memory:run`.
- 22.12.2026 (po 0.8.13): **zgłoszenia od użytkowników** — `src/feedback.rs` + `src/ui_feedback.rs`. Okno „Napisz do nas” (przycisk na dole menu, „Zgłoś” przy błędach w Dzienniku, pasek po awarii NEXUS) wypełnia formularz GitHub z `.github/ISSUE_TEMPLATE/` (blad/pomysl/opinia, pola `opis` i `dane`) i otwiera go w przeglądarce. **NEXUS sam nic nie wysyła**, żadnych tokenów w programie. Kod błędu `NX-XXXX` = skrót treści bez liczb i ścieżek, ten sam na każdym PC. `clean()` ukrywa nazwę konta, komputera i adresy. Adres ma limit 2000 znaków, dłuższa treść idzie do schowka. Awaria w głównym wątku zapisuje `last-crash.txt`. Hooki: `feedback`, `feedback:log|error|panic`. Zbieranie: GitHub → Issues, etykiety bug / enhancement / feedback.
- 21.12.2026: SignPath Foundation odmówiła darmowego podpisu (projekt za mało znany: gwiazdki, wzmianki, historia). Można zgłosić się ponownie, gdy NEXUS zyska rozgłos.
- 22.12.2026: **projekt jest non-profit** (decyzja właściciela): żadnych wpłat, reklam ani płatnej wersji. Ze strony usunięta sekcja „Wesprzyj” z listą `DONATE`; zamiast niej „Pomóż” (`#pomoz`): gwiazdka, zgłoszenie błędu, polecenie znajomym. Nie dodawać z powrotem przycisków wpłat bez prośby właściciela.
- Strona pobierania: `site/` (statyczna, PL/EN, zrzuty z prawdziwej aplikacji, wersja z API GitHuba, przycisk prowadzi do `releases/latest/download/NEXUS-Optimizer-Setup.exe`). Publikuje ją `.github/workflows/pages.yml` na GitHub Pages; właściciel repozytorium musi raz włączyć Pages (Settings → Pages → Source: GitHub Actions). Na stronie nie obiecywać, że wszystko da się cofnąć: czyszczenia plików się nie cofa.
- Fałszywe alarmy Defendera: z kodu usunięte zachowania podobne do wirusa, plan podpisu i tekst zgłoszenia w `docs/PODPIS-I-ANTYWIRUSY.md`. Wydane w v0.8.1. Nie dodawać z powrotem `Bypass`, skryptów podmieniających pliki ani programów pakowanych w EXE.
- Pomysły na kolejne funkcje po researchu (wentylatory, undervolting, tweaki, czego nie robić): `docs/POMYSLY.md`. Wydane w v0.8.0. Z listy zrobione: plan zasilania, FPS, karta, profile gier, NVIDIA, 27 przełączników, awarie, CS2 (`docs/GAMING.md`). Dodane też: wentylatory karty, większe sprzątanie (`big_clean`), czas startu Windows, zużycie SSD, bateria. Płyta główna: odczyt obrotów i temperatury procesora działa (`src/board.rs`), sterowanie jeszcze nie. Próba 20.12.2026 na Gigabyte B850 AORUS ELITE WIFI7 ICE: złącze 6 ustawione na 60% przez 8 s nie zmieniło obrotów (485), inne wentylatory bez zmian, oddanie BIOS-owi zadziałało. Możliwe, że wisi na nim hub Lian Li albo płyta nadpisuje wartość. Złącze 3 na 60% przez 8 s: układ przyjął wartość, ale obroty (504, chwilowo 587, potem 537) zachowały się tak samo jak bez ustawiania, a po oddaniu BIOS-owi na moment spadły do 262. Wniosek: na tej płycie sterowanie przez LibreHardwareMonitor 0.9.6 nie działa, zostaje sam odczyt. Nie włączać sterowania płytą bez sprawdzenia reakcji wentylatora. Ustawianie obrotów na prawdziwej karcie niesprawdzone (tylko odczyt i oddanie sterownikowi). Pełne szukanie ustawień karty, zapis do CS2 i zapis ustawień NVIDIA nie były uruchomione na prawdziwym komputerze, tylko w testach.
- Testy sprzętu w stylu OCCT (`src/stress/`, `src/ui_stress.rs`, opis: `docs/TESTY-SPRZETU.md`), wydane w v0.8.0. Zastąpiły stary mikrotest CPU. Temperatura procesora tylko przez HWiNFO/Core Temp (niesprawdzone na żywo), bo bez sterownika w jądrze Windows jej nie podaje.
- Języki (`src/lang.rs`, `assets/lang/`, opis: `docs/JEZYKI.md`), wydane w v0.7.0: pełny angielski, niemiecki i hiszpański, wybór w instalatorze. Każdy nowy tekst wymaga wiersza w `assets/lang`. Instalator z wyborem języka niesprawdzony lokalnie (brak Inno Setup), zbuduje go CI. Niemiecki i hiszpański warto dać do przeczytania komuś, kto zna język.
- Skrypty do wszystkiego (`assets/library.ps1`, `src/scripts.rs`, `src/ui_scripts.rs`, opis: `docs/SKRYPTY.md`), wydane w v0.7.0. Nie ma już pozycji z samą instrukcją. Sprawdzenia same oceniają wynik, a kontrola pokazuje tylko problemy z przyciskiem „Napraw” i po naprawie sprawdza ponownie. Data, wynik i czas trwania ostatniego uruchomienia są w `script-runs.json` w danych użytkownika. Naprawione stare diagnostyki: utrata pakietów (błąd składni), użycie GPU, rdzenie, urządzenie do rozmów. Niesprawdzone na żywo: skrypty zmieniające ustawienia i wymagające administratora.
- Game Ping Test (`src/gameping.rs`, lista: `assets/game_servers.json`, opis: `docs/TEST-LACZA.md`), wydany w v0.6.0. Zastąpił FACEIT Ping Test z tego samego dnia (`src/faceit.rs` i `faceit_regions.json` już nie istnieją). CS2 i Fortnite mierzą adresy wydawców, reszta inne serwery w tych samych miastach. Niesprawdzone na żywo: klikanie przycisków i metoda HTTP z prawdziwym serwerem.
- Wydanie v0.5.1: biblioteka Visual C++ wbudowana w EXE (`.cargo/config.toml`), bo na czystym Windowsie brak `VCRUNTIME140.dll`. CI odrzuca EXE z taką zależnością.
- Wydanie v0.5.0. Zapis i cofanie przez okno UAC sprawdzone na żywo.
- Niesprawdzone na żywo: zmiana DNS, wyciszanie powiadomień w grze i samo czyszczenie cache (logika sprawdzona w testach).

### 19.12.2026 — Claude (Opus 5.5), sesja UI
- Nowy moduł `src/ui.rs`; `main.rs` ograniczony do logiki (usunięty stary `impl eframe::App`).
- Nawigacja po lewej (16 stron / 5 grup), Pulpit, Smart Scan (System → Sprzęt → Sterowniki), strona Zalecenia z przełącznikami i wysuwanym paskiem „Przejrzyj i zastosuj”.
- Dziennik zdarzeń, powiadomienia, zadania w tle (stosowanie zmian i konserwacja bez zamrażania okna).
- Wygląd Liquid Glass w stylu Apple (3 iteracje — pierwsza wyglądała „jak z 2014”, przebudowana: szkło próbkujące tapetę, refleks krawędzi, płaskie przyciski, duża typografia).
- Płynny wykres 60 s (bez skoków co sekundę), widżety CPU/RAM/GPU, „wyspa” statusu u góry.
- Poświata za kursorem i bloom przycisków (zmniejszone ~2,5× na prośbę użytkownika), płynniejsze przewijanie.
- Zasięg poświaty skaluje się z rozmiarem okna i panelu (wcześniej w małym oknie zalewała prawie całą aplikację).
- Naprawiony Performance Overlay (zamrażał aplikację, ✕ nie działał) — szczegóły w sekcji 5.
- Overlay przerobiony na przezroczyste szkło z refleksami (bez rozmycia) + suwak przezroczystości w Monitorze na żywo.
- Prawdziwy Liquid Glass na GPU w overlayu: przechwytywanie obrazu pod spodem + załamanie i dyspersja na siatce UV (`src/glass.rs`).
  Mniej „dymu” i jaśniejszych ramek; cienie pod tekstem zamiast przyciemniania całego szkła.
- ✅ Instalator `NEXUS-Optimizer-Setup.exe` (Inno Setup, `installer/nexus-setup.iss`): bez admina, do
  `%LOCALAPPDATA%\Programs\NEXUS Optimizer` (to samo miejsce co instalacja z aplikacji i aktualizator), skrót na pulpicie
  i w menu Start, opcjonalny autostart, wpis w „Aplikacje” z deinstalatorem (usuwa też autostart). Budowany w GitHub
  Actions i dołączany do każdego wydania; w README wielki przycisk „POBIERZ” z linkiem `releases/latest/download/...`
  (zawsze najnowsza wersja). SHA256SUMS zawiera teraz oba pliki (aktualizator czyta tylko linię `nexus-optimizer.exe`).
  ⚠️ Brak podpisu cyfrowego → SmartScreen pokazuje ostrzeżenie (instrukcja w README). Wydanie v0.4.0.
- Szkło widoczne w OBS/Discordzie (Magnification API), ikona w EXE, instalacja/skróty/autostart, zasobnik ze szklanym mini
  monitorem, jedna instancja, opcjonalne automatyczne aktualizacje, zapamiętywanie ustawień overlaya — szczegóły w sekcji 7.
- Okno startuje w rozmiarze 1280×820, minimum 1000×660. Logika zmian, kopie i potwierdzenia bez zmian.
- Zostaje: patrz sekcja 10.

## LINKI

- Repozytorium: https://github.com/NEXUS-OPTIMIZER/NEXUS-OPTIMIZER
- Wydanie v0.3.38: https://github.com/NEXUS-OPTIMIZER/NEXUS-OPTIMIZER/releases/tag/v0.3.38
- Pull Request PresentMon: https://github.com/NEXUS-OPTIMIZER/NEXUS-OPTIMIZER/pull/1
- Workflow PresentMon: https://github.com/NEXUS-OPTIMIZER/NEXUS-OPTIMIZER/actions/runs/50511560881

**Cel projektu:** stworzyć kompletny, bezpieczny i maksymalnie zautomatyzowany optimizer Windows, który diagnozuje komputer,
dobiera optymalizacje do sprzętu, wykonuje zatwierdzone zmiany, weryfikuje ich skuteczność i potrafi przywrócić poprzednie ustawienia.

- ✅ (19.12.2026) Ręczne zalecenia są klikalne: `quick_target` w `ui.rs` dobiera miejsce w Windows (ms-settings, Menedżer urządzeń, Zabezpieczenia, Menedżer zadań…) po słowach kluczowych, a okno „Przejść do ustawień?” pyta przed otwarciem. Niczego nie zmienia. 🔵 To samo dla ręcznych pozycji Biblioteki.

- 🔵 POMYSŁ (19.12.2026) „Tryb gry bez pobierań w tle” — BEZ wyłączania Windows Update (zasada bezpieczeństwa). Bezpieczny wariant: na czas gry (wykryty proces gry lub przycisk) ustawić Godziny aktywne (HKLM ActiveHoursStart/End, admin) obejmujące bieżącą porę, limit przepustowości Optymalizacji dostarczania (DeliveryOptimization DownloadMode=0 / pasmo w tle np. 5%), opcjonalnie oznaczyć sieć jako taryfową (Windows wtedy nie pobiera większości aktualizacji) — każda zmiana z kopią i AUTOMATYCZNYM przywróceniem po zamknięciu gry; plus przycisk „Wstrzymaj aktualizacje na 1 tydzień” = oficjalna funkcja Windows (ms-settings:windowsupdate). Nie blokować usług wuauserv/BITS.
