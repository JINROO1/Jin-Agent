param(
  [string]$Repo = $(if ($env:JIN_REPO) { $env:JIN_REPO } else { "JINROO1/Jin-Agent" }),
  [string]$Version = $(if ($env:JIN_VERSION) { $env:JIN_VERSION } else { "latest" }),
  [string]$InstallDir = $(if ($env:JIN_INSTALL_DIR) { $env:JIN_INSTALL_DIR } else { Join-Path $env:LOCALAPPDATA "Programs\jin\bin" })
)

$ErrorActionPreference = "Stop"

if ([string]::IsNullOrWhiteSpace($Repo) -or $Repo -notmatch "^[^/]+/[^/]+$") {
  throw 'Formato invalido para -Repo / $env:JIN_REPO. Usa owner/repo (por ejemplo "JINROO1/Jin-Agent").'
}

if ($Version -eq "latest") {
  $release = Invoke-RestMethod -Uri "https://api.github.com/repos/$Repo/releases/latest"
  $Tag = $release.tag_name
} else {
  $Tag = $Version
}

$Target = "x86_64-pc-windows-msvc"
$Archive = "jin-$Tag-$Target.zip"
$BaseUrl = "https://github.com/$Repo/releases/download/$Tag"
$TmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("jin-install-" + [Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $TmpDir | Out-Null

try {
  $ZipPath = Join-Path $TmpDir $Archive
  Write-Host "Descargando Jin Agent $Tag ($Target) desde $Repo..."
  Invoke-WebRequest -Uri "$BaseUrl/$Archive" -OutFile $ZipPath

  try {
    $SumsPath = Join-Path $TmpDir "SHA256SUMS.txt"
    Invoke-WebRequest -Uri "$BaseUrl/SHA256SUMS.txt" -OutFile $SumsPath
    $Line = Get-Content $SumsPath | Where-Object { $_ -match [regex]::Escape($Archive) } | Select-Object -First 1
    if ($Line) {
      $Expected = ($Line -split "\s+")[0].ToLower()
      $Actual = (Get-FileHash $ZipPath -Algorithm SHA256).Hash.ToLower()
      if ($Expected -ne $Actual) {
        throw "Verificacion SHA-256 fallida para $Archive"
      }
      Write-Host "SHA-256 verificado correctamente."
    }
  } catch {
    Write-Warning "No se pudo verificar SHA256SUMS.txt: $_"
  }

  $ExtractDir = Join-Path $TmpDir "extract"
  Expand-Archive -Path $ZipPath -DestinationPath $ExtractDir -Force
  New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
  Copy-Item (Join-Path $ExtractDir "jin.exe") (Join-Path $InstallDir "jin.exe") -Force

  $UserPath = [Environment]::GetEnvironmentVariable("Path", "User")
  if ($UserPath -notlike "*$InstallDir*") {
    [Environment]::SetEnvironmentVariable("Path", "$UserPath;$InstallDir", "User")
    Write-Host "Se agrego $InstallDir al PATH del usuario. Reinicia tu terminal."
  }

  Write-Host "Jin Agent instalado en $(Join-Path $InstallDir 'jin.exe')"
  & (Join-Path $InstallDir "jin.exe") --version
} finally {
  Remove-Item -Recurse -Force $TmpDir -ErrorAction SilentlyContinue
}
