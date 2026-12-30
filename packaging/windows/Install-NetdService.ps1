# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
#Requires -RunAsAdministrator
<#
.SYNOPSIS
Installs the privileged quantlinks netd daemon as a Windows SCM service.

.DESCRIPTION
Privileged work is confined to installation. Wintun is provisioned next to
netd.exe at install time (or embedded via the quantlinks-net-vpn/wintun-embed release
feature) so the runtime service never performs self-elevation or on-demand
driver installation.
#>
param(
    [string]$InstallDir = "$env:ProgramFiles\quantlinks",
    [string]$WintunDllPath = "$PSScriptRoot\wintun.dll",
    [string]$NetdExePath = "$PSScriptRoot\netd.exe",
    [string]$NetctlExePath = "$PSScriptRoot\netctl.exe",
    [string]$AccessExePath = "$PSScriptRoot\quantlinks-access.exe",
    [string]$DesktopExePath = "$PSScriptRoot\quantlinks-desktop.exe",
    [string]$MediaExePath = "$PSScriptRoot\quantlinks-media.exe",
    [string]$ServiceName = "quantlinks-netd",
    [switch]$NoShortcuts
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path -LiteralPath $NetdExePath -PathType Leaf)) {
    throw "netd.exe not found at $NetdExePath"
}
if (-not (Test-Path -LiteralPath $WintunDllPath -PathType Leaf)) {
    throw "Wintun DLL not found at $WintunDllPath; provision wintun.dll from the signed release archive at install time"
}

function Get-PeMachine([string]$Path) {
    $bytes = [System.IO.File]::ReadAllBytes($Path)
    if ($bytes.Length -lt 64) { throw "$Path is too small to be a PE binary" }
    $peOffset = [BitConverter]::ToInt32($bytes, 0x3C)
    if ($peOffset -lt 0 -or ($peOffset + 6) -ge $bytes.Length) { throw "$Path has an invalid PE offset" }
    if ($bytes[$peOffset] -ne 0x50 -or $bytes[$peOffset + 1] -ne 0x45) { throw "$Path is not a PE binary" }
    return [BitConverter]::ToUInt16($bytes, $peOffset + 4)
}

# Architecture-matched Wintun provisioning (x64 0x8664 or x86 0x014c).
$NetdMachine = Get-PeMachine $NetdExePath
$WintunMachine = Get-PeMachine $WintunDllPath
if ($NetdMachine -ne $WintunMachine) {
    throw ("wintun.dll PE machine 0x{0:X4} does not match netd.exe PE machine 0x{1:X4}" -f $WintunMachine, $NetdMachine)
}

$StateDir = Join-Path $InstallDir "state"
New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
New-Item -ItemType Directory -Force -Path $StateDir | Out-Null

function Copy-ProvisionedFile([string]$Source, [string]$Destination) {
    $sourcePath = [System.IO.Path]::GetFullPath($Source)
    $destinationPath = [System.IO.Path]::GetFullPath($Destination)
    if ($sourcePath -ieq $destinationPath) {
        return
    }
    Copy-Item -LiteralPath $Source -Destination $Destination -Force
}

# Provision the daemon binary, CLI, desktop shell, and Wintun driver at install time.
# The NSIS installer stages these files in InstallDir before invoking this script.
Copy-ProvisionedFile $NetdExePath (Join-Path $InstallDir "netd.exe")
if (Test-Path -LiteralPath $NetctlExePath -PathType Leaf) {
    Copy-ProvisionedFile $NetctlExePath (Join-Path $InstallDir "netctl.exe")
}
if (Test-Path -LiteralPath $AccessExePath -PathType Leaf) {
    Copy-ProvisionedFile $AccessExePath (Join-Path $InstallDir "quantlinks-access.exe")
}
if (Test-Path -LiteralPath $DesktopExePath -PathType Leaf) {
    Copy-ProvisionedFile $DesktopExePath (Join-Path $InstallDir "quantlinks-desktop.exe")
}
if (Test-Path -LiteralPath $MediaExePath -PathType Leaf) {
    Copy-ProvisionedFile $MediaExePath (Join-Path $InstallDir "quantlinks-media.exe")
}
Copy-ProvisionedFile $WintunDllPath (Join-Path $InstallDir "wintun.dll")
if (-not $NoShortcuts) {
    $shell = New-Object -ComObject WScript.Shell
    $desktopShortcut = $shell.CreateShortcut((Join-Path ([Environment]::GetFolderPath("CommonDesktopDirectory")) "quantlinks.lnk"))
    $desktopShortcut.TargetPath = Join-Path $InstallDir "quantlinks-desktop.exe"
    $desktopShortcut.Save()
}

$BinaryPath = "`"$InstallDir\netd.exe`" --headless --role headless-relay --state-dir `"$StateDir`""
$Existing = Get-Service -Name $ServiceName -ErrorAction SilentlyContinue
if ($null -ne $Existing) {
    Stop-Service -Name $ServiceName -Force -ErrorAction SilentlyContinue
    sc.exe delete $ServiceName | Out-Null
    Start-Sleep -Seconds 2
}

# SCM service creation; recovery restarts the daemon after crashes.
New-Service -Name $ServiceName `
    -BinaryPathName $BinaryPath `
    -DisplayName "quantlinks netd privileged node daemon" `
    -Description "Privileged quantlinks network daemon with local authority API" `
    -StartupType Automatic | Out-Null
sc.exe failure $ServiceName reset= 86400 actions= restart/5000/restart/10000/restart/30000 | Out-Null
sc.exe description $ServiceName "Privileged quantlinks node daemon" | Out-Null

Write-Output "Installed $ServiceName. Start with: Start-Service -Name $ServiceName"
