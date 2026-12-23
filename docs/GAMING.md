# Gaming: FPS, karta graficzna, profile gier, CS2

## Pomocnik administratora (`src/agent.rs`)

Licznik FPS i ustawianie karty wymagają uprawnień administratora. NEXUS uruchamia wtedy własny EXE z `--nexus-agent` i rozmawia z nim przez dwa potoki. Obie strony sprawdzają, kto jest po drugiej stronie. Pomocnik przyjmuje tylko zadania z `Ask` i sam sprawdza zakresy. Kończy się razem z NEXUSEM.

## Licznik FPS (`src/etw.rs`, `src/fps.rs`)

- Czyta czasy wyświetlenia klatek, które zapisuje Windows (ETW: DXGI, D3D9, a dla Vulkana i OpenGL jądro grafiki). Do gry nic nie jest ładowane.
- 1% low to średnia z 1% najwolniejszych klatek.
- Pomiar: 10 s rozgrzewki i 60 s zapisu, tylko gdy gra jest na pierwszym planie. Różnica poniżej 4% jest uznawana za zwykłe wahania.
- Z generowaniem klatek licznik może pokazywać klatki wyświetlone, nie policzone przez grę.

## Karta NVIDIA (`src/gputune.rs`)

- NVML: limit mocy, przesunięcie rdzenia i pamięci, najwyższy zegar. Po restarcie wszystko znika.
- „Ciszej i chłodniej”: zegar ograniczony do 96% zwykłego i coraz większe przesunięcie rdzenia, czyli niższe napięcie przy tym samym zegarze.
- „Więcej FPS”: najwyższy limit mocy, przesunięcie rdzenia, potem pamięci.
- Kroki co 30 MHz, po każdym test z wykrywaniem błędów. Wynik to ostatni dobry krok minus 45 MHz i 3 minuty testu końcowego. Granica własna: +300 MHz.
- Sam brak błędów nie wystarcza. Krok odpada też, gdy karta robi mniej, niż wynika z zegara (clock stretching: ponad 2% mniej obliczeń na MHz niż fabrycznie albo wolniejsza lekka scena), gdy pamięć nie jest szybsza o co najmniej 0,5% od poprzedniego kroku (sama powtarza transfery; jeden krok bez zmiany szybkości jest pomijany i nie kończy szukania) albo gdy przez pamięć rdzeń liczy ponad 2% wolniej. Szybkość mierzy sama karta (znaczniki czasu Direct3D, liczy się szybsza ćwiartka krótkich kawałków), więc tapeta czy pulpit w tle jej nie zaniżają, a podejrzany wynik i tak mierzymy drugi raz. Wszystkie pomiary ostatniego szukania są w `gpu-search.txt` w folderze danych. Mikroprzycięć w grach to nie wykrywa, do tego jest licznik z 1% low.
- Próbowany krok jest zapisywany na dysku. Jeśli komputer się zawiesi, następne szukanie zatrzyma się niżej.
- Gdy NEXUS zniknie w trakcie, pomocnik przywraca poprzednie wartości.
- Używana jest pierwsza karta NVIDIA. AMD i Intel nie są obsługiwane.
- Karty przyjmują różne rzeczy. NEXUS ustawia tylko to, co się różni od obecnego stanu, i pomija to, czego karta nie ma: limit mocy (częste w laptopach) albo blokadę zegara (starsze karty, wtedy „Ciszej” obniża limit mocy do 85%). Zegary ustawia po kolei trzema sposobami (nowa funkcja NVML, starsza NVML, NVAPI), aż karta naprawdę pokaże nową wartość. Pamięć idzie przed rdzeniem, bo na GTX 16 jej zmiana może skasować ustawienie rdzenia.
- „Kopiuj raport o karcie” daje tekst z zakresami i kodami odpowiedzi sterownika. Kod 0 to zgoda, 3 brak obsługi, 13 brak funkcji w sterowniku. „way 0/1/2” to te trzy sposoby, „ok” znaczy, że karta pokazała wartość, a „shows X”, że przyjęła ją tylko pozornie. Raport na chwilę ustawia wartości trochę niższe od obecnych i przywraca poprzednie.

## Wentylatory karty (`src/fans.rs`)

- Krzywa z pięciu punktów. Pomocnik co sekundę czyta temperaturę i ustawia obroty przez NVML.
- Przyspiesza od razu, zwalnia dopiero po ochłodzeniu o 3°C.
- Od 85°C zawsze 100%. Bez odczytu temperatury, po trzech błędach lub po zamknięciu NEXUSA wentylatory przejmuje sterownik.
- NEXUS co 15 s sprawdza, czy pomocnik działa. Przy następnym starcie oddaje wentylatory, jeśli zostały w trybie ręcznym.

## Procesor i płyta główna (`src/board.rs`, `sensors/`)

- Tylko odczyt: temperatura procesora i obroty wentylatorów płyty. Obrotami dalej steruje BIOS.
- `sensors/Sensors.cs` to mały program z biblioteką LibreHardwareMonitor. `build.rs` kompiluje go kompilatorem C# z Windows do `nexus-sensors.exe`.
- Potrzebny jest sterownik PawnIO, który instaluje użytkownik. Starsze niż 2.2 blokuje FACEIT.
- Instalator kładzie go obok NEXUSA, a wersja przenośna pobiera go z tego samego wydania. Używany jest tylko plik ze zgodną sumą kontrolną.
- Pomocnik trzyma kopię w `Program Files\NEXUS Sensors`, bo tam zwykły program jej nie podmieni. Ten folder zostaje po odinstalowaniu i można go usunąć.
- Gdy inny program czyta ten sam czujnik przy starcie, biblioteka pomija procesor. Czytnik zauważa to i zaczyna od nowa.
- Wentylatory podłączone do hubów USB (np. Lian Li) nie są widoczne.
- Temperatura trafia też do overlaya i testów sprzętu.
- Sprawdzone na Gigabyte B850 AORUS ELITE WIFI7 ICE (IT8696E).
- Próba sterowania na tej płycie (złącza 3 i 6, po 8 s na 60%) nie zmieniła wyraźnie obrotów, dlatego zostaje sam odczyt.

## Profile gier (`src/games.rs`, `src/power.rs`)

- Plan zasilania na czas gry. Poprzedni jest zapisany, więc wraca także po awarii.
- Przytrzymanie programów w tle (EcoQoS, w Menedżerze zadań „Tryb wydajności”).
- Ustawienia sterownika NVIDIA dla jednej gry (`src/nvidia.rs`). Wartości sprzed pierwszej zmiany są w `nvidia-originals.json`.

## Plan zasilania

„Wysoka wydajność” jest proponowana tylko starszym procesorom w komputerach stacjonarnych. Ryzeny X3D z dwoma układami (7900X3D, 7950X3D, 9900X3D, 9950X3D) dostają propozycję planu Zrównoważonego.

## CS2 (`src/cs2.rs`, `assets/cs2_players.json`)

- Dziesięciu graczy z HLTV Top 10 za 2025. Wartości z prosettings.net, data jest przy każdym graczu. Trzeba je co jakiś czas odświeżyć.
- Celownik używa nowych nazw ustawień po aktualizacji CS2 z września 2026.
- Zmieniane są pliki ostatnio używanego konta. Poprzednie wartości są w `cs2-originals.json`, a kopia do konsoli w `game/csgo/cfg/nexus.cfg`.
- Czułość jest przeliczana na DPI użytkownika.

## Testy

- `nexus-optimizer --agent-test`: pomocnik, klatki programów i zapis na kartę tych samych wartości, które już ma.
- `NEXUS_TEST_PAGE=gaming[:fps|:card|:cs2|:profile|:search]`. `search` mierzy kartę na fabrycznych zegarach i przerywa przed ich podniesieniem.
- `cargo test -- --ignored --nocapture driver_takes`: ustawienia NVIDIA tylko w pamięci, bez zapisu.
