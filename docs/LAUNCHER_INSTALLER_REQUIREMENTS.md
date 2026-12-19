# Launcher and Installer Decisions

Status: approved product requirements; implementation pending.

## Decisions

- The Windows installer is per-user by default. It should install under the current user's profile and avoid requiring administrator privileges for normal installation and updates.
- The installer must offer optional Desktop and Start Menu shortcuts.
- The installer must register a normal Windows uninstall entry and provide a clean uninstall flow.
- User settings and recovery backups must not be silently deleted during an update. During uninstall, the user should be offered a clear choice about retaining or removing user data.
- The installer should install the launcher as the primary entry point and the optimizer application as its managed payload.

## Launcher startup preference

- On the first launcher start, ask whether the launcher should start automatically with Windows.
- Persist the user's choice.
- Provide a way to change the preference later.
- Do not silently enable startup without the user's consent.

## Update flow

1. Start the launcher.
2. Check the latest published release.
3. Download the matching application build.
4. Verify the downloaded executable against the published SHA-256 checksum.
5. Keep a recoverable copy of the currently installed application.
6. Replace the application only after verification succeeds.
7. Launch the optimizer after a successful update or when the installed version is current.
8. If installation/replacement fails, restore the previous executable and verify the restored file.
9. Never execute an unverified download.

## Scope constraints

- Keep the launcher separate from the main optimizer executable.
- Preserve existing optimizer settings, backups, and user data across updates.
- Do not add unrelated optimizer modules as part of this work.
- These are approved requirements, not a claim that the launcher or installer has already been implemented.
