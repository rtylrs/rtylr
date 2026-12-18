# RTYLR Desktop

The RTYLR Portal and POS as one native desktop app, built with
[GPUI](https://github.com/zed-industries/zed) through
[GPUI Kit](https://gpui-kit.com). It runs on macOS, Windows and Linux and
replaces the Tauri POS app (`clients/pos`). The web Portal (`clients/app`) is
unchanged; public surfaces (customer menu, careers, SSO, landing) stay on the web.

See [AGENTS.md](AGENTS.md) for the code layout and conventions.

## Prerequisites

- Rust stable and Node.js 22 (for generating the contracts).
- Linux: `libxkbcommon`, `libxkbcommon-x11`, `wayland`, `vulkan` loader, `fontconfig`,
  `freetype`, `libxcb`, `alsa`, `libudev` and `openssl` development packages.

## Build and run

```sh
make -C voxie generate          # from the repo root; the API client is generated from it
cd clients/desktop
cargo run -p rtylr-desktop      # binary: rtylr
```

`RTYLR_API_URL` overrides the API server (default `https://api.voxire.com`).
Settings and the session live in the OS config directory under `rtylr/`; the
session token is kept in the OS keychain on macOS and Windows and in a
user-only file on Linux.

Debug builds also accept `RTYLR_PREVIEW=1` (open the shell as a synthetic
owner without a session), `RTYLR_ROUTE=/erp/products` and `RTYLR_LANG=ar`.
`scripts/screenshot.sh <route> <out.png> [lang]` renders a route on a private
Xvfb display for visual checks.

## Checks

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

CI runs these in `.github/workflows/desktop.yml`.

## Releases

Run the **Desktop Release** workflow. It builds signed installers with
`cargo-packager` (`.dmg`/`.app.tar.gz`, NSIS/MSI, AppImage/deb), writes
`latest.json` and publishes to `https://pos-downloads.rtylr.com` with the same
minisign key, S3 bucket and Cloudflare Pages project the Tauri POS used.

The app checks `latest.json` on startup in release builds, downloads the build
for its platform, verifies its minisign signature against the embedded public
key, and installs it only after the person confirms. Bump `version` in
`Cargo.toml` above the currently published version before releasing.

## Known limitations

- Sign-in is email and password. Accounts that only use Google sign-in need to
  set a password on the web first; MFA enrollment and other browser flows open
  the web Portal.
- Card and QR payments in the POS remain operator-attested, as in the Tauri
  POS (see `clients/pos/README.md`).
