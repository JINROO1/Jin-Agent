# Guía de CI, Releases, SBOM y Empaquetado

Este repositorio incluye los workflows `.github/workflows/ci.yml`, `.github/workflows/release.yml` y `.github/workflows/jin-review.yml`, además de plantillas de empaquetado en `packaging/` y *fixtures* de API en `fixtures/api/`.

## Workflows incluidos

1. **`ci.yml`**: ejecuta `cargo check`, `clippy`, `cargo test --workspace --locked` y smoke tests en Linux, macOS y Windows.
2. **`release.yml`**: compila en cada `push` a `main`/`master`, tag `v*` o ejecución manual los binarios `--release` para:
   - `x86_64-unknown-linux-gnu`
   - `x86_64-unknown-linux-musl`
   - `aarch64-unknown-linux-gnu`
   - `aarch64-unknown-linux-musl` (nativo en `ubuntu-24.04-arm`, compatible con **Termux/Android**)
   - `aarch64-apple-darwin` & `x86_64-apple-darwin` (universal)
   - `x86_64-pc-windows-msvc`
   Además genera **`SHA256SUMS.txt`** y **`sbom-spdx.json`** (Software Bill of Materials SPDX-2.3).
3. **`jin-review.yml`**: workflow reutilizable para auditar Pull Requests con `jin review`.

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
