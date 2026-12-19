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

function Find-SignTool {
    if ($env:SIGNTOOL_PATH -and (Test-Path -LiteralPath $env:SIGNTOOL_PATH -PathType Leaf)) {
        return $env:SIGNTOOL_PATH
    }
    $command = Get-Command signtool.exe -ErrorAction SilentlyContinue
    if ($null -ne $command) {
        return $command.Source
    }
    $kitsRoot = Join-Path ${env:ProgramFiles(x86)} "Windows Kits\10\bin"
    if (Test-Path -LiteralPath $kitsRoot) {
        $candidate = Get-ChildItem -LiteralPath $kitsRoot -Directory |
            Sort-Object Name -Descending |
            ForEach-Object {
                $archPath = Join-Path $_.FullName "x64\signtool.exe"
                if (Test-Path -LiteralPath $archPath) { $archPath }
            } |
            Select-Object -First 1
        if ($candidate) {
            return $candidate
        }
    }
    throw "signtool.exe was not found; install the Windows SDK or set SIGNTOOL_PATH"
}

function Sign-Executable {
    param(
        [string]$Path,
        [string]$SignTool,
        [string]$PfxPath,
        [string]$PfxPassword,
        [string]$Subject,
        [string]$TimestampUrl
    )
    if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) {
        throw "signing target missing: $Path"
    }
    & $SignTool sign /fd SHA256 /f $PfxPath /p $PfxPassword /tr $TimestampUrl /td SHA256 $Path
    if ($LASTEXITCODE -ne 0) {
        throw "signtool sign failed for $Path"
    }
    $signature = Get-AuthenticodeSignature -LiteralPath $Path
    if ($signature.Status -ne "Valid") {
        throw "Authenticode verification failed for $Path ($($signature.Status)); cannot publish an unsigned or invalid artifact"
    }
    if (-not $signature.SignerCertificate -or $signature.SignerCertificate.Subject -notlike "*$Subject*") {
        throw "Authenticode signer subject mismatch for $Path"
    }
    if (-not $signature.TimeStamperCertificate) {
        throw "Authenticode timestamp missing for $Path"
    }
}

if (-not (Get-Command nasm -ErrorAction SilentlyContinue)) {
    throw "NASM is required for aws-lc-rs on Windows; install it before building"
}
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw "cargo is required"
}
if (-not $WintunDllPath -or -not (Test-Path -LiteralPath $WintunDllPath -PathType Leaf)) {
    throw "provide the architecture-matched Wintun driver with -WintunDllPath or WINTUN_DLL_PATH"
}

$SigningEnabled = $env:WINDOWS_SIGNING_ENABLED -eq "true"
$SigningPfxPath = $env:WINDOWS_SIGNING_PFX_PATH
$SigningPfxPassword = $env:WINDOWS_SIGNING_PFX_PASSWORD
$SigningSubject = $env:WINDOWS_SIGNING_SUBJECT
$SigningTimestampUrl = if ($env:WINDOWS_SIGNING_TIMESTAMP_URL) {
    $env:WINDOWS_SIGNING_TIMESTAMP_URL
} else {
    "http://timestamp.digicert.com"
}
$SignTool = $null
if ($SigningEnabled) {
    if (-not $SigningPfxPath -or -not (Test-Path -LiteralPath $SigningPfxPath -PathType Leaf)) {
        throw "WINDOWS_SIGNING_ENABLED=true requires WINDOWS_SIGNING_PFX_PATH"
    }
    if (-not $SigningPfxPassword -or -not $SigningSubject) {
        throw "Windows signing requires WINDOWS_SIGNING_PFX_PASSWORD and WINDOWS_SIGNING_SUBJECT"
    }
    $SignTool = Find-SignTool
}

$SourceDateEpoch = if ($env:SOURCE_DATE_EPOCH) { $env:SOURCE_DATE_EPOCH } else {
    (git log -1 --format=%ct).Trim()
}
$env:SOURCE_DATE_EPOCH = $SourceDateEpoch
$env:CARGO_INCREMENTAL = "0"
$env:CARGO_TARGET_DIR = (Join-Path $Root "target")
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
$workspaceArgs = $cargoArgs + @("--locked", "--release", "--target", $Target, "-p", "node-daemon", "-p", "netctl", "-p", "net-release", "-p", "net-obs", "-p", "net-vpn", "--features", "net-vpn/wintun-embed")
& cargo @workspaceArgs
if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
# The Tauri shell lives in its own locked workspace and consumes the built frontend bundle.
$desktopArgs = $cargoArgs + @("--locked", "--release", "--target", $Target, "--manifest-path", "crates\net-ui\src-tauri\Cargo.toml")
& cargo @desktopArgs
if ($LASTEXITCODE -ne 0) { throw "desktop cargo build failed" }

function Get-PeMachine([string]$Path) {
    $bytes = [System.IO.File]::ReadAllBytes($Path)
    if ($bytes.Length -lt 64) { throw "$Path is too small to be a PE binary" }
    $peOffset = [BitConverter]::ToInt32($bytes, 0x3C)
    if ($peOffset -lt 0 -or ($peOffset + 6) -ge $bytes.Length) { throw "$Path has an invalid PE offset" }
    if ($bytes[$peOffset] -ne 0x50 -or $bytes[$peOffset + 1] -ne 0x45) { throw "$Path is not a PE binary" }
    return [BitConverter]::ToUInt16($bytes, $peOffset + 4)
}

$binDir = Join-Path $Root "target\$Target\release"
$requiredBins = @(
    "netd.exe", "netctl.exe", "net-release.exe", "quantlinks-desktop.exe",
    "quantlinks-transport.exe", "quantlinks-relay.exe", "quantlinks-gateway.exe",
    "quantlinks-bootstrap.exe", "quantlinks-propagation.exe", "quantlinks-identity.exe",
    "quantlinks-update-server.exe", "quantlinks-telemetry-collector.exe"
)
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
if ($SigningEnabled) {
    foreach ($exe in Get-ChildItem -LiteralPath $binOut -Filter "*.exe") {
        Sign-Executable -Path $exe.FullName -SignTool $SignTool -PfxPath $SigningPfxPath -PfxPassword $SigningPfxPassword -Subject $SigningSubject -TimestampUrl $SigningTimestampUrl
    }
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

$installer = Join-Path $dist "quantlinks-windows-$Target-installer.exe"
$makensis = Get-Command makensis -ErrorAction SilentlyContinue
if ($null -ne $makensis) {
    & $makensis.Source "/DSourceDir=$dist" "/DOutFile=$installer" "packaging\windows\quantlinks.nsi"
    if ($LASTEXITCODE -ne 0) { throw "NSIS installer build failed" }
} elseif ($RequireInstaller -or $env:REQUIRE_INSTALLER -eq "1") {
    throw "makensis is required to build the Windows installer"
} else {
    Write-Warning "makensis not found; staged payload only (installer skipped)"
}
if ($SigningEnabled -and (Test-Path -LiteralPath $installer -PathType Leaf)) {
    Sign-Executable -Path $installer -SignTool $SignTool -PfxPath $SigningPfxPath -PfxPassword $SigningPfxPassword -Subject $SigningSubject -TimestampUrl $SigningTimestampUrl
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
& (Join-Path $binOut "quantlinks-desktop.exe") --help | Out-Null
if ($LASTEXITCODE -ne 0) { throw "quantlinks-desktop.exe smoke check failed" }
Write-Output "built $archive (PE machine 0x$($netdMachine.ToString('X4')))"
