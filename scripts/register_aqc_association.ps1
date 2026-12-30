<#
.SYNOPSIS
    Register or unregister the `.aqc` file association (per-user HKCU, zero admin rights)
    and optional Start Menu shortcut for portable AquiferCraft builds.
.EXAMPLE
    powershell -ExecutionPolicy Bypass -File .\register_aqc_association.ps1
    powershell -ExecutionPolicy Bypass -File .\register_aqc_association.ps1 -CreateStartMenuShortcut
    powershell -ExecutionPolicy Bypass -File .\register_aqc_association.ps1 -Unregister
#>
param(
    [string]$ExePath = "",
    [switch]$CreateStartMenuShortcut,
    [switch]$Unregister
)

$ErrorActionPreference = "Stop"

$ProgId = "AquiferCraft.Project"
$ExtKey = "HKCU:\Software\Classes\.aqc"
$ProgKey = "HKCU:\Software\Classes\$ProgId"
$StartMenuLnk = Join-Path ([Environment]::GetFolderPath("Programs")) "AquiferCraft.lnk"

if ($Unregister) {
    if (Test-Path $ExtKey) { Remove-Item -Recurse -Force $ExtKey }
    if (Test-Path $ProgKey) { Remove-Item -Recurse -Force $ProgKey }
    if (Test-Path $StartMenuLnk) { Remove-Item -Force $StartMenuLnk }
    Write-Host "Unregistered .aqc association and Start Menu shortcut (HKCU)."
    exit 0
}

if ([string]::IsNullOrWhiteSpace($ExePath)) {
    $candidates = @(
        (Join-Path $PSScriptRoot "aquifer-craft.exe"),
        (Join-Path (Split-Path -Parent $PSScriptRoot) "aquifer-craft.exe"),
        (Join-Path (Split-Path -Parent $PSScriptRoot) "target\release\aquifer-craft.exe")
    )
    foreach ($c in $candidates) {
        if (Test-Path $c) {
            $ExePath = (Resolve-Path $c).Path
            break
        }
    }
}

if ([string]::IsNullOrWhiteSpace($ExePath) -or -not (Test-Path $ExePath)) {
    throw "Could not locate aquifer-craft.exe. Pass -ExePath <full path to aquifer-craft.exe>."
}

New-Item -Path $ExtKey -Force | Out-Null
Set-ItemProperty -Path $ExtKey -Name "(Default)" -Value $ProgId

New-Item -Path "$ProgKey\DefaultIcon" -Force | Out-Null
New-Item -Path "$ProgKey\shell\open\command" -Force | Out-Null
Set-ItemProperty -Path $ProgKey -Name "(Default)" -Value "AquiferCraft Hydrogeology Project"
Set-ItemProperty -Path "$ProgKey\DefaultIcon" -Name "(Default)" -Value "`"$ExePath`",0"
Set-ItemProperty -Path "$ProgKey\shell\open\command" -Name "(Default)" -Value "`"$ExePath`" `"%1`""

if ($CreateStartMenuShortcut) {
    $ws = New-Object -ComObject WScript.Shell
    $sc = $ws.CreateShortcut($StartMenuLnk)
    $sc.TargetPath = $ExePath
    $sc.WorkingDirectory = Split-Path -Parent $ExePath
    $sc.Description = "AquiferCraft Hydrogeology Workbench"
    $sc.Save()
    Write-Host "Created Start Menu shortcut: $StartMenuLnk"
}

Write-Host "Registered .aqc file association -> $ExePath"
Write-Host "Double-clicking any .aqc file will now open directly in AquiferCraft."
