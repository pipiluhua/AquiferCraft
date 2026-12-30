<#
.SYNOPSIS
    Build AquiferCraft Windows portable ZIP and (if Inno Setup ISCC.exe is installed)
    compile the Windows `.exe` installer with `.aqc` file association.
.EXAMPLE
    powershell -ExecutionPolicy Bypass -File .\scripts\build_windows_installer.ps1
    powershell -ExecutionPolicy Bypass -File .\scripts\build_windows_installer.ps1 -Version 0.2.0 -SkipBuild
#>
param(
    [string]$Version = "0.2.0",
    [switch]$SkipBuild,
    [string]$CodeSignPfx = "",
    [string]$CodeSignPassword = "",
    [string]$TimestampUrl = "http://timestamp.digicert.com"
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
$RepoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $RepoRoot

try {
    $PkgScript = Join-Path $PSScriptRoot "package_windows_portable.ps1"
    if ($SkipBuild) {
        & $PkgScript -Version $Version -SkipBuild
    } else {
        & $PkgScript -Version $Version
    }
    if ($LASTEXITCODE -ne 0) {
        throw "Portable packaging failed with exit code $LASTEXITCODE"
    }

    # Optional Authenticode signing of release binaries before wrapping installer
    if (-not [string]::IsNullOrWhiteSpace($CodeSignPfx) -and (Test-Path $CodeSignPfx)) {
        $signtool = Get-Command signtool.exe -ErrorAction SilentlyContinue
        if ($null -eq $signtool) {
            Write-Warning "signtool.exe not found in PATH; skipping Authenticode code signing."
        } else {
            foreach ($bin in @("target\release\aquifer-craft.exe", "target\release\aquifer-craft-cli.exe")) {
                & $signtool.Source sign /f $CodeSignPfx /p $CodeSignPassword /fd SHA256 /tr $TimestampUrl /td SHA256 $bin
                if ($LASTEXITCODE -ne 0) { throw "signtool failed for $bin" }
            }
        }
    }

    # Compile Inno Setup installer if ISCC.exe is available on this host
    $iscc = Get-Command ISCC.exe -ErrorAction SilentlyContinue
    if ($null -eq $iscc) {
        foreach ($cand in @(
            "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
            "${env:ProgramFiles}\Inno Setup 6\ISCC.exe",
            "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
        )) {
            if (Test-Path $cand) { $iscc = Get-Item $cand; break }
        }
    }

    $IssPath = Join-Path $RepoRoot "installer\AquiferCraft.iss"
    if ($null -ne $iscc) {
        $isccExe = if ($iscc -is [System.Management.Automation.CommandInfo]) { $iscc.Source } else { $iscc.FullName }
        Write-Host "[Installer] Compiling Inno Setup installer via $isccExe..."
        & $isccExe "/DMyAppVersion=$Version" $IssPath
        if ($LASTEXITCODE -ne 0) {
            throw "ISCC.exe failed with exit code $LASTEXITCODE"
        }
        $SetupExe = Join-Path $RepoRoot "dist\AquiferCraft-v$Version-windows-x86_64-setup.exe"
        if (Test-Path $SetupExe) {
            $Hash = (Get-FileHash -Algorithm SHA256 -Path $SetupExe).Hash.ToLowerInvariant()
            "$Hash  AquiferCraft-v$Version-windows-x86_64-setup.exe" | Set-Content -Encoding Ascii -Path "$SetupExe.sha256"
            Write-Host "OK Installer: $SetupExe"
            Write-Host "SHA256: $Hash"
        }
    } else {
        Write-Host "[Installer] Inno Setup (ISCC.exe) is not installed on this machine."
        Write-Host "  - Portable ZIP is ready in dist\AquiferCraft-v$Version-windows-x86_64.zip (includes register_aqc_association.ps1)."
        Write-Host "  - Install Inno Setup 6 and re-run this script to generate dist\AquiferCraft-v$Version-windows-x86_64-setup.exe."
    }
} finally {
    Pop-Location
}
