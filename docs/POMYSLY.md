# Pomysły na kolejne funkcje (20.12.2026)

Oznaczenia dowodów:

- **A**: pomiar niezależny albo dokumentacja producenta
- **B**: pomiar producenta, pojedynczy test albo zgodne opinie
- **C**: wygoda lub porządek, bez obietnicy FPS
- **?**: do zmierzenia u nas przed dodaniem

Pozycje bez źródła pochodzą z ogólnej wiedzy. Klucz rejestru i działanie trzeba potwierdzić przy wdrażaniu, zgodnie z zasadą: wykryj, zrób kopię, zmień, sprawdź, umożliw cofnięcie.

## 1. Najpierw naprawić: plan zasilania na Ryzenach X3D z dwoma CCD

NEXUS proponuje „Wysoką wydajność” każdemu. Dla 7900X3D, 7950X3D, 9900X3D i 9950X3D AMD zaleca plan Zrównoważony, a gra ma być rozpoznana przez Game Bar [1][2]. Na innym planie gra może trafić na rdzenie bez dodatkowej pamięci podręcznej. Dowód B.

- Nie proponować „Wysokiej wydajności” na tych procesorach.
- Dodać kontrolę: sterownik V-Cache, usługa, Game Bar, tryb gry, plan.
- Podczas gry pokazać, które CCD pracuje. To rozstrzyga sprawę lepiej niż same ustawienia.

## 2. Duże funkcje

| Funkcja | Co daje | Dowód | Trudność |
|---|---|---|---|
| Licznik FPS i pomiar przed/po (PresentMon, licencja MIT [3]) | Średni FPS, 1% low, frametime. Każdy tweak można wreszcie sprawdzić | A | Średnia |
| Suwak mocy karty NVIDIA | Ciszej i chłodniej. Na RTX 5060 Ti zejście ze 180 W do 150 W kosztowało poniżej 1% w teście obliczeń, nie gier [4] | B | Mała |
| Krzywa wentylatora karty | Cisza albo niższa temperatura | A | Mała |
| Automatyczny undervolting i lekkie OC karty | Opis niżej | B | Średnia |
| Profile gier | Przy starcie gry włącza wybrane ustawienia, po wyjściu cofa | C | Średnia |
| Wybrane programy w trybie oszczędnym podczas gry (EcoQoS) | Mniej pracy w tle. Microsoft opisuje mechanizm, pomiarów w grach nie znalazłem [5] | ? | Mała |
| Ustawienia sterownika NVIDIA dla każdej gry (NVAPI DRS [6]) | Limit FPS, niskie opóźnienie, V-Sync bez panelu NVIDIA | A | Średnia |
| Asystent G-Sync | Jedno kliknięcie: G-Sync, V-Sync w sterowniku i limit tuż pod odświeżaniem. Usuwa rwanie obrazu, najniższe opóźnienie daje jednak brak limitu [7] | B | Średnia |
| Wentylatory płyty głównej | Opis niżej | A | Duża |

## 3. Wentylatory: da się

**Karta NVIDIA: tak, od razu.** Oficjalna biblioteka NVML jest częścią sterownika. Ustawia prędkość i przywraca sterowanie automatyczne, wymaga administratora [8]. Na komputerze testowym zakres to 30–100%.

**Płyta główna i pompa: tak, ale to osobny projekt.** Potrzebny jest sterownik w jądrze Windows:

- PawnIO ma podpis i otwarty kod, używa go FanControl [9]. Oficjalny instalator według autora wolno dołączać bez zmian [10].
- FACEIT blokował starszą wersję. Po przejściu na 2.2.0 zgłaszający potwierdził, że blokada zniknęła [11]. O Vanguardzie nic pewnego nie znalazłem.
- Obsługę układów płyt ma LibreHardwareMonitor (MPL-2.0) [12]. Najprościej uruchamiać go jako mały program pomocniczy.
- Płyty Gigabyte X870/B850 z układem IT8696E raz działają, raz nie. Część osób zgłaszała znikające wentylatory i brak sterowania pompą [13].
- Dodatkowa korzyść: prawdziwa temperatura procesora w NEXUSIE.

Zabezpieczenia obowiązkowe:

- minimum obrotów, a dla pompy brak możliwości zatrzymania
- powrót do sterowania BIOS-u lub sterownika po zamknięciu, błędzie i uśpieniu
- 100% przy wysokiej temperaturze lub braku odczytu
- wykrywanie innych programów (FanControl, GCC, L-Connect), bo dwa naraz walczą ze sobą

## 4. Undervolting i podkręcanie: karta tak, procesor ostrożnie

**Karta: ma sens i jest w miarę bezpieczne.**

- NVML pozwala ustawić limit mocy, przesunięcie zegara i najwyższy zegar [8]. Przesunięcie w górę z limitem zegara działa jak undervolting. Samego napięcia NVML nie ustawia.
- Limit mocy i blokada zegara znikają po restarcie [8], więc zła wartość nie zostaje na stałe.
- Na komputerze testowym karta zgłasza moc 150–220 W i przesunięcie rdzenia od −1000 do +1000 MHz.
- Podawane efekty dla 5060 Ti: OC daje około 3–7%, a undervolting zmniejszył pobór ze 153 do 122 W kosztem 3–5 FPS. To poradnik i pojedynczy użytkownik [14].

Pomysł: NEXUS sam szuka ustawienia małymi krokami. Po każdym uruchamia nasz test z wykrywaniem błędów, po błędzie wraca o dwa kroki i robi dłuższy test. Po awarii plik `stress-running.json` nie pozwala wczytać tego ustawienia ponownie.

**Procesor: na razie tylko pomoc.**

- Curve Optimizer obniża napięcie. MSI podaje −20 i −30: o 2,6 i 5,3°C chłodniej oraz 2,5–3% więcej w Cinebench [15]. To producent płyt i jeden procesor. W grach zysk będzie raczej mniejszy.
- Z Windows ustawia się go przez PawnIO i nieoficjalne polecenia AMD. Robią to małe projekty, a CoreCycler opisuje zawodne odczyty [16].
- Zbyt niskie napięcie może dawać błędy dopiero w spoczynku, czyli tam, gdzie test ich nie złapie.
- Proponuję: odczyt, instrukcja do BIOS-u i nasz test „Po rdzeniu”. Zapis z Windows najwcześniej po wentylatorach.

**RAM: nie z Windows.** Zostaje wykrywanie wyłączonego XMP/EXPO i test pamięci.

## 5. Szybkie przełączniki (każdy to kilka minut pracy)

### Wygoda, dowód C
- Klasyczne menu pod prawym przyciskiem
- „Zakończ zadanie” na pasku zadań
- Rozszerzenia plików, ukryte pliki
- Pasek zadań po lewej, bez widżetów i bez przycisku wyszukiwania
- Wyłączone klawisze trwałe po pięciu Shiftach
- Najszybsze powtarzanie klawiszy
- Wyłączone potrząsanie oknem i podpowiedzi układów okien
- Przycisk pada nie otwiera Game Bara
- Tapeta bez kompresji
- Długie ścieżki plików
- Tryb ciemny, Num Lock po starcie, bez dźwięku startowego
- Historia schowka

### Miejsce na dysku, dowód C (z podglądem rozmiaru)
- Windows.old i resztki aktualizacji
- Pliki Optymalizacji dostarczania
- Stare sterowniki w magazynie Windows
- Zrzuty pamięci po awariach
- Automatyczne czyszczenie (Czujnik pamięci)
- Mapa dysku: co zajmuje miejsce

### Tylko gdy jest problem
- Migotanie lub zacinanie obrazu: MPO. NVIDIA udostępnia pliki do wyłączenia i przywrócenia, na 24H2/25H2 działa to niepewnie [17]
- Rozłączanie sieci: oszczędzanie energii karty LAN i Wi-Fi
- Rozłączanie USB: usypianie portów, tylko w komputerach stacjonarnych

### Diagnostyka
- Dlaczego był niebieski ekran: kod, sterownik, co zrobić
- Co spowalnia start Windows, z czasem przed i po zmianie
- Zużycie SSD i przewidywana trwałość
- Opóźnienie sieci pod obciążeniem (bufferbloat)
- Stan baterii laptopa
- Alert temperatury i cotygodniowa kontrola
- Aktualizacja programów przez winget
- Advanced Shader Delivery: czy komputer spełnia wymagania. Około 75 gier, głównie z aplikacji Xbox [18]

## 6. Nie dodawać

| Pomysł | Powód |
|---|---|
| Natywny sterownik NVMe z rejestru | W testach do 65% szybszy losowy odczyt, ale w domowym użyciu różnica jest mała. Nieoficjalny, a Microsoft zablokował sztuczkę w kompilacjach Insider [19] |
| Wyłączenie Integralności pamięci | Nowszy test: średnio 1,7–1,9% FPS, choć 1% low do 6,6% [20]. Osłabia ochronę, więc najwyżej uczciwa informacja |
| Shadery bez limitu jako „naprawa zacięć” | Nie znalazłem testu, który to potwierdza [21] |
| Timery, Nagle, HPET, wyłączanie usług | Bez zmian: placebo albo ryzyko |

## 7. Kolejność

1. Poprawka X3D, licznik FPS z pomiarem przed/po, paczka około 25 szybkich przełączników.
2. Karta NVIDIA: limit mocy, krzywa wentylatora, potem automatyczny undervolting.
3. Profile gier z ustawieniami sterownika NVIDIA.
4. Wentylatory płyty i temperatura procesora przez PawnIO.

Karty AMD i Intel wymagają osobnej obsługi i nie były sprawdzane.

## 8. Współpraca z innymi programami (28.12.2026)

### Zrobione (28.12.2026, opis: `docs/GAMING.md`)

1. **OBS: czy nagranie gubiło klatki.** Sekcja „Nagrania z OBS” na stronie licznika FPS.
2. **Czy anticheat wpuści do gry.** Sekcja na stronie „Gry i profile” [22, 23, 25–30].
3. **CapFrameX: zapis pomiaru FPS do pliku.** Przycisk „Zapisz klatki” przy pomiarze. Układ pliku sprawdzony w kodzie CapFrameX, nie w samym programie [31].
4. **Skróty zmieniające ustawienia karty.** Ikony na pulpicie: ciszej, więcej FPS, fabryczne.

### Nie ma sensu

- **Wczytywanie profili MSI Afterburnera.** Zapisuje krzywą napięcia jako ciąg bajtów, a NEXUS napięcia nie ustawia, więc wynik byłby inny. Ostrzeżenie, gdy działają oba programy, już jest.
- **HWiNFO jako źródło odczytów.** Darmowa wersja wyłącza udostępnianie po 12 godzinach [24], a NEXUS czyta czujniki sam.
- **Status albo bot na Discordzie.** Wystarczy wkleić obrazek z wynikiem.
- **Nakładka RTSS.** Mamy własną.
- **Podmiana plików DLSS w grach.** To podmiana plików gry, więc ryzyko z anticheatem.

## Źródła

Część to fora i poradniki. Liczby pochodzą z wyników wyszukiwania, nie zawsze z pełnego artykułu.

1. https://bitsum.com/amd-x3d-ccd-affinity/
2. https://windowsforum.com/news/amd-ryzen-dual-ccd-x3d-gaming-why-windows-balanced-power-plan-matters.449796/
3. https://github.com/GameTechDev/PresentMon
4. https://inventivehq.com/blog/gpu-power-limit-tokens-per-watt
5. https://devblogs.microsoft.com/performance-diagnostics/reduce-process-interference-with-task-manager-efficiency-mode/
6. https://docs.nvidia.com/nvapi/group__drsapi.html
7. https://en.gamegpu.com/news/igry/nvidia-reflex-proigryvaet-razblokirovannomu-fps-po-zaderzhke-vvoda-v-counter-strike-2
8. https://docs.nvidia.com/deploy/nvml-api/api/group__nvmlDeviceCommands.html
9. https://github.com/namazso/PawnIO
10. https://github.com/Rem0o/FanControl.Releases/issues/3877
11. https://github.com/Rem0o/FanControl.Releases/issues/4114
12. https://github.com/LibreHardwareMonitor/LibreHardwareMonitor
13. https://github.com/LibreHardwareMonitor/LibreHardwareMonitor/issues/1994, https://github.com/Rem0o/FanControl.Releases/issues/3307
14. https://www.shuttergroove.com/guides/pc-hardware/how-to-undervolt-rtx-5060-ti/, https://en.gamegpu.com/news/zhelezo/andervolting-videokarty-nvidia-geforce-rtx-5060-ti-snizil-temperaturu-hotspot-na-14-c
15. https://www.msi.com/blog/how-to-lower-cpu-temperature-and-improve-performance-for-amd-ryzen-7-9850x3d
16. https://github.com/lengmo23/RyzenPboStudio, https://github.com/sp00n/corecycler/releases
17. https://smoothfps.com/solutions/mpo, https://www.windowsdigitals.com/disable-mpo-multiplane-overlay-windows-11/
18. https://videocardz.com/newz/microsoft-advanced-shader-delivery-now-supported-by-around-75-pc-games
19. https://www.tomshardware.com/software/windows/microsoft-blocks-the-registry-hack-trick-that-unlocked-native-nvme-performance-on-windows-11
20. https://hexhardware.com/should-you-disable-memory-integrity-for-gaming/
21. https://nvprofileinspector.com/shader-cache/
22. https://www.ghacks.net/2025/08/07/call-of-duty-and-battlefield-6-require-secure-boot-and-tpm-2-0/
23. https://support.faceit.com/hc/en-us/articles/23117181142556
24. https://www.ghacks.net/2021/03/09/hwinfo64-7-00-split-into-free-and-commercial-versions/
25. https://esportsinsider.com/?p=215712 (FACEIT: Windows 11 od 14.10.2026, TPM 2.0 i Secure Boot dla wszystkich)
26. https://support.riotgames.com/riot/performance/vanguard-security-requirements
27. https://www.tomshardware.com/video-games/pc-gaming/riot-vanguard-adds-an-on-demand-mode-that-stops-anti-cheat-loading-at-boot-on-secured-windows-11-pcs
28. https://www.ea.com/en/games/battlefield/battlefield-6/news/get-ready-for-battlefield-6
29. https://support.activision.com/articles/trusted-platform-module-and-secure-boot
30. https://www.fortnite.com/news/new-fortnite-anti-cheat-pc-requirements-and-latest-legal-action
31. https://github.com/CXWorld/CapFrameX/blob/master/source/CapFrameX.Data/FileRecordInfo.cs
32. https://obsproject.com/kb/encoding-performance-troubleshooting
