# Testy sprzętu

Strona „Testy sprzętu” ma dwie części: test stabilności i benchmark.

## Test stabilności

| Test | Co robi | Skąd wie o błędzie |
|---|---|---|
| Procesor | Obraca pary liczb na każdym wątku (SSE2, AVX2 lub AVX-512) | Suma kontrolna rundy jest stałą w kodzie. Taki sam wynik daje każdy sprawny procesor |
| Pamięć RAM | Zapisuje wolną pamięć sześcioma wzorami | Odczyt musi być identyczny |
| Karta graficzna | Rysuje cztery sceny 3D i długie obliczenia | Shader porównuje każdy piksel z pierwszym rysowaniem, bit po bicie |
| Karta w DirectX 12 | Rysuje, liczy i przenosi pamięć trzema kolejkami naraz. Co 5 s: 3 s mocno, 1,6 s lekko, 0,4 s przerwy | Każdy piksel i każdy blok pamięci musi być identyczny |
| Pamięć karty | Zapisuje wolną pamięć karty tymi samymi wzorami | Odczyt musi być identyczny |
| Zasilacz | Procesor i karta naraz | Jak wyżej, a restart komputera jest zgłaszany po ponownym starcie |

Tryby procesora: najwięcej ciepła (dane w L1), z pamięcią (16 MB na wątek), zmienne (skoki obciążenia) i po rdzeniu (20 s na rdzeń).

Po teście NEXUS czyta też dziennik Windows: błędy sprzętu (WHEA) i restarty sterownika karty.

## Zabezpieczenia

- Test kończy się przy wybranej temperaturze karty (80, 85 lub 90°C). Procesor chroni się sam.
- Część RAM i pamięci karty zostaje wolna dla Windows.
- Gdy w trakcie testu inny program zajmie pamięć karty (np. gra albo stream), szybkość spada niemal do zera i nic nie jest naprawdę sprawdzane. NEXUS zauważa to po 1–2 sekundach i testuje dalej o połowę mniej pamięci, a gdy nie ma miejsca nawet na 512 MB, kończy test i prosi o zamknięcie programów.
- Praca idzie do karty w kawałkach po około 6 ms i z najniższym priorytetem, więc okno pozostaje płynne.
- Plik `stress-running.json` oznacza trwający test. Jeśli komputer się zrestartuje, NEXUS zgłosi to przy starcie.

## Ograniczenia

- Pamięci zajętej przez Windows i programy nie da się sprawdzić z poziomu Windows. Do pełnego testu służy MemTest86.
- Windows nie podaje temperatury procesora zwykłym programom. NEXUS czyta ją przez PawnIO (Gaming → Wentylatory → Czytaj czujniki), a gdy to wyłączone, z HWiNFO (z włączoną pamięcią współdzieloną) albo Core Temp.
- Pobór prądu i taktowanie karty są dostępne tylko dla NVIDII, temperatura dla każdej karty z aktualnym sterownikiem.

## Benchmark

Około 30 sekund: procesor (sortowanie i obliczenia), RAM (odczyt, zapis, kopiowanie, opóźnienie) i karta (obliczenia, scena 3D, kopiowanie pamięci). Wyniki są porównywane tylko z poprzednim pomiarem na tym samym sprzęcie. Nie są to punkty z innych programów.

## Dla programistów

- `NEXUS_TEST_FAULT=cpu|ram|gpu|vram|gpu12|vram12` psuje jeden wynik, żeby sprawdzić wykrywanie.
- `NEXUS_TEST_PAGE=stress:cpu NEXUS_SECONDS=10` uruchamia test od razu po starcie.
- `cargo test --release -- --ignored --nocapture short_real_run` przechodzi przez wszystkie testy i benchmark na prawdziwym sprzęcie. `NEXUS_ONLY=0Dx12 NEXUS_SECONDS=30 NEXUS_ALL=1` puszcza jeden test i pokazuje każdą sekundę.
- Historia: `%APPDATA%\NEXUS-OPTIMIZER\hardware-tests.json`.
