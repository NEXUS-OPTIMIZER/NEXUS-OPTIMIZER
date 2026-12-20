# Test łącza

Zakładka: Sieć i DNS → Test łącza.

## Budowa

| Część | Rola |
|---|---|
| `src/nettest.rs` | Serwis pomiarowy i model danych. Nie zna interfejsu. |
| `src/ui_nettest.rs` | Ekran, wykres, historia i eksport |
| `%APPDATA%\NEXUS-OPTIMIZER\nettests.json` | Ostatnie 50 wyników |

Pomiar działa na własnych wątkach i zapisuje stan do `Arc<Mutex<Stability>>` albo `Arc<Mutex<Speed>>`. Ekran czyta go w każdej klatce. Test trwa dalej po przejściu na inną zakładkę, a wynik i tak trafia do historii.

## Stabilność: ping, wahania, straty

```rust
for i in 0..probes {                                              // 120 prób co 500 ms
    if !cancel.wait_until(start + interval * i as u32) { break; } // anulowanie w ok. 25 ms
    samples.push(Probe::Waiting);
    spawn(move || samples[i] = ping(timeout).map_or(Probe::Lost, Probe::Reply));
}
```

`Cancel` to odpowiednik `CancellationToken`. Każda próba ma własny wątek, więc zgubiony pakiet nie opóźnia następnych i nie zaniża procentu strat.

- **Straty:** próby bez odpowiedzi w ciągu 1 s podzielone przez wszystkie zakończone. Próby w toku i przerwane przez użytkownika się nie liczą.
- **Wahania (jitter):** średnia różnica między sąsiednimi odpowiedziami. Przez zgubiony pakiet nic nie jest porównywane.
- **Skok:** odpowiedź powyżej 100 ms.
- **Router:** mierzony równolegle. Pozwala stwierdzić, czy problem widać już na drodze do routera.

Ping to ICMP wysyłane przez Windows (`IcmpSendEcho`), bez uprawnień administratora. Część serwerów i routerów celowo go pomija albo odpowiada z niskim priorytetem, więc brak odpowiedzi nie zawsze oznacza stratę danych gry. Gry używają zwykle UDP do własnych serwerów i NEXUS ich nie ocenia.

| Ocena | Warunek (od góry) |
|---|---|
| Ten adres nie odpowiada na ping | co najmniej 10 prób i żadnej odpowiedzi |
| Za krótki pomiar na ocenę | mniej niż 20 prób |
| Wykryto straty pakietów | straty od 1% |
| Ping mocno skacze | jitter od 15 ms albo co najmniej 3 skoki przy średniej poniżej 100 ms |
| Stabilne, ale ping jest wysoki | średnia od 80 ms |
| Stabilne do gier | pozostałe przypadki |

## Prędkość

1. Ping bez obciążenia: mediana z 10 prób.
2. Pobieranie: 6 połączeń, do 10 s.
3. Wysyłanie: 6 połączeń, do 10 s, dane losowe.

Początek każdej fazy (25% czasu, najwyżej 2 s) nie wchodzi do wyniku, bo połączenia dopiero się rozpędzają. W tle działa ping do 1.1.1.1. Wzrost jego mediany to ping pod obciążeniem (bufferbloat).

Tryb „Oszczędzaj dane” kończy fazę po 25 MB. Włącza się sam, gdy internet idzie z telefonu.

Serwery: „Auto” to Cloudflare, które samo kieruje do najbliższego węzła. Pozostałe to publiczne serwery LibreSpeed: Poznań, Praga, Frankfurt, Amsterdam, Londyn i Nowy Jork. Prowadzą je inne organizacje, więc mogą czasem nie działać. Serwer testowy widzi adres IP, jak każda odwiedzana strona.

## Game Ping Test

Zakładka: Sieć i DNS → Ping w grach. Kod: `src/gameping.rs`, ekran: `page_games_ping` w `src/ui_nettest.rs`, lista: `assets/game_servers.json`, schemat: `docs/game_servers.schema.json`.

### Co jest mierzone

| Gra | Cel pomiaru (`basis`) | Skąd lista |
|---|---|---|
| CS2 (Valve) | węzły sieciowe Valve (`publisher`) | [lista Steam](https://api.steampowered.com/ISteamApps/GetSDRConfig/v1/?appid=730) |
| Fortnite | hosty testowe Epic Games (`publisher`) | [pomoc Epic](https://www.epicgames.com/help/c-202300000001636/a202300000010042) |
| FACEIT | inne serwery w tych samych miastach (`city`) | [FAQ FACEIT](https://support.faceit.com/hc/en-us/articles/31749422924444-Season-10-Servers-FAQ-Warsaw) |
| Valorant | inne serwery w tych samych miastach (`city`) | [lista Riot](https://support.riotgames.com/en-us/valorant/support-tools/server-select) |
| LoL | miasta według graczy (`unconfirmed`) | poradniki graczy |
| Apex / inne | miasta według graczy (`unconfirmed`), pewne tylko R6 Siege | [Ubisoft](https://www.ubisoft.com/en-us/help/rainbow-six-siege/purchases-and-rewards/article/changing-your-data-centre-manually-in-rainbow-six-siege-pc/000060594) i gracze |

20.12.2026 lista Valve nie miała Stambułu, Kopenhagi, Pragi, Mediolanu, Bukaresztu, Dublina ani Oslo, więc nie ma ich w profilu CS2. Adresy węzłów mogą się zmienić: każde miasto ma 2-3, a przy aktualizacji programu trzeba sprawdzić listę Steam.

### Plik game_servers.json

„Edytuj listę (JSON)” tworzy kopię `%APPDATA%\NEXUS-OPTIMIZER\game_servers.json`, która ma pierwszeństwo i nie wymaga przebudowy programu. Gdy plik ma błąd, program mówi jaki i używa listy wbudowanej.

```json
{
  "games": [
    {
      "gameId": "valorant",
      "displayName": "Valorant",
      "basis": "city",
      "note": "Miasta z listy serwerów Riot Games.",
      "regions": [
        {
          "id": "warsaw",
          "name": "Polska (Warszawa)",
          "nameEn": "Poland (Warsaw)",
          "isNew": false,
          "endpoint": "waw-pl-ping.vultr.com",
          "port": 443,
          "method": "tcp",
          "fallback": [{ "endpoint": "war.download.datapacket.com", "port": 443, "method": "tcp" }]
        }
      ]
    }
  ]
}
```

Wymagane: `gameId` (bez powtórzeń, `custom` jest zajęte), `displayName`, `regions`, a w regionie `id`, `name`, `endpoint`, `method` (`icmp`, `tcp` albo `http`). Własne adresy z karty „Własne IP” są osobno, w `own_servers.json`.

### Pomiar

- Do 8 miejsc naraz, po 5 prób, limit 1,5 s na próbę. Nazwa hosta jest zamieniana na adres przed pomiarem.
- Miejsce wspólne dla kilku gier jest mierzone raz.
- Gdy dwie pierwsze próby zawiodą, program przechodzi do hostów z `fallback`, a potem do innej metody: z ICMP na TCP 443 i 80, z TCP i HTTP na ICMP.
- Wynik: mediana, min, max, średnia różnica sąsiednich prób i procent strat. Anulowany test nie trafia do historii.
- Historia: jeden wpis na grę, z kartą sieciową i DNS. Trzymane jest 100 ostatnich wpisów.

### Ocena

Szacunek NEXUS od 0 do 100, nie wzór żadnej z gier:

`100 − (ping − 20) × 0,6 [maks. 60] − jitter × 1,5 [maks. 25] − straty% × 1,5 [maks. 60]`

Od 80: Świetne, od 60: Dobre, od 40: Średnie, niżej: Złe. Kolor pingu: poniżej 30 ms zielony, do 55 ms żółty, wyżej czerwony.

## Eksport

JSON (pełny wynik z próbkami), CSV (średniki, UTF-8 z BOM dla Excela) i krótkie podsumowanie do schowka. Każdy wpis ma datę, kartę sieciową i DNS.

## Testy

`cargo test nettest` używa tylko komputera lokalnego. `NEXUS_TEST_PAGE=nettest:ping` `nettest:speed` albo `gameping:all` uruchamia pomiar od razu po starcie, a `NEXUS_TEST_SPEED_BYTES` ogranicza ilość danych.
