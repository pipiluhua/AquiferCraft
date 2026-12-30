param(
    [string]$Version = "0.2.0",
    [switch]$SkipBuild
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
$RepoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $RepoRoot

try {
    if (-not $SkipBuild) {
        Write-Host "[1/4] Building release binaries (offline GNU toolchain)..."
        cargo +stable-x86_64-pc-windows-gnu build --offline --release --bin aquifer-craft --bin aquifer-craft-cli
        if ($LASTEXITCODE -ne 0) {
            throw "Release build failed with exit code $LASTEXITCODE"
        }
    }

    $GuiExe = Join-Path $RepoRoot "target\release\aquifer-craft.exe"
    $CliExe = Join-Path $RepoRoot "target\release\aquifer-craft-cli.exe"
    if (-not (Test-Path $GuiExe) -or -not (Test-Path $CliExe)) {
        throw "Release binaries missing: $GuiExe or $CliExe"
    }

    Write-Host "[2/4] Running CLI numerical & sample parity checks..."
    & $CliExe check
    if ($LASTEXITCODE -ne 0) {
        throw "aquifer-craft-cli check failed with exit code $LASTEXITCODE"
    }

    $DistDir = Join-Path $RepoRoot "dist"
    $PkgName = "AquiferCraft-v$Version-windows-x86_64"
    $StageDir = Join-Path $DistDir "staging\$PkgName"
    $ZipPath = Join-Path $DistDir "$PkgName.zip"
    $ShaPath = "$ZipPath.sha256"

    Write-Host "[3/4] Staging portable package in $StageDir..."
    if (Test-Path (Join-Path $DistDir "staging")) {
        Remove-Item -Recurse -Force (Join-Path $DistDir "staging")
    }
    New-Item -ItemType Directory -Force -Path $StageDir | Out-Null
    New-Item -ItemType Directory -Force -Path (Join-Path $StageDir "docs") | Out-Null
    New-Item -ItemType Directory -Force -Path (Join-Path $StageDir "examples") | Out-Null

    Copy-Item $GuiExe $StageDir
    Copy-Item $CliExe $StageDir
    foreach ($f in @("README.md", "CHANGELOG.md", "LICENSE-MIT", "LICENSE-APACHE")) {
        $src = Join-Path $RepoRoot $f
        if (Test-Path $src) { Copy-Item $src $StageDir }
    }
    $ManualSrc = Join-Path $RepoRoot "docs\USER_MANUAL.md"
    if (Test-Path $ManualSrc) {
        Copy-Item $ManualSrc (Join-Path $StageDir "docs\USER_MANUAL.md")
    }
    $AssocSrc = Join-Path $RepoRoot "scripts\register_aqc_association.ps1"
    if (Test-Path $AssocSrc) {
        Copy-Item $AssocSrc (Join-Path $StageDir "register_aqc_association.ps1")
    }
    $FixturesDir = Join-Path $RepoRoot "tests\fixtures"
    if (Test-Path $FixturesDir) {
        Copy-Item (Join-Path $FixturesDir "*") (Join-Path $StageDir "examples") -Recurse
    }

    Write-Host "[4/4] Creating archive and SHA-256 checksum..."
    if (Test-Path $ZipPath) { Remove-Item -Force $ZipPath }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [System.IO.Compression.ZipFile]::CreateFromDirectory(
        $StageDir,
        $ZipPath,
        [System.IO.Compression.CompressionLevel]::Optimal,
        $true
    )
    Remove-Item -Recurse -Force (Join-Path $DistDir "staging")

    $Hash = (Get-FileHash -Algorithm SHA256 -Path $ZipPath).Hash.ToLowerInvariant()
    "$Hash  $PkgName.zip" | Set-Content -Encoding Ascii -Path $ShaPath
    $SizeMB = [Math]::Round(((Get-Item $ZipPath).Length / 1MB), 2)

    Write-Host "OK: $ZipPath ($SizeMB MB)"
    Write-Host "SHA256: $Hash"
} finally {
    Pop-Location
}
