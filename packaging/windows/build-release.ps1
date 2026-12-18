#Requires -Version 5.1
<#
.SYNOPSIS
Builds reproducible Windows MSVC release artifacts and stages the installer
payload with an architecture-matched wintun.dll.
#>
param(
    [string]$Target = "x86_64-pc-windows-msvc",
    [string]$WintunDllPath = $env:WINTUN_DLL_PATH,
    [string]$DistDir = "dist\windows"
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
$cargoArgs += @("--locked", "--release", "--target", $Target, "-p", "node-daemon", "-p", "netctl", "-p", "net-release", "-p", "net-vpn", "--features", "net-vpn/wintun-embed")
& cargo @cargoArgs
if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }

function Get-PeMachine([string]$Path) {
    $bytes = [System.IO.File]::ReadAllBytes($Path)
    if ($bytes.Length -lt 64) { throw "$Path is too small to be a PE binary" }
    $peOffset = [BitConverter]::ToInt32($bytes, 0x3C)
    if ($peOffset -lt 0 -or ($peOffset + 6) -ge $bytes.Length) { throw "$Path has an invalid PE offset" }
    if ($bytes[$peOffset] -ne 0x50 -or $bytes[$peOffset + 1] -ne 0x45) { throw "$Path is not a PE binary" }
    return [BitConverter]::ToUInt16($bytes, $peOffset + 4)
}

$binDir = Join-Path $Root "target\$Target\release"
$netd = Join-Path $binDir "netd.exe"
$netctl = Join-Path $binDir "netctl.exe"
$releaseTool = Join-Path $binDir "net-release.exe"
foreach ($required in @($netd, $netctl, $releaseTool)) {
    if (-not (Test-Path -LiteralPath $required -PathType Leaf)) { throw "missing built binary $required" }
}
$netdMachine = Get-PeMachine $netd
$wintunMachine = Get-PeMachine $WintunDllPath
if ($netdMachine -ne $wintunMachine) {
    throw ("wintun.dll machine 0x{0:X4} does not match netd.exe machine 0x{1:X4}" -f $wintunMachine, $netdMachine)
}

$dist = Join-Path $Root $DistDir
if (Test-Path -LiteralPath $dist) { Remove-Item -LiteralPath $dist -Recurse -Force }
$binOut = Join-Path $dist "bin"
$share = Join-Path $dist "share\quantlinks"
New-Item -ItemType Directory -Force -Path $binOut, (Join-Path $share "windows"), (Join-Path $share "licenses") | Out-Null
Copy-Item -LiteralPath $netd -Destination (Join-Path $binOut "netd.exe")
Copy-Item -LiteralPath $netctl -Destination (Join-Path $binOut "netctl.exe")
Copy-Item -LiteralPath $releaseTool -Destination (Join-Path $binOut "net-release.exe")
Copy-Item -LiteralPath $WintunDllPath -Destination (Join-Path $binOut "wintun.dll")
$wintunLicense = Join-Path (Split-Path -Parent $WintunDllPath) "LICENSE.txt"
if (-not (Test-Path -LiteralPath $wintunLicense)) {
    $wintunLicense = Join-Path (Split-Path -Parent $WintunDllPath) "WINTUN-LICENSE.txt"
}
if (Test-Path -LiteralPath $wintunLicense) {
    Copy-Item -LiteralPath $wintunLicense -Destination (Join-Path $share "licenses\WINTUN-LICENSE.txt")
}
Copy-Item -LiteralPath "packaging\windows\Install-NetdService.ps1" -Destination (Join-Path $share "windows\Install-NetdService.ps1")
Copy-Item -LiteralPath "LICENSE" -Destination (Join-Path $share "licenses\LICENSE")
Copy-Item -LiteralPath "LICENSE-DOCS" -Destination (Join-Path $share "licenses\LICENSE-DOCS")
Copy-Item -LiteralPath "docs\site" -Destination (Join-Path $share "docs\site") -Recurse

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
Write-Output "built $archive (PE machine 0x$($netdMachine.ToString('X4')))"
