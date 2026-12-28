# Guía de CI Secuencial, Releases, SBOM y Empaquetado

Este repositorio implementa una **cadena de CI estrictamente secuencial e independiente por paquete** en `.github/workflows/`. Cada workflow empaqueta **un único artefacto** y se dispara **únicamente cuando finaliza con éxito (`workflow_run` → `conclusion == 'success'`)** el paso anterior, evitando paralelismo entre compilaciones de paquetes.

---

## Cadena Secuencial de Workflows (01 → 13)

| Orden | Archivo de Workflow | Nombre (`name:`) | Activador (`after:`) | Artefacto / Salida |
| :---: | :--- | :--- | :--- | :--- |
| **01** | `.github/workflows/ci.yml` | `01 - CI Check & Tests` | `push` (`main`, `master`, `v*`), `pull_request`, manual | `cargo check`, `clippy`, `cargo test --workspace`, `npm run lint`, `npm run test:desktop`, `jin-desktop-host` tests, CLI smoke tests |
| **02** | `.github/workflows/pkg-cli-linux-x86_64-gnu.yml` | `02 - Package CLI Linux x86_64 GNU` | Al completar con éxito **01** | `jin-v*-x86_64-unknown-linux-gnu.tar.gz` + `.sha256` |
| **03** | `.github/workflows/pkg-cli-linux-x86_64-musl.yml` | `03 - Package CLI Linux x86_64 MUSL` | Al completar con éxito **02** | `jin-v*-x86_64-unknown-linux-musl.tar.gz` + `.sha256` |
| **04** | `.github/workflows/pkg-cli-linux-aarch64-gnu.yml` | `04 - Package CLI Linux aarch64 GNU` | Al completar con éxito **03** | `jin-v*-aarch64-unknown-linux-gnu.tar.gz` + `.sha256` |
| **05** | `.github/workflows/pkg-cli-termux-aarch64-musl.yml` | `05 - Package CLI Termux aarch64 MUSL` | Al completar con éxito **04** | `jin-v*-aarch64-unknown-linux-musl.tar.gz` + `.sha256` (**Termux/Android** estático) |
| **06** | `.github/workflows/pkg-cli-macos-universal.yml` | `06 - Package CLI macOS Universal` | Al completar con éxito **05** | `jin-v*-aarch64-apple-darwin.tar.gz` & `jin-v*-x86_64-apple-darwin.tar.gz` + `.sha256` |
| **07** | `.github/workflows/pkg-cli-windows-x86_64.yml` | `07 - Package CLI Windows x86_64` | Al completar con éxito **06** | `jin-v*-x86_64-pc-windows-msvc.zip` + `.sha256` |
| **08** | `.github/workflows/pkg-desktop-linux-deb.yml` | `08 - Package Desktop Linux DEB` | Al completar con éxito **07** | Instalador **Jin Desktop (Tauri v2)** `.deb` (`x86_64` Linux) + `.sha256` |
| **09** | `.github/workflows/pkg-desktop-linux-rpm.yml` | `09 - Package Desktop Linux RPM` | Al completar con éxito **08** | Instalador **Jin Desktop (Tauri v2)** `.rpm` (`x86_64` Fedora/RHEL/openSUSE) + `.sha256` |
| **10** | `.github/workflows/pkg-desktop-linux-appimage.yml` | `10 - Package Desktop Linux AppImage` | Al completar con éxito **09** | Paquete portable **Jin Desktop (Tauri v2)** `.AppImage` + `.sha256` |
| **11** | `.github/workflows/pkg-desktop-macos-dmg.yml` | `11 - Package Desktop macOS Universal DMG` | Al completar con éxito **10** | Instalador universal **Jin Desktop (Tauri v2)** `.dmg` + `.app.tar.gz` + `.sha256` |
| **12** | `.github/workflows/pkg-desktop-windows-installer.yml` | `12 - Package Desktop Windows MSI & NSIS` | Al completar con éxito **11** | Instaladores **Jin Desktop (Tauri v2)** `.msi` y NSIS `.exe` + `.sha256` |
| **13** | `.github/workflows/release-publish.yml` | `13 - Finalize Release, Checksums & SBOM` | Al completar con éxito **12** | Recopila todos los artefactos (02–12), genera `SHA256SUMS.txt` y `sbom-spdx.json`, sincroniza tag y publica GitHub Release |

> Además, `.github/workflows/jin-review.yml` se mantiene dedicado a Pull Requests para ejecutar auditoría de *diffs* con `jin review`.
> Cada workflow `02`–`13` incluye también `workflow_dispatch` para poder ejecutar manualmente un paquete puntual en caso de mantenimiento.

---

## Requisitos de compilación por paquete

- **CLI / TUI (`jin`)**:
  - `musl`: `musl-tools`, `musl-dev`
  - `aarch64-gnu`: `gcc-aarch64-linux-gnu`
- **Jin Desktop (Tauri v2 — Linux `.deb` / `.rpm` / `.AppImage`)**:
  - `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`, `libssl-dev`, `patchelf`, `desktop-file-utils`, `xdg-utils`, y para `.rpm`: `rpm`, `cpio`, `zstd`; para `.AppImage`: `libfuse2` / `squashfs-tools`.
  - Iconos completos configurados en `jin-desktop/src-tauri/icons/` (`32x32.png`, `128x128.png`, `128x128@2x.png`, `icon.icns`, `icon.ico`).
  - `jin-desktop/src-tauri` está excluido del workspace raíz en `Cargo.toml` (`exclude = ["jin-desktop/src-tauri"]`) para que el workspace puro Rust (`jin-cli`, `jin-desktop-host`, etc.) no exija WebKit2GTK.

## Empaquetado local de Jin Desktop (`.rpm`, `.deb`, `.AppImage`)

```bash
npm run build
cd jin-desktop && npx @tauri-apps/cli build --bundles deb,rpm
```

Los instaladores generados se guardan en `jin-desktop/src-tauri/target/release/bundle/`.

## Verificación de integridad de descargas

```bash
sha256sum -c SHA256SUMS.txt --ignore-missing
```

## Plantillas de distribución (`packaging/`)

- `packaging/homebrew/jin.rb` — Homebrew (macOS / Linux)
- `packaging/scoop/jin.json` — Scoop (Windows)
- `packaging/aur/PKGBUILD` — Arch User Repository (AUR)
- `packaging/nix/flake.nix` — Nix Flake
- `packaging/termux/build.sh` — Helper para Termux (Android)

## Fixtures de API para pruebas en CI (`fixtures/api/`)

- `openai_sse.txt`
- `anthropic_sse.txt`
- `gemini_sse.txt`
- `ollama_json.txt`
