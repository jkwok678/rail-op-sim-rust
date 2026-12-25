# Releasing Rail Ops Sim (macOS)

This document covers building the macOS app bundle locally, configuring Apple Developer ID signing and notarization in GitHub Actions, cutting a release tag, and verifying the `latest.json` update manifest.

## Building locally (no Apple Developer account required)

Without Apple signing credentials, `scripts/bundle-macos.sh` produces an ad-hoc signed `Rail Ops Sim.app` bundle using hardened runtime entitlements.

```sh
# Build release binary, bundle .app, create .dmg, .zip, SHA256SUMS.txt, and latest.json
./scripts/bundle-macos.sh --out dist --dmg --zip --manifest

# Build a universal binary (arm64 + x86_64; requires both rustup targets installed)
rustup target add aarch64-apple-darwin x86_64-apple-darwin
./scripts/bundle-macos.sh --universal --out dist --dmg --zip --manifest

# Re-package an existing binary without rebuilding
./scripts/bundle-macos.sh --skip-build --binary target/release/rail-app --out dist --dmg --manifest
```

The script automatically:
- validates [Info.plist](../packaging/macos/Info.plist) and [entitlements.plist](../packaging/macos/entitlements.plist) with `plutil -lint`,
- generates `Contents/Resources/AppIcon.icns` via [make-icon.sh](../packaging/macos/make-icon.sh) using stock macOS tools (`python3`, `sips`, `iconutil`),
- copies `LICENSE` into `Contents/Resources/` for GPL-3.0 compliance,
- signs the bundle with Developer ID (when `APPLE_SIGNING_IDENTITY` is set) or ad-hoc (`-`), and checks `codesign --verify --deep --strict`,
- creates `.dmg` (with an `Applications` symlink) and/or `.zip` archives, `SHA256SUMS.txt`, and `latest.json`.

For local testers opening an ad-hoc signed build downloaded from the web, macOS Gatekeeper may block launch until cleared manually (System Settings → Privacy & Security → Open Anyway, or `xattr -dr com.apple.quarantine "/Applications/Rail Ops Sim.app"`).

## GitHub Actions secrets for signing & notarization

[`.github/workflows/release.yml`](../.github/workflows/release.yml) works out of the box without secrets (producing ad-hoc signed builds). Once a paid Apple Developer account is available, add the following repository secrets to enable full Developer ID signing and Apple notarization:

### Code signing (required for Developer ID)

| Secret | Value |
|---|---|
| `APPLE_CERTIFICATE_P12` | Base64-encoded Developer ID Application `.p12` certificate (`base64 -i cert.p12 \| tr -d '\n'`) |
| `APPLE_CERTIFICATE_PASSWORD` | Password used when exporting the `.p12` |
| `APPLE_SIGNING_IDENTITY` | Optional. Exact identity string, e.g. `Developer ID Application: Your Name (TEAMID)`. Auto-detected from the `.p12` if omitted. |

### Notarization (choose one method)

**Option A — App Store Connect API key (recommended)**

| Secret | Value |
|---|---|
| `APPLE_NOTARY_KEY` | Base64-encoded `.p8` API key (`base64 -i AuthKey_XXXX.p8 \| tr -d '\n'`) |
| `APPLE_NOTARY_KEY_ID` | Key ID (e.g. `ABC1234567`) |
| `APPLE_NOTARY_ISSUER` | Issuer UUID from App Store Connect |

**Option B — Apple ID and app-specific password**

| Secret | Value |
|---|---|
| `APPLE_ID` | Apple ID email |
| `APPLE_TEAM_ID` | 10-character Apple Developer Team ID |
| `APPLE_APP_PASSWORD` | App-specific password generated at appleid.apple.com |

When notarization runs, `scripts/bundle-macos.sh` notarizes and staples both `Rail Ops Sim.app` (before packing the `.dmg`/`.zip`) and the final `.dmg`, then verifies them with `xcrun stapler validate` and `spctl --assess`.

## Cutting a release

1. Update `version` under `[workspace.package]` in [Cargo.toml](../Cargo.toml) (and run a build/check so `Cargo.lock` stays in sync).
2. Commit and push to `main`.
3. Tag the commit with a matching `v` prefix and push the tag:
   ```sh
   git tag v0.1.0
   git push origin v0.1.0
   ```
4. The `Release (macOS)` workflow verifies the tag matches `Cargo.toml`, builds a universal binary, signs/notarizes when secrets are present, uploads workflow artifacts, and publishes the GitHub Release with:
   - `Rail-Ops-Sim-<version>-macos-universal.dmg`
   - `Rail-Ops-Sim-<version>-macos-universal.zip`
   - `SHA256SUMS.txt`
   - `latest.json`

To test the workflow before tagging, run it manually via **Actions → Release (macOS) → Run workflow**.

## Update manifest (`latest.json`)

Every release uploads `latest.json` alongside the installers so users and future in-app update checks have a stable, verifiable metadata URL:

```json
{
  "app": "Rail Ops Sim",
  "bundle_id": "io.github.jkwok678.rail-op-sim",
  "version": "0.1.0",
  "tag": "v0.1.0",
  "platform": "macos",
  "arch": "universal",
  "minimum_macos": "12.0",
  "release_date": "2026-12-25T18:00:00Z",
  "release_url": "https://github.com/jkwok678/rail-op-sim-rust/releases/tag/v0.1.0",
  "notes_url": "https://github.com/jkwok678/rail-op-sim-rust/releases/tag/v0.1.0",
  "download_url": "https://github.com/jkwok678/rail-op-sim-rust/releases/download/v0.1.0/Rail-Ops-Sim-0.1.0-macos-universal.dmg",
  "sha256": "...",
  "signed": "developer-id",
  "notarized": true,
  "artifacts": [
    {
      "kind": "dmg",
      "filename": "Rail-Ops-Sim-0.1.0-macos-universal.dmg",
      "url": "https://github.com/jkwok678/rail-op-sim-rust/releases/download/v0.1.0/Rail-Ops-Sim-0.1.0-macos-universal.dmg",
      "sha256": "...",
      "size_bytes": 12345678
    }
  ]
}
```

Verify a downloaded archive against `SHA256SUMS.txt`:

```sh
shasum -a 256 -c SHA256SUMS.txt
```
