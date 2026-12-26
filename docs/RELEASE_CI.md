# Guía de CI y Releases automáticos en GitHub

Este repositorio incluye los workflows `.github/workflows/ci.yml` y `.github/workflows/release.yml` para validar cada cambio y publicar binarios multiplataforma de **Jin Agent (`jin`)** en **GitHub Releases**.

## 1. Subir el proyecto a tu GitHub

```bash
git init
git add .
git commit -m "feat: Jin Agent pure Rust workspace and GitHub CI/Release"
git branch -M main
git remote add origin https://github.com/JINROO1/Jin-Agent.git
git push -u origin main
```

> Nota: `target/` ya está incluido en `.gitignore` para evitar subir artefactos locales de compilación.

## 2. Qué ejecuta el CI (`.github/workflows/ci.yml`)

Se dispara automáticamente en cada `push` o `pull_request` hacia `main` o `master` (y manualmente desde **Actions → CI → Run workflow**):

- **`Check & Lint` (`ubuntu-latest`)**:
  - `cargo check --workspace --all-targets --locked`
  - `cargo clippy --workspace --all-targets --locked`
- **`Test & CLI Smoke` (matriz `ubuntu-latest`, `macos-latest`, `windows-latest`)**:
  - `cargo test --workspace --locked` (las 29+ pruebas unitarias y asíncronas de los crates)
  - `cargo build --locked -p jin-cli`
  - Pruebas de humo sobre `jin` (`--version`, `--help`, `providers`, `tools`, `-p` con `local-echo`, y `--mode rpc`)

## 3. Cómo se crea y actualiza el Release en GitHub (`.github/workflows/release.yml`)

### Automático en cada `push` a `main` / `master` (activo por defecto)

Cada vez que haces `git push origin main` (o `master`), el workflow:
1. Lee la versión de `Cargo.toml` (por ejemplo `v0.91.0`).
2. Compila en paralelo los binarios `--release` para las 6 plataformas.
3. Actualiza el tag `vX.Y.Z` al último commit, genera `SHA256SUMS.txt` y crea o actualiza automáticamente el **GitHub Release** marcado como `latest` (reemplazando los artefactos anteriores con la nueva compilación).

> Para publicar una nueva versión separada (sin sobrescribir la anterior), sube la versión en `Cargo.toml` o crea un tag `v*`:

### Opción alternativa — Tag de versión o ejecución manual

```bash
git tag v0.92.0
git push origin v0.92.0
```

O manualmente desde **Actions → Release → Run workflow** (opcionalmente indicando el tag; si lo dejas vacío toma la versión de `Cargo.toml` con prefijo `v`).

### Artefactos generados automáticamente

El job `build` compila con `--release --locked` y empaqueta:

- `jin-vX.Y.Z-x86_64-unknown-linux-musl.tar.gz`
- `jin-vX.Y.Z-x86_64-unknown-linux-gnu.tar.gz`
- `jin-vX.Y.Z-aarch64-unknown-linux-gnu.tar.gz`
- `jin-vX.Y.Z-x86_64-apple-darwin.tar.gz`
- `jin-vX.Y.Z-aarch64-apple-darwin.tar.gz`
- `jin-vX.Y.Z-x86_64-pc-windows-msvc.zip`
- `SHA256SUMS.txt` (archivo combinado con las sumas SHA-256 de todos los paquetes)

El job `release` crea automáticamente el Release en GitHub con `softprops/action-gh-release@v2` usando el permiso `contents: write` incluido en el workflow (no necesitas configurar tokens adicionales).

## 4. Probar la instalación directa desde tu GitHub

Una vez publicado al menos un release (por ejemplo `v0.91.0`), cualquiera podrá instalar `jin` directamente con:

```bash
curl -fsSL https://raw.githubusercontent.com/JINROO1/Jin-Agent/main/install.sh | bash
```

En Windows PowerShell:

```powershell
irm https://raw.githubusercontent.com/JINROO1/Jin-Agent/main/install.ps1 | iex
```

O compilar directamente desde GitHub con Cargo:

```bash
cargo install --git https://github.com/JINROO1/Jin-Agent.git --locked jin-cli
```
