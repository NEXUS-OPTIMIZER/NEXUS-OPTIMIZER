# NEXUS OPTIMIZER — USER AGREEMENT

**Wersja dokumentu: 1.3**

Ostatnia aktualizacja: 19 grudnia 2026 r.

Przed rozpoczęciem korzystania z NEXUS OPTIMIZER przeczytaj poniższe warunki. Akceptacja w aplikacji potwierdza zapoznanie się z nimi.

## 1. Charakter oprogramowania

NEXUS OPTIMIZER jest narzędziem diagnostycznym i pomocniczym dla systemu Windows. Wyniki skanowania, oceny ryzyka i rekomendacje mogą być niepełne, niedokładne lub nieodpowiednie dla konkretnej konfiguracji. Aplikacja nie gwarantuje wzrostu FPS, wydajności, stabilności ani niższego zużycia zasobów.

## 2. Zgoda na operacje

Skanowanie diagnostyczne powinno działać w trybie odczytu. Żadna zmiana systemowa nie może być wykonywana bez osobnego, świadomego wyboru użytkownika. Zmiany rejestru i Wi-Fi muszą być domyślnie wyłączone i wymagać dodatkowego potwierdzenia.

Jeżeli funkcja wymaga kopii zapasowej, aplikacja nie może kontynuować, gdy kopia nie została poprawnie utworzona i zweryfikowana. Użytkownik może anulować operację.

## 3. Sterowniki i aktualizacje

Moduł Driver Center może wykrywać urządzenia, wersje i problemy sterowników. Sprawdzanie dostępności aktualizacji jest odczytowe. Instalacja aktualizacji znalezionych przez Windows Update wymaga osobnego, wyraźnego potwierdzenia użytkownika przed rozpoczęciem procesu. Aplikacja nie instaluje aktualizacji bez tej zgody. Przed instalacją wymaga utworzenia punktu przywracania Windows oraz eksportu obecnych pakietów sterowników poleceniem pnputil; jeśli którykolwiek z tych etapów się nie powiedzie, instalacja zostaje przerwana. Aktualizacje, których licencja nie została wcześniej zaakceptowana, są pomijane. Pobieranie i instalowanie odbywa się przez usługę Windows Update, która odpowiada za weryfikację pakietów. Proces może wymagać uprawnień administratora i ponownego uruchomienia komputera. Eksport pakietów sterowników nie jest pełnym obrazem systemu i nie gwarantuje możliwości cofnięcia każdej aktualizacji.

## 4. Kopie zapasowe i przywracanie

Funkcja Rollback może przywracać wyłącznie te wartości, które aplikacja rzeczywiście zapisała i których przywrócenie obsługuje. W bieżącej wersji obejmuje kopię kluczy rejestru używanych przez Gaming Mode oraz ponowne dodanie wyeksportowanych pakietów INF przez pnputil. Eksport pakietów nie jest pełnym obrazem systemu i nie gwarantuje cofnięcia każdej aktualizacji; przed aktualizacją sterowników tworzony jest również punkt przywracania Windows. Nie zastępuje ona pełnej kopii zapasowej systemu ani prywatnych plików. Użytkownik powinien samodzielnie tworzyć kopie ważnych danych.

## 5. Ryzyko

Modyfikacja rejestru, usług, zadań, ustawień sieci, sterowników lub planów zasilania może spowodować problemy z łącznością, utratę funkcji, niestabilność albo konieczność ręcznej naprawy systemu. Nie należy stosować ustawień, których przeznaczenia i skutków użytkownik nie rozumie.

Podkręcanie i undervolting karty graficznej uruchamiasz na własną odpowiedzialność. Mogą zawiesić komputer i zwiększyć jego temperaturę. NEXUS sprawdza ustawienia testem, a po restarcie karta wraca do ustawień fabrycznych, ale nie gwarantuje to stabilności w każdej grze.

## 6. Uprawnienia i kompatybilność

Użytkownik odpowiada za legalne korzystanie z programu oraz posiadanie uprawnień do zarządzania urządzeniem. Dostępność funkcji zależy od wersji Windows, sterowników, sprzętu i konfiguracji. Aplikacja nie powinna wymagać uprawnień administratora, jeżeli dana operacja ich nie potrzebuje.

## 7. Prywatność i dane

Diagnostyka jest wykonywana lokalnie. Moduł aktualizacji łączy się z GitHub w celu sprawdzenia wydania. Gdy dostępna jest nowsza wersja, program automatycznie pobiera plik EXE i sumę SHA-256 do lokalnego katalogu aktualizacji, a następnie weryfikuje integralność pliku. Sama instalacja i ponowne uruchomienie wymagają osobnego potwierdzenia użytkownika albo wcześniejszego, świadomego włączenia przez użytkownika opcji „Automatyczne aktualizacje” (domyślnie wyłączonej) — wtedy zweryfikowana aktualizacja instaluje się po zamknięciu programu lub gdy program działa w zasobniku. Przed podmianą tworzona jest kopia poprzedniego pliku EXE, która może posłużyć do rollbacku. Wyniki skanowania nie powinny być przesyłane do twórcy ani podmiotów trzecich. Każda przyszła telemetria, przesyłanie raportów lub integracja z usługą zewnętrzną wymaga jasnej informacji i osobnej, dobrowolnej zgody.

## 8. Brak gwarancji

Oprogramowanie jest udostępniane „tak jak jest”, bez gwarancji nieprzerwanego działania, bezbłędności ani przydatności do określonego celu. W zakresie dozwolonym przez obowiązujące prawo twórcy nie ponoszą odpowiedzialności za szkody wynikające z użycia programu. Żadne postanowienie nie ogranicza praw konsumenta ani odpowiedzialności, której nie można wyłączyć na mocy prawa.

## 9. Aktualizacje warunków

Istotne zmiany warunków powinny być przedstawione użytkownikowi przed dalszym korzystaniem z wersji aplikacji, której dotyczą.

## 10. Kontakt i zgłaszanie błędów

Błędy, nieprawidłowe wyniki i problemy z działaniem można zgłaszać w repozytorium projektu: https://github.com/NEXUS-OPTIMIZER/NEXUS-OPTIMIZER

---

Ten dokument jest podstawowym opisem zasad korzystania z projektu, a nie poradą prawną.
