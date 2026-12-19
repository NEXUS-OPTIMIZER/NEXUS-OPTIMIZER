# FPS and frametime telemetry

The Performance Overlay uses the official **PresentMon 2.6.1** command-line capture tool for frame telemetry. It does not inject code into games. PresentMon collects presentation events through Windows ETW.

## First use

When the overlay is enabled, NEXUS downloads the x64 PresentMon executable from the official GameTechDev/PresentMon GitHub release. The downloaded file is accepted only when its SHA-256 equals the pinned release digest:

`809c339627136cb618b1c702a330045614d90bed42a9a4c74f0d817d8142845a`

The verified executable is stored under `%LOCALAPPDATA%\NEXUS-Optimizer\tools\PresentMon-2.6.1-x64.exe`. Frame capture CSV data is temporary and stored under `%LOCALAPPDATA%\NEXUS-Optimizer\telemetry\`; NEXUS removes the capture file when the overlay capture worker exits.

## Metrics

- **FPS**: calculated from the mean of the most recent up to 180 frame intervals.
- **Frametime**: mean frame interval in milliseconds.
- **1% low**: reciprocal of the 99th-percentile frame interval, expressed as FPS.
- **Target process**: the foreground process is selected automatically. If the overlay itself receives focus, the last selected process is retained while it remains running.

NEXUS prefers PresentMon's `MsBetweenDisplayChange` data and falls back to `MsBetweenPresents` if display-change timing is unavailable. The latter is a presented-frame metric, not a guarantee of display scanout timing.

## Limitations

- Windows-only. PresentMon relies on Windows ETW; capture availability can depend on Windows permissions and system policy.
- If PresentMon exits unexpectedly, the overlay reports the problem instead of repeatedly spawning a failing capture process. Restart the overlay to retry.
- The overlay does not inject into games and does not promise to work with every protected or unusual presentation path.
- The telemetry tool is downloaded from the upstream release at first use, not bundled into the NEXUS executable.

## Upstream

PresentMon is maintained by Intel / GameTechDev:
https://github.com/GameTechDev/PresentMon

PresentMon 2.6.1 release:
https://github.com/GameTechDev/PresentMon/releases/tag/v2.6.1

PresentMon is distributed under the MIT License. See `THIRD_PARTY_NOTICES.md`.
