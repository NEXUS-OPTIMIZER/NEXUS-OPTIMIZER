# Log z szukania ustawień karty

Po każdym szukaniu (Podkręcanie karty → Szukaj) NEXUS ma gotową tabelę CSV: jeden wiersz na sekundę obciążenia, dla ustawień fabrycznych, każdego kroku i końcowego wyniku. Przycisk **Zapisz log szukania** zapisuje ją w wybranym miejscu. Log powstaje też po przerwanym albo nieudanym szukaniu. NEXUS dopisuje go na dysk co sekundę, więc zostaje również wtedy, gdy komputer się zawiesi. Przy następnym starcie NEXUS usuwa niedopisaną linię i oznacza ostatni pomiar jako `cut`.

W pliku jest nazwa karty, wersja sterownika i wersja NEXUSA. Nie ma nazwy użytkownika, komputera, daty, numerów seryjnych ani listy programów.

Logi czyta i porównuje strona TechManiacHD: [po polsku](https://www.techmaniachd.pl/p/diagnostyka-pc-hwinfo.html?mode=nexus), [po angielsku](https://www.techmaniachd.pl/p/en-pc-diagnostics-hwinfo.html?mode=nexus). Gdy zmieniasz format, daj znać jej autorowi.

## Format, wersja 1

UTF-8 bez BOM, kolumny rozdziela przecinek, ułamki mają kropkę. Puste pole oznacza brak odczytu. Na początku są linie z `#`:

```
# NEXUS GPU log 1
# nexus: 1.0.0
# card: NVIDIA GeForce RTX 5060 Ti
# driver: 621.47
# goal: quiet            (quiet = ciszej i chłodniej, faster = więcej FPS)
# end: found             (found, stopped = przerwane, failed = nie znaleziono, cut = urwane)
```

Potem nagłówek i dane:

| Kolumna | Znaczenie |
|---|---|
| `time_s` | sekundy od początku szukania |
| `run` | numer obciążenia; wiersze z tym samym numerem to jeden pomiar |
| `stage` | `warmup` (rozgrzewka na ustawieniach fabrycznych, nie do porównań), `factory`, `core`, `memory`, `final` |
| `load` | `full` (długie obliczenia), `light` (lekka scena 3D, najwyższy zegar), `memory` (pamięć karty), `dx12` (skaczące obciążenie w DirectX 12, tylko szuka błędów) |
| `power_limit_w` | ustawiony limit mocy |
| `core_offset_mhz`, `memory_offset_mhz` | ustawione przesunięcie zegarów; pamięć przesuwa `mem_clock_mhz` o połowę tej liczby (+1250 to +625 MHz) |
| `clock_limit_mhz` | ustawiony najwyższy zegar; puste = bez ograniczenia |
| `gpu_temp_c`, `gpu_clock_mhz`, `gpu_voltage_v`, `gpu_power_w`, `gpu_load_pct` | odczyty z karty |
| `fps` | klatki sceny testowej na sekundę, nie FPS w grze; puste przy `memory`, a przy `dx12` skacze razem z obciążeniem |
| `score` | szybkość zmierzona przez samą kartę, jedna na całe obciążenie: `full` w miliardach obliczeń na sekundę, `light` w obrazach na sekundę pracy karty, `memory` w GB/s; puste przy `dx12` oraz przy `memory`, gdy pamięć karty zajmował inny program i nic nie zostało sprawdzone (do 1.1.0 stoi tam wartość bliska zera, np. 0,44) |
| `result` | `ok`, `errors` (błędy albo brak odpowiedzi), `slower` (bez błędów, ale za mało pracy, np. clock stretching), `running` (tylko w pliku wziętym w trakcie), `stopped`, `cut` (tu log się urwał: komputer się zawiesił, uruchomił ponownie albo NEXUS został zamknięty) |
| `chosen` | `1` przy ustawieniach, które NEXUS wybrał |
| `steady` | `1` od 3. sekundy pomiaru, gdy obciążenie karty wynosi co najmniej 90%; średnie licz tylko z tych wierszy |
| `mem_clock_mhz`, `pstate` | rzeczywisty zegar pamięci i stan wydajności (`P0` = najszybszy) |
| `fan_pct`, `fan_rpm` | wentylator: procent i obroty na minutę; `fan_rpm` wymaga nowego sterownika |
| `gpu_mem_temp_c` | temperatura pamięci; na razie tylko RTX 50 (sprawdzone na RTX 5060 Ti) |
| `gpu_hotspot_temp_c` | hotspot; RTX 50 go nie podaje, na GTX 1660 działa, na innych kartach niesprawdzone |
| `limits` | co trzyma zegar, patrz niżej |
| `fps_1pct_low` | FPS najwolniejszego 1% klatek od 3. sekundy, jedna wartość na pomiar; puste przy `memory` i `dx12` |
| `score_median` | jak `score`, ale ze środkowego kawałka pracy, a nie z szybszej ćwiartki |

`errors` i `slower` ma tylko to obciążenie, które zawiodło. Pozostałe pomiary tego kroku mają `ok`, więc profil odpada, gdy choć jeden jego pomiar nie jest `ok`.

Zawsze wypełnione są: `time_s`, `run`, `stage`, `load`, `result`, `chosen`, `steady`. Każda inna kolumna może być pusta: ustawienie, którego karta nie pozwala zmieniać (np. limit mocy w laptopie), odczyt, którego nie podaje, albo `score` pomiaru, który się nie skończył. Log powstaje tylko na kartach NVIDIA, bo tylko na nich działa szukanie.

Nowe kolumny będą dochodzić na końcu, a stare nie zmienią nazw.

## Kolumna `limits`

Pierwszy pasujący powód wygrywa:

1. Powody podane przez sterownik (NVML): `power`, `heat`, `hw_heat`, `hw_power`, `hw_slowdown`, `clock_setting`, `sync`, `display`, `idle`. Kilka naraz łączy `+`, nieznany bit to `0x…`.
2. `idle`: obciążenie karty poniżej 50%. Liczy to NEXUS.
3. `clock_setting`: zegar najwyżej 30 MHz pod `clock_limit_mhz` albo wyżej. Liczy to NEXUS.
4. `voltage`: żaden z powyższych, a sterownik zgłasza bit `0x400` (NVIDIA nazywa go „reliability”).
5. `none`: sterownik nie zgłasza niczego. Puste pole: brak odczytu.

GTX 1660 ze sterownikiem 621.47 zgłasza `idle` prawie bez przerwy, także przy obciążeniu powyżej 90%, więc przy wysokim `gpu_load_pct` nie bierz `idle` pod uwagę.

RTX 5060 Ti ze sterownikiem 621.47 zgłasza `0x400` bez przerwy, także w spoczynku, dlatego `idle` i `clock_setting` trzeba liczyć osobno, a samo `voltage` niewiele mówi. NVAPI (`0x3D358A0C`) też zwraca tam na stałe napięcie. `power` i `heat` nie pojawiły się na tej karcie w żadnym logu.

## Jak porównywać profile

- Profil = wiersze z tymi samymi czterema ustawieniami. Punkt odniesienia to `stage=factory`.
- `score` porównuj tylko w obrębie tego samego `load`. Wydajność na wat: `score` / średnie `gpu_power_w`.
- Pierwsze sekundy każdego `run` to rozgrzewka: zegar i pobór prądu jeszcze się zmieniają. Do średnich bierz wiersze ze `steady=1`.
- `score` bierze szybszą ćwiartkę kawałków, więc nie widzi chwilowych spowolnień. `score_median` sam z siebie skacze o około 1,5%, więc pojedynczej różnicy nie traktuj jako spowolnienia.
- Małe różnice (poniżej 2%) w jednym pliku lepiej widać na średnim `fps` niż na `score`. Na RTX 5060 Ti przy tym samym zegarze 2662 MHz +255 dawało średnio o 0,7% (`full`) i 0,8% (`light`) mniej `fps` niż +60, w każdej z pięciu powtórek, a `score` prawie się nie różnił.
- `fps` z różnych plików nie porównuj: ilość pracy na klatkę dobiera się na początku każdego szukania. `score` można, ale nie co do procenta: na RTX 5060 Ti te same ustawienia różniły się między plikami o 0,2%, a na GTX 1660 o 2,7%.
- Powtórki tego samego na RTX 5060 Ti: `score` i `fps` wahają się o mniej niż 1%, `fps_1pct_low` o kilka procent. W porównaniu +60 i +255 `fps_1pct_low` spadło o 2,4% (`full`, 4 z 5 par) i 2,2% (`light`, 5 z 5 par).
- Szukanie zaczyna od rozgrzewki (`warmup`): od 2 do 4 pomiarów po 20 s, aż średnia temperatura zmieni się o mniej niż 1°C. Wentylator może się potem jeszcze powoli rozpędzać.
- Po rozgrzewce idą ustawienia fabryczne (`full`, `light`, `memory`). Potem 15 s `dx12`. Na końcu wybrane ustawienia przechodzą 60 s `dx12` i te same trzy obciążenia. Gdy test pamięci nie może ruszyć (np. brak wolnej pamięci karty), `quiet` obywa się bez niego. Pierwszy pomiar `core` ma przesunięcie 0 i już nowe ograniczenie: najwyższy zegar przy `quiet`, wyższy limit mocy przy `faster`.
- `fps` i `gpu_load_pct` spadają, gdy karty używa też inny program. `score` prawie się wtedy nie zmienia, więc rankingi rób według `score`, a `fps` traktuj jako dodatkową wskazówkę.
- Te same ustawienia mogą mieć kilka pomiarów tego samego `load` (powtórka po zakłóceniu, test końcowy). Bierz `final`, a gdy go nie ma, ostatni pomiar. Pomiar bez ani jednego wiersza `steady=1` pomiń.
- Krok, którego karta nie przyjęła, nie ma wierszy, bo nic nie było mierzone.

Plik skopiowany z folderu danych (`gpu-search.csv`) w trakcie szukania albo tuż po zawieszeniu ma `running` zamiast `cut`, a jego ostatnia linia może być niepełna.

Kod: `src/gpulog.rs`. Napięcie pochodzi z NVAPI (`States::volts` w `src/gputune.rs`), z funkcji, której NVIDIA nie opisuje. Gdy karta jej nie ma albo kart jest kilka, kolumna jest pusta.
