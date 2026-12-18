#Requires -RunAsAdministrator
<#
.SYNOPSIS
Installs the privileged quantlinks netd daemon as a Windows SCM service.

.DESCRIPTION
Privileged work is confined to installation. Wintun is provisioned next to
netd.exe at install time so the runtime service never performs self-elevation
or on-demand driver installation.
#>
param(
    [string]$InstallDir = "$env:ProgramFiles\quantlinks",
    [string]$WintunDllPath = "$PSScriptRoot\wintun.dll",
    [string]$NetdExePath = "$PSScriptRoot\netd.exe",
    [string]$ServiceName = "quantlinks-netd"
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path -LiteralPath $NetdExePath -PathType Leaf)) {
    throw "netd.exe not found at $NetdExePath"
}
if (-not (Test-Path -LiteralPath $WintunDllPath -PathType Leaf)) {
    throw "Wintun DLL not found at $WintunDllPath; provision wintun.dll from the signed release archive at install time"
}

$StateDir = Join-Path $InstallDir "state"
New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
New-Item -ItemType Directory -Force -Path $StateDir | Out-Null

# Provision the daemon binary and Wintun driver DLL once at install time.
Copy-Item -LiteralPath $NetdExePath -Destination (Join-Path $InstallDir "netd.exe") -Force
Copy-Item -LiteralPath $WintunDllPath -Destination (Join-Path $InstallDir "wintun.dll") -Force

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
