# Gaming: FPS, karta graficzna, profile gier, CS2

## Pomocnik administratora (`src/agent.rs`)

Licznik FPS i ustawianie karty wymagają uprawnień administratora. NEXUS uruchamia wtedy własny EXE z `--nexus-agent` i rozmawia z nim przez dwa potoki. Obie strony sprawdzają, kto jest po drugiej stronie. Pomocnik przyjmuje tylko zadania z `Ask` i sam sprawdza zakresy. Kończy się razem z NEXUSEM.

## Licznik FPS (`src/etw.rs`, `src/fps.rs`)

- Czyta czasy wyświetlenia klatek, które zapisuje Windows (ETW: DXGI, D3D9, a dla Vulkana i OpenGL jądro grafiki). Do gry nic nie jest ładowane.
- 1% low to średnia z 1% najwolniejszych klatek.
- Pomiar: 10 s rozgrzewki i 60 s zapisu, tylko gdy gra jest na pierwszym planie. Różnica poniżej 4% jest uznawana za zwykłe wahania.
- Z generowaniem klatek licznik może pokazywać klatki wyświetlone, nie policzone przez grę.
- Czasy wszystkich klatek z 20 ostatnich pomiarów leżą w `%APPDATA%\NEXUS-OPTIMIZER\fps-frames`. „Wyczyść historię” usuwa też je.
- „Zapisz klatki” tworzy CSV w układzie PresentMon i OCAT. CapFrameX czyta taki układ (sprawdzone w jego kodzie źródłowym: `FileRecordInfo.StandardIsValid` i `RecordManager`, nie w samym programie). Gdy na komputerze jest folder `Dokumenty\CapFrameX\Captures`, okno zapisu otwiera się w nim. W pliku są też nazwy procesora, karty i wersja Windows. Kolumna o wyświetleniu na ekranie jest pusta, bo NEXUS mierzy tylko moment oddania klatki przez grę.

### Nagrania z OBS (`src/obs.rs`)

- Czyta najnowsze dzienniki z `%APPDATA%\obs-studio\logs` i pokazuje pięć ostatnich nagrań i transmisji. Niczego w OBS nie zmienia i niczego z dziennika nie zapisuje.
- Trzy liczniki, które prowadzi sam OBS: `lagged` (karta graficzna nie miała czasu), `skipped` (enkoder nie nadążał), `dropped` (łącze nie nadążało). Progi 1% i 5% są takie jak w oknie statystyk OBS.
- Licznik enkodera jest wspólny dla wszystkiego, co było włączone naraz. Gdy OBS nic nie zgubił, nie wpisuje tej linii wcale.
- Nagrania krótsze niż 10 s są pomijane. Sekcji nie ma, gdy nie ma nagrań.

## Karta NVIDIA (`src/gputune.rs`)

- NVML: limit mocy, przesunięcie rdzenia i pamięci, najwyższy zegar. Po restarcie wszystko znika.
- „Ciszej i chłodniej”: zegar ograniczony do 96% zwykłego i coraz większe przesunięcie rdzenia, czyli niższe napięcie przy tym samym zegarze.
- „Więcej FPS”: najwyższy limit mocy, przesunięcie rdzenia, potem pamięci.
- Szukanie zaczyna od rozgrzewki (40–80 s), a ustawienia fabryczne i wybrane przechodzą te same trzy obciążenia: obliczenia, lekką scenę i pamięć.
- Kroki co 30 MHz, po każdym test z wykrywaniem błędów. Wynik to ostatni dobry krok minus 45 MHz i test końcowy: minuta skaczącego obciążenia w DirectX 12, a potem 3 minuty obliczeń. Błąd w DirectX 12 obniża wynik o kolejny zapas i test idzie od nowa. Granica własna: +300 MHz. Całość trwa około 12 minut.
- Gdy DirectX 12 nie działa na karcie, szukanie obywa się bez niego. Błędy już na ustawieniach fabrycznych kończą szukanie.
- Sam brak błędów nie wystarcza. Krok odpada też, gdy karta robi mniej, niż wynika z zegara (clock stretching: ponad 2% mniej obliczeń na MHz niż fabrycznie albo wolniejsza lekka scena), gdy pamięć nie jest szybsza o co najmniej 0,5% od poprzedniego kroku (sama powtarza transfery; jeden krok bez zmiany szybkości jest pomijany i nie kończy szukania) albo gdy przez pamięć rdzeń liczy ponad 2% wolniej. Szybkość mierzy sama karta (znaczniki czasu Direct3D, liczy się szybsza ćwiartka krótkich kawałków), więc tapeta czy pulpit w tle jej nie zaniżają, a podejrzany wynik i tak mierzymy drugi raz. Wszystkie pomiary ostatniego szukania są w `gpu-search.txt` w folderze danych. Mikroprzycięć w grach to nie wykrywa, do tego jest licznik z 1% low.
- Przycisk „Zapisz log szukania” zapisuje CSV z każdą sekundą: zegar, napięcie, pobór prądu, temperatura i szybkość każdego kroku. Format: `docs/LOG-KARTY.md`.
- Przycisk „Przeanalizuj różne profile” pokazuje, jak porównać takie logi na wykresach, i otwiera stronę TechManiacHD. NEXUS niczego tam nie wysyła, pliki wybiera użytkownik.
- Próbowany krok jest zapisywany na dysku. Jeśli komputer się zawiesi, następne szukanie zatrzyma się niżej.
- Gdy NEXUS zniknie w trakcie, pomocnik przywraca poprzednie wartości.
- Używana jest pierwsza karta NVIDIA. AMD i Intel nie są obsługiwane.
- Karty przyjmują różne rzeczy. NEXUS ustawia tylko to, co się różni od obecnego stanu, i pomija to, czego karta nie ma: limit mocy (częste w laptopach) albo blokadę zegara (starsze karty, wtedy „Ciszej” obniża limit mocy do 85%). Zegary ustawia po kolei trzema sposobami (nowa funkcja NVML, starsza NVML, NVAPI), aż karta naprawdę pokaże nową wartość. Pamięć idzie przed rdzeniem, bo na GTX 16 jej zmiana może skasować ustawienie rdzenia.
- „Obrazek z wynikiem” (`src/share.rs`) rysuje PNG 1600×900: nazwa karty, ustawienia, pobór prądu, temperatura i szybkość przed i po. Jest na nim tylko to, co widać: bez nazwy użytkownika, komputera i daty. Taki sam przycisk ma pomiar FPS przed i po. Przy ustawieniach z cudzego pliku go nie ma.
- „Kopiuj raport o karcie” daje tekst z zakresami i kodami odpowiedzi sterownika. Kod 0 to zgoda, 3 brak obsługi, 13 brak funkcji w sterowniku. „way 0/1/2” to te trzy sposoby, „ok” znaczy, że karta pokazała wartość, a „shows X”, że przyjęła ją tylko pozornie. Raport na chwilę ustawia wartości trochę niższe od obecnych i przywraca poprzednie.

### Włączanie po starcie Windows (`src/startup.rs`)

- Domyślnie wyłączone. Przełącznik pojawia się pod znalezionymi ustawieniami, a dla ustawień z pliku jest zablokowany do czasu własnego szukania.
- Zadanie Harmonogramu „NEXUS Optimizer card settings” startuje 15 s po zalogowaniu i uruchamia kopię NEXUSA z `C:\Program Files\NEXUS Card`. Ten folder może zmieniać tylko administrator, więc żaden program bez uprawnień nie podmieni tego, co zadanie uruchamia. Obok leżą `plan.json` (ustawienia, model karty, identyfikator konta) i `note.json` (wynik ostatniego startu).
- Karta zostaje na fabrycznych, gdy od ostatniego razu w dzienniku Windows przybyło nagłe wyłączenie (Kernel-Power 41) albo restart sterownika karty (Display 4101). NEXUS mówi wtedy dlaczego i czeka na decyzję. Brak prądu i przycisk Reset wyglądają tak samo jak zawieszenie, stąd „Włącz ponownie”.
- Zostaje też na fabrycznych przy innym modelu karty i przy wartościach poza zakresem, który karta podaje.
- Nowe szukanie podmienia ustawienia, a „Przywróć fabryczne” wyłącza też to zadanie. Deinstalator usuwa zadanie i folder; gdyby NEXUS zniknął bez deinstalatora, zadanie usuwa się samo.
- Działa tylko na koncie administratora.

### Skróty (`src/startup.rs`, `src/install.rs`)

- NEXUS pamięta osobno ostatni wynik „Ciszej i chłodniej” i ostatni „Więcej FPS”, więc przełączanie między nimi nie wymaga nowego szukania.
- „Skróty na pulpicie” tworzą do trzech ikon: ciszej, więcej FPS, fabryczne. Ikona uruchamia `nexus-optimizer.exe --card quiet|fast|factory`, a ten włącza zadanie Harmonogramu „NEXUS Optimizer card quiet|fast|factory”. Zgoda administratora jest potrzebna raz, przy włączaniu skrótów. Wynik pokazuje powiadomienie.
- Zadanie działa z tej samej chronionej kopii co włączanie po starcie. Ustawienia są w `presets.json`, wynik ostatniego użycia w `used.json`. Podczas szukania skróty odmawiają.
- Stream Deck: akcja System → Otwórz i wskazanie ikony z pulpitu.
- Nowe szukanie podmienia ustawienia skrótów. Deinstalator usuwa zadania, folder i ikony.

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

## Anticheaty (`src/anticheat.rs`)

Strona „Gry i profile” pokazuje, czy gra wpuści ten komputer i czego brakuje. Tylko odczyt: Secure Boot z rejestru, TPM z `Tbsi_GetDeviceInfo`, VBS i IOMMU z `Win32_DeviceGuard`. Gdy Windows czegoś nie poda, przy grze jest „Nie wiadomo”, a nie „Gotowe”.

| Gra | Wymaga | Tylko część graczy |
|---|---|---|
| FACEIT (CS2) | Windows 11 (od 14.10.2026), Secure Boot, TPM 2.0 | IOMMU i VBS powyżej 3000 Elo, dalej etapami |
| VALORANT, League of Legends | na Windows 11: Secure Boot, TPM 2.0 | IOMMU i VBS, gdy Vanguard o nie poprosi |
| Battlefield 6 | Secure Boot, TPM 2.0 | |
| Black Ops 7, Modern Warfare 4, Warzone | Secure Boot, TPM 2.0 | |
| Fortnite | nic | turnieje: Secure Boot, TPM, IOMMU |

Stan na grudzień 2026, źródła w `docs/POMYSLY.md` [22, 23, 25–30]. Wymagania się zmieniają: przy każdej większej wersji trzeba je sprawdzić i poprawić datę w tekście. EA pisze też, że komputer ma obsługiwać HVCI i VBS, ale nie muszą być włączone. Vanguard może działać tylko podczas gry na Windows 11 25H2, gdy włączone są Secure Boot, TPM 2.0, VBS, integralność pamięci i IOMMU.

## Plan zasilania

„Wysoka wydajność” jest proponowana tylko starszym procesorom w komputerach stacjonarnych. Ryzeny X3D z dwoma układami (7900X3D, 7950X3D, 9900X3D, 9950X3D) dostają propozycję planu Zrównoważonego.

## CS2 (`src/cs2.rs`, `assets/cs2_players.json`)

- Dziesięciu graczy z HLTV Top 10 za 2025. Wartości z prosettings.net, data jest przy każdym graczu. Trzeba je co jakiś czas odświeżyć.
- Celownik używa nowych nazw ustawień po aktualizacji CS2 z września 2026.
- Zmieniane są pliki ostatnio używanego konta. Poprzednie wartości są w `cs2-originals.json`, a kopia do konsoli w `game/csgo/cfg/nexus.cfg`.
- Czułość jest przeliczana na DPI użytkownika.

## Testy

- `nexus-optimizer --agent-test`: pomocnik, klatki programów i zapis na kartę tych samych wartości, które już ma.
- `NEXUS_TEST_PAGE=gaming[:fps|:card|:cs2|:profile|:search|:shortcuts|:obs|:anticheat]`. Trzy ostatnie pokazują przykładowe dane. `search` mierzy kartę na fabrycznych zegarach i przerywa przed ich podniesieniem.
- `cargo test -- --ignored --nocapture driver_takes`: ustawienia NVIDIA tylko w pamięci, bez zapisu.
