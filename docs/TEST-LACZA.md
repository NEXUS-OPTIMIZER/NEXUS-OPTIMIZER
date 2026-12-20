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

## Eksport

JSON (pełny wynik z próbkami), CSV (średniki, UTF-8 z BOM dla Excela) i krótkie podsumowanie do schowka. Każdy wpis ma datę, kartę sieciową i DNS.

## Testy

`cargo test nettest` używa tylko komputera lokalnego. `NEXUS_TEST_PAGE=nettest:ping` albo `nettest:speed` uruchamia pomiar od razu po starcie, a `NEXUS_TEST_SPEED_BYTES` ogranicza ilość danych.
