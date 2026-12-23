# Wygląd i plik konfiguracji

## Wygląd

`src/theme.rs` (motywy, kolory przycisków, `Look`), `src/ui_look.rs` (ekrany). Wybór pojawia się raz po akceptacji umowy, potem jest w menu „Wygląd”. Zapis w `settings.txt`: `theme`, `accent`, `glow`, `motion`.

- Motyw to kolor tła, odcień szkła i sześć świateł. `accent()` daje kolor przycisków i zaznaczeń. `BLUE` zostaje tylko tam, gdzie kolor coś znaczy (ikony, informacje).
- `glow` wyłącza światło za kursorem i rozświetlanie przycisków, `motion` zatrzymuje tło.
- Biały tekst musi być czytelny na każdym kolorze przycisków, pilnuje tego test.
- Jasnego motywu nie ma: biały tekst i półprzezroczyste białe warstwy są w całym interfejsie.

## Plik konfiguracji (`*.nexus`)

`src/config.rs` (format, sprawdzanie), `src/ui_config.rs` (ekran, wczytywanie, cofanie). Zwykły JSON, zwykle poniżej kilku KB.

- W pliku są tylko nazwy rzeczy, które NEXUS już ma: id tweaków i skryptów, nazwa DNS z wbudowanej listy, wygląd, ustawienia programu, krzywa wentylatorów, wynik szukania karty. Nigdy polecenia, wartości rejestru, adresy ani ścieżki, więc plik od obcej osoby nie uruchomi niczego spoza menu.
- Nie zapisujemy: nazwy komputera i konta, dat, id kart sieciowych, listy gier (ścieżki zdradzają nazwę konta), własnych adresów DNS (podstawiony mógłby prowadzić na fałszywe strony), zgód na łączenie z internetem (aktualizacje).
- Tweaki trafiają do pliku, gdy są aktywne, także włączone poza NEXUSEM. Biblioteka, DNS i karta tylko wtedy, gdy ustawił je NEXUS.
- Z Biblioteki przechodzi tylko lista `PORTABLE`: da się cofnąć, o nic nie pyta i nie jest naprawą konkretnego komputera.
- Wynik karty działa tylko na tym samym modelu, jest domyślnie wyłączony i nie wyjdzie poza zakres szukania (+300 / +1500 MHz).
- Wczytanie: podgląd, wybór części, zapis poprzedniego stanu do `last-import.json`, potem po kolei każda część. Błąd jednej nie zatrzymuje reszty. Tweaki też wchodzą osobno (`Engine::apply_each`), przy jednym pytaniu o zgodę, a wynik wymienia odrzucone. „Cofnij ostatnio wczytany plik” przywraca stan sprzed wczytania.
- Nowe pole: dopisz je z wartością domyślną. Zmiana niezgodna ze starszymi wersjami wymaga podniesienia `FORMAT`.

Podgląd w oknie testowym: `NEXUS_TEST_PAGE=firstlook`, `page:Look`, `page:Config`, `config:<plik>` (sam podgląd), `config:<plik>!` (wczytuje), `configundo`, `configsave:<plik>` (zapis bez okna wyboru).
