# Code signing policy

**Status: NEXUS Optimizer releases are not signed yet.** We are applying to the SignPath Foundation. Until then, check `SHA256SUMS.txt` or the GitHub attestation:

```
gh attestation verify NEXUS-Optimizer-Setup.exe -R NEXUS-OPTIMIZER/NEXUS-OPTIMIZER
```

## Once the application is accepted

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org).

## Team

- Committers and reviewers: [crackahash](https://github.com/crackahash), [FRYTAg1](https://github.com/FRYTAg1)
- Approvers: [crackahash](https://github.com/crackahash)

## Rules

- Only files built by [GitHub Actions](https://github.com/NEXUS-OPTIMIZER/NEXUS-OPTIMIZER/actions) from this repository are signed: `nexus-optimizer.exe`, `nexus-sensors.exe` and `NEXUS-Optimizer-Setup.exe`.
- Every release is approved by hand.
- Everyone with write access uses multi-factor authentication.

## System changes and privacy

NEXUS changes Windows settings only after you confirm, keeps the previous values and can undo them. Changes that cannot be undone, such as deleted files, say so before they start. It can be removed in Settings → Apps.

See the [privacy policy](PRIVACY.md).
