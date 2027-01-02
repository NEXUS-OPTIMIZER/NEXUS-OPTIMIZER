# Privacy policy

NEXUS Optimizer has no accounts, no telemetry and no analytics. Scan results, test results, settings and backups stay on your computer in `%APPDATA%\NEXUS-OPTIMIZER`. If you use OBS, the FPS page reads its newest logs on your computer to show lost frames; nothing from them is stored or sent.

The background watch on the Hidden miners page is off until you turn it on. It writes down which programs load the computer while nobody uses it and which ones go quiet when Task Manager opens: the program's file, its signature, its load and how long it lasted. It reads only the time since the keyboard or mouse was last used, never what was typed or clicked. The list (`load.json`) stays on your computer, is never part of a bug report or a configuration file, and the "Clear" button deletes it.

Like every connection to a server, the connections below show your IP address to that server. NEXUS adds no name, no computer details and no identifier; it introduces itself only as `NEXUS-OPTIMIZER`.

## Connections NEXUS makes by itself

| When | Server | Why | How to turn it off |
|---|---|---|---|
| At startup | GitHub (`api.github.com`, `github.com`) | Asks for the newest version and downloads it if there is one. Installing needs your confirmation or the "Automatic updates" option | Updates → "Check for new versions" (from version 0.8.2) |
| Once a week, a few minutes after the start | Your router, Cloudflare (`1.1.1.1`), your DNS server and Windows Update | The weekly check-up looks whether the internet and DNS work and whether Windows has updates waiting. It only reads and installs nothing | Updates → "Weekly check-up" |

## Connections you start

| What you use | Server |
|---|---|
| Speed test | The chosen server: Cloudflare, Clouvider, CESNET or the server of Kamil Szczepański |
| Ping, DNS and connection checks, Smart Scan and the check-up | Your router, public DNS servers such as Cloudflare and Google, and well-known sites such as Microsoft and Steam |
| Game ping test | Network locations close to the game's servers, or addresses you enter |
| Driver and Windows updates | Windows Update, run by Microsoft |
| Updating launchers | winget, run by Microsoft, and the publishers of those programs |
| Processor temperature in the portable version | GitHub, to download `nexus-sensors.exe` once |
| Links | Open in your browser |
| "Compare profiles" | Opens [techmaniachd.pl](https://www.techmaniachd.pl/p/en-pc-diagnostics-hwinfo.html?mode=nexus), a website by TechManiacHD that is not part of NEXUS, in your browser. NEXUS sends it nothing: you choose the logs to open there. Its author states that they are read only in your browser. The website shows ads and can set its own cookies |
| "Report a bug or idea" | GitHub, in your browser. The form holds what you wrote and, if you leave the option on, the technical details shown in the window: versions of NEXUS, Windows and drivers, the processor, graphics card and memory, and recent errors. NEXUS sends nothing itself: you submit the form, and the report is public |

These services have their own privacy policies: [GitHub](https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement), [Cloudflare](https://www.cloudflare.com/privacypolicy/), [Microsoft](https://privacy.microsoft.com/privacystatement).

Questions: [open an issue](https://github.com/NEXUS-OPTIMIZER/NEXUS-OPTIMIZER/issues).
