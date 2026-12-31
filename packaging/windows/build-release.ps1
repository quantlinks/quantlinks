# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
#Requires -Version 5.1
<#
.SYNOPSIS
Builds reproducible Windows MSVC release artifacts and stages the installer
payload with an architecture-matched wintun.dll, role binaries, and desktop app.
#>
param(
    [string]$Target = "x86_64-pc-windows-msvc",
    [string]$WintunDllPath = $env:WINTUN_DLL_PATH,
    [string]$DistDir = "dist\windows",
    [switch]$RequireInstaller
)

$ErrorActionPreference = "Stop"
$Root = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
Set-Location $Root

if (-not (Get-Command nasm -ErrorAction SilentlyContinue)) {
    throw "NASM is required for aws-lc-rs on Windows; install it before building"
}
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw "cargo is required"
}
if (-not $WintunDllPath -or -not (Test-Path -LiteralPath $WintunDllPath -PathType Leaf)) {
    throw "provide the architecture-matched Wintun driver with -WintunDllPath or WINTUN_DLL_PATH"
}

$SourceDateEpoch = if ($env:SOURCE_DATE_EPOCH) { $env:SOURCE_DATE_EPOCH } else {
    (git log -1 --format=%ct).Trim()
}
$env:SOURCE_DATE_EPOCH = $SourceDateEpoch
$env:CARGO_INCREMENTAL = "0"
# Keep target paths short: rustc command lines on Windows can exceed the
# 32,767-character CreateProcess limit when build and dependency paths are
# rooted under a deep checkout directory.
$TargetRoot = if ($env:RUNNER_TEMP) {
    Join-Path ([System.IO.Path]::GetPathRoot($env:RUNNER_TEMP)) "ql-target"
} else {
    Join-Path $Root "target"
}
$env:CARGO_TARGET_DIR = $TargetRoot
$env:RUSTFLAGS = (($env:RUSTFLAGS, "-C debuginfo=0", "--remap-path-prefix=$Root=/workspace") -join " ").Trim()

$cargoArgs = @()
if ($env:USE_CARGO_AUDITABLE -eq "1") {
    if (-not (Get-Command cargo-auditable -ErrorAction SilentlyContinue)) {
        throw "USE_CARGO_AUDITABLE=1 requires cargo-auditable"
    }
    $cargoArgs += @("auditable", "build")
} else {
    $cargoArgs += @("build")
}
$workspaceArgs = $cargoArgs + @("--locked", "--release", "--target", $Target, "-p", "quantlinks-node-daemon", "-p", "quantlinks-netctl", "-p", "quantlinks-accessctl", "-p", "quantlinks-net-release", "-p", "quantlinks-net-obs", "-p", "quantlinks-net-telemetry-collector", "-p", "quantlinks-net-policy", "-p", "quantlinks-net-vpn", "--features", "quantlinks-net-vpn/wintun-embed,quantlinks-node-daemon/hardware")
& cargo @workspaceArgs
if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
$mediaTargetRoot = Join-Path ([System.IO.Path]::GetPathRoot($TargetRoot)) "ql-media-target"
$env:CARGO_TARGET_DIR = $mediaTargetRoot
& cargo @cargoArgs --locked --release --target $Target --manifest-path "crates\quantlinks-media\Cargo.toml"
if ($LASTEXITCODE -ne 0) { throw "media cargo build failed" }
$env:CARGO_TARGET_DIR = $TargetRoot
# The Tauri shell lives in its own locked workspace and consumes the built frontend bundle.
# Declare the owner CLI as a Tauri sidecar. The overlay keeps plain builds working without it.
$sidecarDir = "crates\net-ui\src-tauri\binaries"
New-Item -ItemType Directory -Force -Path $sidecarDir | Out-Null
Copy-Item -Force -LiteralPath (Join-Path $TargetRoot "$Target\release\quantlinks-access.exe") -Destination (Join-Path $sidecarDir "quantlinks-access-$Target.exe")
$env:TAURI_CONFIG = Get-Content -Raw -LiteralPath "crates\net-ui\src-tauri\tauri.sidecar.conf.json"
$desktopArgs = $cargoArgs + @("--locked", "--release", "--target", $Target, "--manifest-path", "crates\net-ui\src-tauri\Cargo.toml")
& cargo @desktopArgs
if ($LASTEXITCODE -ne 0) { throw "desktop cargo build failed" }
Remove-Item Env:TAURI_CONFIG

function Get-PeMachine([string]$Path) {
    $bytes = [System.IO.File]::ReadAllBytes($Path)
    if ($bytes.Length -lt 64) { throw "$Path is too small to be a PE binary" }
    $peOffset = [BitConverter]::ToInt32($bytes, 0x3C)
    if ($peOffset -lt 0 -or ($peOffset + 6) -ge $bytes.Length) { throw "$Path has an invalid PE offset" }
    if ($bytes[$peOffset] -ne 0x50 -or $bytes[$peOffset + 1] -ne 0x45) { throw "$Path is not a PE binary" }
    return [BitConverter]::ToUInt16($bytes, $peOffset + 4)
}

$binDir = Join-Path $TargetRoot "$Target\release"
$requiredBins = @(
    "netd.exe", "netctl.exe", "quantlinks-access.exe", "net-release.exe", "quantlinks-desktop.exe",
    "quantlinks-transport.exe", "quantlinks-relay.exe", "quantlinks-gateway.exe",
    "quantlinks-bootstrap.exe", "quantlinks-propagation.exe", "quantlinks-identity.exe",
    "quantlinks-update-server.exe", "quantlinks-telemetry-collector.exe",
    "quantlinks-telemetry-ingest.exe", "quantlinks-policy-sign.exe", "quantlinks-media.exe", "quantlinks-tun-helper.exe"
)
$mediaBin = Join-Path $mediaTargetRoot "$Target\release\quantlinks-media.exe"
if (-not (Test-Path -LiteralPath $mediaBin -PathType Leaf)) { throw "missing built binary $mediaBin" }
Copy-Item -Force -LiteralPath $mediaBin -Destination (Join-Path $binDir "quantlinks-media.exe")
foreach ($name in $requiredBins) {
    $path = Join-Path $binDir $name
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { throw "missing built binary $path" }
}
$netd = Join-Path $binDir "netd.exe"
$netdMachine = Get-PeMachine $netd
$wintunMachine = Get-PeMachine $WintunDllPath
if ($netdMachine -ne $wintunMachine) {
    throw ("wintun.dll machine 0x{0:X4} does not match netd.exe machine 0x{1:X4}" -f $wintunMachine, $netdMachine)
}

$dist = Join-Path $Root $DistDir
if (Test-Path -LiteralPath $dist) { Remove-Item -LiteralPath $dist -Recurse -Force }
$binOut = Join-Path $dist "bin"
$share = Join-Path $dist "share\quantlinks"
New-Item -ItemType Directory -Force -Path $binOut, (Join-Path $share "windows"), (Join-Path $share "licenses"), (Join-Path $share "docs") | Out-Null
foreach ($name in $requiredBins) {
    Copy-Item -LiteralPath (Join-Path $binDir $name) -Destination (Join-Path $binOut $name)
}
Copy-Item -LiteralPath $WintunDllPath -Destination (Join-Path $binOut "wintun.dll")
$wintunLicense = Join-Path (Split-Path -Parent $WintunDllPath) "LICENSE.txt"
if (-not (Test-Path -LiteralPath $wintunLicense)) {
    $wintunLicense = Join-Path (Split-Path -Parent $WintunDllPath) "WINTUN-LICENSE.txt"
}
if (Test-Path -LiteralPath $wintunLicense) {
    Copy-Item -LiteralPath $wintunLicense -Destination (Join-Path $share "licenses\WINTUN-LICENSE.txt")
}
Copy-Item -LiteralPath "packaging\windows\Install-NetdService.ps1" -Destination (Join-Path $share "windows\Install-NetdService.ps1")
Copy-Item -LiteralPath "packaging\windows\quantlinks.nsi" -Destination (Join-Path $share "windows\quantlinks.nsi")
Copy-Item -LiteralPath "LICENSE" -Destination (Join-Path $share "licenses\LICENSE")
Copy-Item -LiteralPath "LICENSE-DOCS" -Destination (Join-Path $share "licenses\LICENSE-DOCS")
Copy-Item -LiteralPath "docs\site" -Destination (Join-Path $share "docs\site") -Recurse

if ($env:WINDOWS_SIGNING_ENABLED -eq "true") {
    $signtool = Get-Command signtool.exe -ErrorAction SilentlyContinue
    if (-not $signtool) { throw "WINDOWS_SIGNING_ENABLED is true but signtool.exe was not found" }
    $pfx = $env:WINDOWS_CERTIFICATE_PFX_PATH
    if (-not $pfx -or -not (Test-Path -LiteralPath $pfx -PathType Leaf)) { throw "missing Windows certificate PFX" }
    foreach ($name in $requiredBins) {
        $path = Join-Path $binOut $name
        & $signtool.Source sign /fd SHA256 /f $pfx /p $env:WINDOWS_CERTIFICATE_PASSWORD /tr $env:WINDOWS_TIMESTAMP_URL /td SHA256 $path
        if ($LASTEXITCODE -ne 0) { throw "signtool failed for $name" }
    }
}
$installer = Join-Path $dist "quantlinks-windows-$Target-installer.exe"
$makensis = Get-Command makensis -ErrorAction SilentlyContinue
$makensisExe = if ($null -ne $makensis) { $makensis.Source } else { $null }
if (-not $makensisExe) {
    $nsisCandidates = @()
    foreach ($base in @(${env:ProgramFiles(x86)}, $env:ProgramFiles)) {
        if ($base) {
            $nsisCandidates += (Join-Path $base "NSIS\makensis.exe")
        }
    }
    foreach ($candidate in $nsisCandidates) {
        if (Test-Path -LiteralPath $candidate -PathType Leaf) {
            $makensisExe = $candidate
            break
        }
    }
}
if ($makensisExe) {
    & $makensisExe "/DSourceDir=$dist" "/DOutFile=$installer" "packaging\windows\quantlinks.nsi"
    if ($LASTEXITCODE -ne 0) { throw "NSIS installer build failed" }
} elseif ($RequireInstaller -or $env:REQUIRE_INSTALLER -eq "1") {
    throw "makensis is required to build the Windows installer"
} else {
    Write-Warning "makensis not found; staged payload only (installer skipped)"
}

$archive = Join-Path $dist "quantlinks-windows-$Target.zip"
$python = Get-Command python -ErrorAction SilentlyContinue
if ($null -ne $python) {
    & $python.Source "scripts\release\reproducible_archive.py" "zip" $dist $archive | Out-Null
} else {
    & py -3 "scripts\release\reproducible_archive.py" "zip" $dist $archive | Out-Null
}
if ($LASTEXITCODE -ne 0) { throw "deterministic archive creation failed" }
& (Join-Path $binOut "netd.exe") --help | Out-Null
if ($LASTEXITCODE -ne 0) { throw "netd.exe smoke check failed" }
& (Join-Path $binOut "quantlinks-access.exe") --help | Out-Null
if ($LASTEXITCODE -ne 0) { throw "quantlinks-access.exe smoke check failed" }
& (Join-Path $binOut "quantlinks-desktop.exe") --help | Out-Null
if ($LASTEXITCODE -ne 0) { throw "quantlinks-desktop.exe smoke check failed" }
& (Join-Path $binOut "quantlinks-telemetry-ingest.exe") --help | Out-Null
if ($LASTEXITCODE -ne 0) { throw "quantlinks-telemetry-ingest.exe smoke check failed" }
& (Join-Path $binOut "quantlinks-media.exe") --help | Out-Null
if ($LASTEXITCODE -ne 0) { throw "quantlinks-media.exe smoke check failed" }
& (Join-Path $binOut "quantlinks-media.exe") --self-test | Out-Null
if ($LASTEXITCODE -ne 0) { throw "quantlinks-media.exe capture smoke check failed" }
Write-Output "built $archive (PE machine 0x$($netdMachine.ToString('X4')))"
