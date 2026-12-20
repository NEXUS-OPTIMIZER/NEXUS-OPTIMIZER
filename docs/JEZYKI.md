# Języki

Program ma polski, angielski, niemiecki i hiszpański. Język wybiera się w instalatorze, potem przyciskiem 🌐 na dole menu. Bez wyboru działa język Windows, a gdy go nie ma, angielski.

## Jak to działa

Każdy tekst na ekranie powstaje w `RichText::new` w `src/ui.rs` i przechodzi przez `lang::tx` (`src/lang.rs`). Dlatego tłumaczenie obejmuje też komunikaty błędów, wyniki skryptów i stare wpisy w historii.

| Plik w `assets/lang/` | Kolumny | Zawartość |
|---|---|---|
| `ui.txt` | English, Deutsch, Español | Ekrany, które mają angielski w kodzie |
| `library.txt` | Polski, English, Deutsch, Español | Pozycje Biblioteki i teksty skryptów |
| `messages.txt` | Polski, English, Deutsch, Español | Komunikaty składane po polsku |

- Kolumny rozdziela `|`. `{}` to zmienna część, kolejność musi zostać.
- Brak kolumny oznacza angielski. Dotyczy to głównie rzadkich komunikatów błędów.
- Skrypty są tłumaczone w całości, razem z komentarzami. Polecenia i zmienne zostają bez zmian.
- W `library.txt` nie używaj w tekstach wyników „krzywych” cudzysłowów: PowerShell traktuje je jak koniec tekstu.

## Nowy tekst

1. W kodzie pisz po polsku, a na ekranach także po angielsku (`self.tr("…", "…")`).
2. Dopisz wiersz w odpowiednim pliku. Test `library_is_fully_translated` nie przepuści brakującego tłumaczenia Biblioteki lub skryptu.

## Nowy język

1. Dodaj go do `Lang` w `src/lang.rs` (kod, nazwa, kolejność = numer kolumny) i do `load`.
2. Dopisz kolumnę w trzech plikach.
3. Dodaj go do `[Languages]` i `[CustomMessages]` w `installer/nexus-setup.iss`.

Instalator zapisuje kod języka w `%APPDATA%\NEXUS-OPTIMIZER\language.txt`. Cicha instalacja nie zmienia już ustawionego języka.

`NEXUS_TEXTS=<plik> NEXUS_LANG=de cargo test -- --ignored --nocapture missing_texts` wypisuje teksty z pliku, których nie ma w tłumaczeniu.
