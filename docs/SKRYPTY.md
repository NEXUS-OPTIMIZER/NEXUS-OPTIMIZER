# Skrypty

Każda ze 172 pozycji Biblioteki i każde zalecenie Smart Scan ma skrypt PowerShell. Program pokazuje go w całości i uruchamia dokładnie ten tekst.

| Plik | Rola |
|---|---|
| `assets/library.ps1` | Wszystkie skrypty, wbudowane w EXE |
| `src/scripts.rs` | Wczytanie, uruchamianie, cofanie, zapis do `.ps1`, skrypty dla tweaków i DNS |
| `src/ui_scripts.rs` | Okno skryptu |

## Automatyczna kontrola

Skrypt `check` sam ocenia wynik: `Ok 'tekst'` albo `Bad 'tekst' 'id naprawy'` (lub `'tweak:id'`). Zwykły tekst to informacja, która niczego nie wymaga. Test pilnuje, żeby każda naprawa istniała.

- „Sprawdź wszystko” uruchamia sprawdzenia bez `admin` i `slow`, po cztery naraz (około 30 s). Robi to też Smart Scan po skończonym skanie.
- „Dokładna kontrola” dodaje `admin` (jedno UAC, na początku) i `slow`, które idą pojedynczo, bo obciążają komputer.
- Lista problemów powstaje z ostatnich wyników w `script-runs.json`, więc zostaje po restarcie i aktualizacji. Kilka problemów z tą samą naprawą to jedna pozycja.
- Po naprawie NEXUS powtarza sprawdzenie. Problem znika tylko wtedy, gdy naprawdę go nie ma.
- „Napraw wszystko” pomija naprawy wymagające wyboru z listy, restartu lub otwarcia okna.

Progi mają łapać prawdziwe kłopoty. Zwykłych błędów w dzienniku, wyłączonego BitLockera czy rozciągniętego obrazu w CS2 nie zgłaszaj jako problemu.

## Format

```powershell
#@ id rodzaj [admin] [pick] [slow]
#n Nazwa, pod którą widać naprawę
#t Pozycja Biblioteki
#r Zalecenie Smart Scan
#d Opis
#s Szacowany czas w sekundach
#w Ostrzeżenie
#include undo
kod
#undo
#include undo
kod cofania
```

- Rodzaje: `check` (tylko odczyt), `change` (zmiana), `open` (otwiera okno), `restart`.
- `admin`: skrypt rusza przez UAC. Nie może używać `HKCU` ani `%APPDATA%`, bo administratorem może być inne konto.
- `pick`: skrypt pyta o wybór z listy, więc nie działa w grupie.
- `#@include nazwa` definiuje wspólne funkcje: `undo`, `reg`, `pick`, `cs2`, `display`, `audio`, `heat`, `driver`, `close`.

## Cofanie

Skrypt zapisuje stan sprzed zmiany (`Add-Undo`, `Set-Reg`) w `%APPDATA%\NEXUS-OPTIMIZER\undo\id.json`, a skrypt administratora w `%ProgramData%\NEXUS-OPTIMIZER\undo`. „Cofnij zmianę” jest widoczne, dopóki ten plik istnieje.

Nie da się cofnąć: usuniętych plików, opróżnionego Kosza, zamkniętych programów, aktualizacji launcherów i sterowników (przed sterownikiem powstaje punkt przywracania).

## Ostatnie uruchomienie

`%APPDATA%\NEXUS-OPTIMIZER\script-runs.json` trzyma datę, powodzenie, wynik i czas trwania ostatniego uruchomienia każdego skryptu. Biblioteka pokazuje datę przy pozycji, a okno skryptu także wynik. Aktualizacja i odinstalowanie programu nie ruszają tego pliku. Nie zmieniaj `id` wydanego skryptu, bo straci swoją datę.

## Czas trwania

`#s` to typowy czas bez czekania na użytkownika. Dla `check` program po pierwszym udanym uruchomieniu pokazuje czas zmierzony na tym komputerze, dla pozostałych zawsze `#s`. Czasy skryptów zmieniających ustawienia i wymagających administratora to szacunki, niemierzone. Skrypty administratora idą w grupie jako pierwsze, żeby pytanie UAC pojawiło się od razu.

## Uprawnienia administratora

NEXUS uruchamia własny EXE przez UAC i podaje tylko identyfikatory skryptów. Pomocnik bierze kod z EXE, więc z zewnątrz nie da się podać innego. Kilka skryptów naraz to jedno pytanie UAC.

## Tweaki, DNS i cache

Te zmiany wykonuje silnik z `docs/TWEAKI.md`, z kopią i weryfikacją. Pokazywany skrypt zapisuje te same wartości i służy do podglądu albo użycia poza NEXUS.

## Czego skrypt nie zrobi

- BIOS (XMP/EXPO, Resizable BAR): skrypt uruchamia komputer ponownie prosto do BIOS-u.
- Filtry, kable, menu monitora: skrypt mierzy to, co widać z Windows.
- HDR, format kolorów, kalibracja, konta, QoS routera, krzywe wentylatorów, FPS w grze: skrypt otwiera właściwe okno.

## Testy

`cargo test scripts` sprawdza składnię wszystkich skryptów i cofanie na tymczasowym kluczu i pliku. `cargo test -- --ignored --nocapture live_checks` uruchamia skrypty `check` na tym komputerze.

`NEXUS_TEST_PAGE=library:<id>` otwiera skrypt, a z `!` na końcu uruchamia go, jeśli tylko czyta.
