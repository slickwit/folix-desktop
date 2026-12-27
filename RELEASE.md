# Folix Desktop Release & Auto-Updater Guide

Folix Desktop uses `tauri-plugin-updater` and `tauri-plugin-process` to deliver signed in-app updates via GitHub Releases (`latest.json`).

Local unsigned builds (`pnpm build`, `cargo check`, `cargo test`, and `pnpm tauri build`) succeed **without** private signing keys on disk because `createUpdaterArtifacts` is set to `false` in `src-tauri/tauri.conf.json`.

---

## 1. Generate Signing Keys (One-Time Setup)

Keep the private key strictly offline / inside CI secrets — **never commit it to Git**.

```bash
pnpm tauri signer generate -w ~/.tauri/folix-desktop.key
```

This outputs:

- `~/.tauri/folix-desktop.key` — **private key** (secret)
- `~/.tauri/folix-desktop.key.pub` — **public key** (safe to commit)

## 2. Configure the Public Key & Update Endpoint

Open `src-tauri/tauri.conf.json` and update `plugins.updater`:

```json
"plugins": {
  "updater": {
    "pubkey": "<PASTE_CONTENTS_OF_folix-desktop.key.pub>",
    "endpoints": [
      "https://github.com/slickwit/folix-desktop/releases/latest/download/latest.json"
    ],
    "windows": {
      "installMode": "passive"
    }
  }
}
```

_(Replace `slickwit/folix-desktop` with your actual release repository if different.)_

## 3. Environment Variables for Signed Releases

Set these secrets in your CI pipeline (e.g. GitHub Actions Secrets) or local release shell:

| Variable                             | Description                                                |
| ------------------------------------ | ---------------------------------------------------------- |
| `TAURI_SIGNING_PRIVATE_KEY`          | Contents of `~/.tauri/folix-desktop.key` (or path to file) |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | Password protecting the private key (empty string if none) |

## 4. Build Commands

- **Local unsigned dev installer:**
    ```bash
    pnpm tauri build
    ```
- **Signed release with updater artifacts (`.sig` files):**
    ```bash
    pnpm tauri build --config src-tauri/tauri.release.conf.json
    ```

`tauri.release.conf.json` overrides `bundle.createUpdaterArtifacts` to `true`, generating signed updater bundles for Windows (NSIS) and macOS (`.app.tar.gz` + `.sig`).

## 5. GitHub Releases `latest.json` Manifest

Upload `latest.json` alongside your release artifacts on GitHub Releases (`releases/latest/download/latest.json`):

```json
{
    "version": "0.4.0",
    "notes": "Daily counter closeout (X-Read), safe local backup restore, and in-app updater.",
    "pub_date": "2026-12-27T00:00:00Z",
    "platforms": {
        "windows-x86_64": {
            "signature": "<CONTENTS_OF_NSIS_SETUP_EXE_SIG>",
            "url": "https://github.com/slickwit/folix-desktop/releases/download/v0.4.0/Folix.Desktop_0.4.0_x64-setup.exe"
        },
        "darwin-aarch64": {
            "signature": "<CONTENTS_OF_APP_TAR_GZ_SIG>",
            "url": "https://github.com/slickwit/folix-desktop/releases/download/v0.4.0/Folix.Desktop_aarch64.app.tar.gz"
        },
        "darwin-x86_64": {
            "signature": "<CONTENTS_OF_APP_TAR_GZ_SIG>",
            "url": "https://github.com/slickwit/folix-desktop/releases/download/v0.4.0/Folix.Desktop_x64.app.tar.gz"
        }
    }
}
```
