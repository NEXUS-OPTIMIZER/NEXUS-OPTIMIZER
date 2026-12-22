# Podpis cyfrowy i fałszywe alarmy antywirusów

## Dlaczego Windows ostrzega

NEXUS nie ma podpisu cyfrowego i ma mało pobrań. Każde nowe wydanie to dla Windows nieznany plik, który zaczyna bez reputacji [1]. Do tego program zmienia ustawienia systemu, czyli robi rzeczy podobne do tych, których szukają antywirusy.

To dwie różne sprawy:

- **SmartScreen**: niebieskie okno „System Windows ochronił ten komputer”. Dotyczy braku reputacji, nie wirusa.
- **Defender**: usuwa plik i podaje nazwę zagrożenia. Nazwa z końcówką `!ml` oznacza ocenę modelu, nie znany wirus.

## Co zostało usunięte z programu

| Było | Jest |
|---|---|
| Aktualizacja przez ukryty skrypt PowerShell | Zwykła zamiana pliku w Rust (`src/update.rs`) |
| `-ExecutionPolicy Bypass` | `RemoteSigned` |
| `nexus-sensors.exe` wypakowywany z wnętrza EXE i usuwany po użyciu | Osobny plik w wydaniu, używany tylko przy zgodnej sumie kontrolnej |
| `certutil` do sum kontrolnych, `cmd /C start` do stron | Funkcje Windows |

Wydania dostają też potwierdzenie pochodzenia z GitHuba. Sprawdza je `gh attestation verify <plik> -R NEXUS-OPTIMIZER/NEXUS-OPTIMIZER`.

Nie pakujemy ani nie zaciemniamy pliku EXE i nie prosimy nikogo o wyłączenie Defendera.

## Zgłoszenie fałszywego alarmu

Zgłasza autor programu: https://www.microsoft.com/wdsi/filesubmission, rodzaj „Software developer”. Konto Microsoft nie jest wymagane, ale pozwala śledzić wynik [2]. Potrzebna jest nazwa zagrożenia: Zabezpieczenia Windows → Ochrona przed wirusami → Historia ochrony.

Tekst do wklejenia:

> NEXUS Optimizer is an open source (MIT) Windows tuning tool written in Rust. The file is built by GitHub Actions from public source code: https://github.com/NEXUS-OPTIMIZER/NEXUS-OPTIMIZER. It changes registry values only after the user confirms each change, keeps the previous values and can undo them. It asks for administrator rights only for single, visible actions. It contains no packed or obfuscated code, does not disable Microsoft Defender and collects no data. We believe the detection is a false positive.

Zgłoszenie dotyczy konkretnego pliku. Nowe wydanie może wymagać nowego.

## Darmowy podpis: SignPath Foundation

Podpisuje otwarte projekty za darmo [3]. Decyzja należy do nich.

| Warunek | Stan |
|---|---|
| Licencja uznana przez OSI | MIT, gotowe |
| Budowanie w publicznym CI | GitHub Actions, gotowe |
| Wydany program z opisem | Gotowe |
| Odinstalowanie, ostrzeżenie przed zmianami | Gotowe |
| Weryfikacja dwuetapowa wszystkich osób z dostępem | Do włączenia na GitHubie |
| Strona „Code signing policy” z rolami i prywatnością | Do dodania po przyjęciu |
| Ręczne zatwierdzanie każdego wydania | Po przyjęciu |

Stan z grudnia 2026: projekt jest jeszcze za mało znany, żeby dostać darmowy podpis. Można zgłosić się ponownie, gdy będzie miał więcej gwiazdek, wzmianek (Reddit, YouTube, artykuły) i dłuższą historię.

Wniosek: https://signpath.org/apply

Microsoft Artifact Signing (od 9,99 USD miesięcznie) przyjmuje firmy z Unii, ale osoby prywatne tylko z USA i Kanady [4].

Sam podpis nie usuwa ostrzeżenia od razu. Microsoft pisze o kilku tygodniach i setkach instalacji, a droższy certyfikat EV już tego nie przyspiesza [1]. Reputacja zbiera się jednak wtedy dla wydawcy, więc kolejne wydania nie zaczynają od zera.

## Na co dzień

- Rzadsze, większe wydania. Każde nowe to od nowa nieznany plik, dopóki nie ma podpisu.
- Po wydaniu sprawdzić plik skanerem Defendera z włączoną ochroną chmurową.

## Źródła

1. https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation
2. https://www.microsoft.com/en-us/wdsi/filesubmission
3. https://signpath.org/terms.html
4. https://learn.microsoft.com/en-us/azure/artifact-signing/quickstart
