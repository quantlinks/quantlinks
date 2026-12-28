# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
#Requires -Version 5.1
<#
.SYNOPSIS
Installs pinned local development dependencies on native Windows PowerShell.
.DESCRIPTION
Installs the quantlinks development workflow tools (Rust via rustup, Node.js,
pnpm, Python, frontend dependencies, git hooks, and the lint gate suite) using
official pinned archives and platform package managers where needed. Missing
tools are installed under QUANTLINKS_DEV_TOOLS_DIR
(default: %LOCALAPPDATA%\quantlinks\dev-tools) and added to the user PATH.
#>
[CmdletBinding()]
param(
    [switch]$Core,
    [switch]$Lint,
    [switch]$All,
    [switch]$Desktop,
    [switch]$Verification,
    [switch]$DryRun,
    [switch]$Yes,
    [switch]$NoHooks,
    [switch]$Help
)

$ErrorActionPreference = "Stop"
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$Root = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
Set-Location $Root

function Show-Usage {
    @"
Usage: pwsh ./scripts/install-dev-tools.ps1 [options]

Installs the pinned dependencies for the local quantlinks development workflow.

Options:
  -Core           Only install core tools for ./scripts/dev.sh and workspace builds
                  (Rust, Node.js, pnpm, Python 3, frontend dependencies, git hooks)
  -Lint           Core tools plus the full lint gate suite (default)
  -All            -Lint plus -Desktop and -Verification
  -Desktop        Also install desktop/Tauri build prerequisites
  -Verification   Also install optional verification tools (cargo-nextest,
                  cargo-llvm-cov, Kani, nightly Rust with Miri, Playwright browsers)
  -DryRun         Print planned changes without modifying the system
  -Yes            Do not ask for confirmation before making changes
  -NoHooks        Do not configure the repository git hooks
  -Help           Show this help

Environment:
  QUANTLINKS_DEV_TOOLS_DIR  Override the user-local tools directory
                            (default: %LOCALAPPDATA%\quantlinks\dev-tools)
"@ | Write-Host
}

if ($Help) {
    Show-Usage
    exit 0
}

if (-not $PSBoundParameters.ContainsKey("Core") -and -not $PSBoundParameters.ContainsKey("Lint") -and -not $PSBoundParameters.ContainsKey("All")) {
    $Lint = $true
}
if ($Core) {
    $Lint = $false
}
if ($All) {
    $Lint = $true
    $Desktop = $true
    $Verification = $true
}

$Manifest = @{}
$manifestPath = Join-Path $Root "scripts\dev-tools.env"
if (-not (Test-Path -LiteralPath $manifestPath -PathType Leaf)) {
    [Console]::Error.WriteLine("error: missing $manifestPath")
    exit 1
}
foreach ($rawLine in (Get-Content -LiteralPath $manifestPath)) {
    $line = $rawLine.Trim()
    if ($line -and -not $line.StartsWith("#")) {
        $parts = $line.Split("=", 2)
        if ($parts.Count -eq 2) {
            $Manifest[$parts[0].Trim()] = $parts[1].Trim()
        }
    }
}

$RustVersion = $Manifest["RUST_VERSION"]
$NodeMinMajor = [int]$Manifest["NODE_MIN_MAJOR"]
$PnpmVersion = $Manifest["PNPM_VERSION"]
$AstGrepVersion = $Manifest["AST_GREP_VERSION"]
$TyposVersion = $Manifest["TYPOS_VERSION"]
$GitleaksVersion = $Manifest["GITLEAKS_VERSION"]
$ShellcheckVersion = $Manifest["SHELLCHECK_VERSION"]
$TypstVersion = $Manifest["TYPST_VERSION"]
$CargoDenyVersion = $Manifest["CARGO_DENY_VERSION"]
$CargoNextestVersion = $Manifest["CARGO_NEXTEST_VERSION"]
$CargoLlvmCovVersion = $Manifest["CARGO_LLVM_COV_VERSION"]
$KaniVersion = $Manifest["KANI_VERSION"]

foreach ($key in @("RUST_VERSION", "NODE_MIN_MAJOR", "PNPM_VERSION", "AST_GREP_VERSION", "TYPOS_VERSION", "GITLEAKS_VERSION", "SHELLCHECK_VERSION", "TYPST_VERSION", "CARGO_DENY_VERSION")) {
    if (-not $Manifest.ContainsKey($key)) {
        [Console]::Error.WriteLine("error: $manifestPath is missing $key")
        exit 1
    }
}

$UserProfile = if ($env:USERPROFILE) { $env:USERPROFILE } else { $HOME }
$CargoBin = if ($env:CARGO_HOME) { Join-Path $env:CARGO_HOME "bin" } else { Join-Path $UserProfile ".cargo\bin" }
$ToolsDir = if ($env:QUANTLINKS_DEV_TOOLS_DIR) { $env:QUANTLINKS_DEV_TOOLS_DIR } else { Join-Path $env:LOCALAPPDATA "quantlinks\dev-tools" }
$BinDir = Join-Path $ToolsDir "bin"
$NodeDir = Join-Path $ToolsDir "node"
$PnpmPrefix = Join-Path $ToolsDir "pnpm"
$VenvDir = Join-Path $ToolsDir "venvs"
$needBinDir = $false
$needNodeDir = $false
$needPnpmDir = $false
$nodeChecked = $false

$archRaw = $env:PROCESSOR_ARCHITECTURE
if ($env:PROCESSOR_ARCHITEW6432) {
    $archRaw = $env:PROCESSOR_ARCHITEW6432
}
switch ($archRaw) {
    "ARM64" { $Arch = "arm64" }
    "AMD64" { $Arch = "x64" }
    default {
        [Console]::Error.WriteLine("error: unsupported Windows architecture: $archRaw")
        exit 1
    }
}

function Write-Info([string]$Message) {
    Write-Host "install: $Message"
}

function Stop-WithError([string]$Message) {
    [Console]::Error.WriteLine("error: $Message")
    exit 1
}

function Invoke-Native {
    param([string]$FilePath, [string[]]$Arguments)
    & $FilePath @Arguments
    if ($LASTEXITCODE -ne 0) {
        Stop-WithError "$FilePath failed with exit code $LASTEXITCODE"
    }
}

function Add-PathFront([string]$Dir) {
    if (-not $Dir) { return }
    $separator = [IO.Path]::PathSeparator
    $parts = @($env:Path -split [Regex]::Escape([string]$separator) | Where-Object { $_ })
    if ($parts -notcontains $Dir) {
        $env:Path = "$Dir$separator$($env:Path)"
    }
}

function Update-ProcessPath {
    $machine = [Environment]::GetEnvironmentVariable("Path", "Machine")
    $user = [Environment]::GetEnvironmentVariable("Path", "User")
    $entries = @($env:Path -split ";" | Where-Object { $_ })
    foreach ($block in @($machine, $user)) {
        if ($block) {
            foreach ($entry in ($block -split ";")) {
                if ($entry -and ($entries -notcontains $entry)) {
                    $entries += $entry
                }
            }
        }
    }
    $env:Path = ($entries -join ";")
}

function Add-UserPathEntry([string]$Dir) {
    $parts = @()
    $current = [Environment]::GetEnvironmentVariable("Path", "User")
    if ($current) {
        $parts = @($current -split ";" | Where-Object { $_ })
    }
    if ($parts -contains $Dir) {
        return
    }
    if ($DryRun) {
        Write-Host "[dry-run] add $Dir to user PATH"
        return
    }
    $updated = (@($parts) + $Dir) -join ";"
    [Environment]::SetEnvironmentVariable("Path", $updated, "User")
    Write-Info "added $Dir to user PATH"
}

function Confirm-Action([string]$Prompt) {
    if ($Yes -or $DryRun) { return $true }
    $reply = Read-Host "$Prompt [y/N]"
    return ($reply -match "^(y|yes)$")
}

function Compare-Versions([string]$Have, [string]$Need) {
    if (-not $Have) { return -1 }
    $haveClean = (($Have -replace "^[^0-9]*", "") -split "[-+]")[0]
    $needClean = (($Need -replace "^[^0-9]*", "") -split "[-+]")[0]
    $haveParts = $haveClean.Split(".")
    $needParts = $needClean.Split(".")
    for ($i = 0; $i -lt 4; $i++) {
        $a = 0
        $b = 0
        if ($i -lt $haveParts.Length -and $haveParts[$i] -match "^\d+$") { $a = [int]$haveParts[$i] }
        if ($i -lt $needParts.Length -and $needParts[$i] -match "^\d+$") { $b = [int]$needParts[$i] }
        if ($a -gt $b) { return 1 }
        if ($a -lt $b) { return -1 }
    }
    return 0
}

function Get-PnpmExecutable {
    $cmd = Get-Command "pnpm.cmd" -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    $cmd = Get-Command "pnpm" -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    return $null
}

function Get-ToolVersion([string]$Tool) {
    try {
        switch ($Tool) {
            "node" {
                $value = & node -p "process.versions.node" 2>$null | Select-Object -First 1
                return "$value".Trim()
            }
            "pnpm" {
                $exe = Get-PnpmExecutable
                if (-not $exe) { return $null }
                $webDir = Join-Path $Root "crates\net-ui\web"
                Push-Location $webDir
                try {
                    $value = & $exe --version 2>$null | Select-Object -First 1
                } finally {
                    Pop-Location
                }
                return "$value".Trim()
            }
            "rustc" {
                $value = & rustc --version 2>$null | Select-Object -First 1
                return ("$value" -split "\s+")[1]
            }
            "gitleaks" {
                $value = & gitleaks version 2>$null | Select-Object -First 1
                return @("$value" -split "\s+")[-1]
            }
            "ast-grep" {
                $value = & ast-grep --version 2>$null | Select-Object -First 1
                return ("$value" -split "\s+")[1]
            }
            "reuse" {
                $value = & reuse --version 2>$null | Select-Object -First 1
                return @("$value" -split "\s+")[-1]
            }
            "typos" {
                $value = & typos --version 2>$null | Select-Object -First 1
                return ("$value" -split "\s+")[1]
            }
            "shellcheck" {
                $line = & shellcheck --version 2>$null | Select-String "version:" | Select-Object -First 1
                if ($line) { return ("$line" -split "\s+")[-1] }
                return $null
            }
            "typst" {
                $value = & typst --version 2>$null | Select-Object -First 1
                return ("$value" -split "\s+")[1]
            }
            "cargo-deny" {
                $value = & cargo-deny --version 2>$null | Select-Object -First 1
                return ("$value" -split "\s+")[1]
            }
            "cargo-nextest" {
                $value = & cargo-nextest --version 2>$null | Select-Object -First 1
                return ("$value" -split "\s+")[1]
            }
            "cargo-llvm-cov" {
                $value = & cargo-llvm-cov --version 2>$null | Select-Object -First 1
                return ("$value" -split "\s+")[1]
            }
            "semgrep" {
                $value = & semgrep --version 2>$null | Select-Object -First 1
                return "$value".Trim()
            }
            default { return $null }
        }
    } catch {
        return $null
    }
}

function Write-Ok([string]$Tool) {
    $version = Get-ToolVersion $Tool
    Write-Host ("ok      {0} ({1})" -f $Tool, $version)
}

function Write-Plan([string]$Tool, [string]$Version) {
    Write-Host ("plan    install {0} ({1})" -f $Tool, $Version)
}

function Test-ToolAtLeast([string]$Tool, [string]$Required) {
    if (-not (Get-Command $Tool -ErrorAction SilentlyContinue)) {
        if ($Tool -eq "pnpm" -and (Get-PnpmExecutable)) {
            # pnpm may only be available as a .cmd shim.
        } else {
            return $false
        }
    }
    $current = Get-ToolVersion $Tool
    if (-not $current) { return $false }
    return ((Compare-Versions $current $Required) -ge 0)
}

function Get-Download([string]$Url, [string]$Destination) {
    $curl = Get-Command "curl.exe" -ErrorAction SilentlyContinue
    if ($curl) {
        & $curl.Source -fsSL --retry 3 --retry-delay 2 -o $Destination $Url
        if ($LASTEXITCODE -ne 0) {
            Stop-WithError "download failed: $Url"
        }
    } else {
        Invoke-WebRequest -Uri $Url -OutFile $Destination -UseBasicParsing
    }
}

function Get-Sha256([string]$Path) {
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

function Test-Sha256([string]$Path, [string]$Expected) {
    $actual = Get-Sha256 $Path
    if ($actual -ne $Expected.ToLowerInvariant()) {
        Stop-WithError "checksum mismatch for $Path (expected $Expected, got $actual)"
    }
}

function New-TempDir {
    $dir = Join-Path ([IO.Path]::GetTempPath()) ("quantlinks-dev-tools-" + [Guid]::NewGuid().ToString("N"))
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    return $dir
}

function Expand-ToolArchive([string]$Archive, [string]$Destination) {
    New-Item -ItemType Directory -Force -Path $Destination | Out-Null
    Expand-Archive -LiteralPath $Archive -DestinationPath $Destination -Force
}

function Find-ExtractedBinary([string]$RootDir, [string]$Name) {
    $found = Get-ChildItem -LiteralPath $RootDir -Recurse -File -Filter $Name | Select-Object -First 1
    if (-not $found) {
        Stop-WithError "downloaded archive did not contain $Name"
    }
    return $found.FullName
}

function Install-Binary([string]$Source, [string]$Name) {
    New-Item -ItemType Directory -Force -Path $BinDir | Out-Null
    Copy-Item -LiteralPath $Source -Destination (Join-Path $BinDir $Name) -Force
}

function Install-ArchiveTool {
    param([string]$Tool, [string]$Url, [string]$ArchiveName)
    $tmp = New-TempDir
    try {
        $archive = Join-Path $tmp $ArchiveName
        Get-Download $Url $archive
        $extracted = Join-Path $tmp "extracted"
        Expand-ToolArchive $archive $extracted
        $binary = Find-ExtractedBinary $extracted "$Tool.exe"
        Install-Binary $binary "$Tool.exe"
    } finally {
        Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
    }
    Add-PathFront $BinDir
    $script:needBinDir = $true
}

function Get-PythonCommand {
    foreach ($name in @("python", "python3")) {
        $cmd = Get-Command $name -ErrorAction SilentlyContinue
        if ($cmd) {
            & $cmd.Source -c "import sys; raise SystemExit(0 if sys.version_info[0] == 3 else 1)" 2>$null
            if ($LASTEXITCODE -eq 0) {
                return ,@($cmd.Source)
            }
        }
    }
    $py = Get-Command "py" -ErrorAction SilentlyContinue
    if ($py) {
        & $py.Source -3 -c "import sys" 2>$null
        if ($LASTEXITCODE -eq 0) {
            return ,@($py.Source, "-3")
        }
    }
    return $null
}

function Ensure-Python {
    $python = Get-PythonCommand
    if ($python) {
        return $python
    }
    if ($DryRun) {
        Write-Plan "python" "3.x"
        return $null
    }
    $winget = Get-Command "winget" -ErrorAction SilentlyContinue
    $choco = Get-Command "choco" -ErrorAction SilentlyContinue
    if (-not $winget -and -not $choco) {
        Stop-WithError "Python 3 is required; install it from https://www.python.org/downloads/ or via winget/choco"
    }
    Write-Info "installing Python 3"
    if ($winget) {
        Invoke-Native $winget.Source @("install", "--id", "Python.Python.3.13", "--exact", "--silent", "--accept-package-agreements", "--accept-source-agreements")
    } else {
        Invoke-Native $choco.Source @("install", "python", "--no-progress", "-y")
    }
    Update-ProcessPath
    $python = Get-PythonCommand
    if (-not $python) {
        Stop-WithError "Python 3 was installed but is not yet on PATH; restart PowerShell and re-run this script"
    }
    return ,$python
}

function Ensure-SystemPrerequisites {
    $git = Get-Command "git" -ErrorAction SilentlyContinue
    if (-not $git) {
        $winget = Get-Command "winget" -ErrorAction SilentlyContinue
        $choco = Get-Command "choco" -ErrorAction SilentlyContinue
        if ($DryRun) {
            Write-Plan "git" "Git for Windows"
        } elseif ($winget) {
            Write-Info "installing Git for Windows"
            Invoke-Native $winget.Source @("install", "--id", "Git.Git", "--exact", "--silent", "--accept-package-agreements", "--accept-source-agreements")
            Update-ProcessPath
        } elseif ($choco) {
            Write-Info "installing Git for Windows"
            Invoke-Native $choco.Source @("install", "git", "--no-progress", "-y")
            Update-ProcessPath
        } else {
            Stop-WithError "Git for Windows is required; install it from https://git-scm.com/download/win"
        }
        if (-not $DryRun -and -not (Get-Command "git" -ErrorAction SilentlyContinue)) {
            Stop-WithError "Git was installed but is not yet on PATH; restart PowerShell and re-run this script"
        }
    } else {
        Write-Host "ok      git ($($git.Source))"
    }

    Ensure-Python | Out-Null

    $nasm = Get-Command "nasm" -ErrorAction SilentlyContinue
    if (-not $nasm) {
        $winget = Get-Command "winget" -ErrorAction SilentlyContinue
        $choco = Get-Command "choco" -ErrorAction SilentlyContinue
        if ($DryRun) {
            Write-Plan "nasm" "latest"
        } elseif ($choco) {
            Write-Info "installing NASM (required by aws-lc-sys)"
            Invoke-Native $choco.Source @("install", "nasm", "--no-progress", "-y")
            Update-ProcessPath
        } elseif ($winget) {
            Write-Info "installing NASM (required by aws-lc-sys)"
            Invoke-Native $winget.Source @("install", "--id", "NASM.NASM", "--exact", "--silent", "--accept-package-agreements", "--accept-source-agreements")
            Update-ProcessPath
        } else {
            Stop-WithError "NASM is required for aws-lc-sys on Windows; install it from https://www.nasm.us/ or via winget/choco"
        }
        if (-not $DryRun -and -not (Get-Command "nasm" -ErrorAction SilentlyContinue)) {
            Stop-WithError "NASM was installed but is not yet on PATH; restart PowerShell and re-run this script"
        }
    } else {
        Write-Host "ok      nasm ($($nasm.Source))"
    }

    $hasMsvc = $false
    $programFilesX86 = ${env:ProgramFiles(x86)}
    if (-not $programFilesX86) { $programFilesX86 = $env:ProgramFiles }
    if ($programFilesX86) {
        $vswhere = Join-Path $programFilesX86 "Microsoft Visual Studio\Installer\vswhere.exe"
        if (Test-Path -LiteralPath $vswhere -PathType Leaf) {
            $vcPath = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath 2>$null
            if ($vcPath) { $hasMsvc = $true }
        }
    }
    if ($hasMsvc) {
        Write-Host "ok      MSVC build tools"
    } else {
        $winget = Get-Command "winget" -ErrorAction SilentlyContinue
        $choco = Get-Command "choco" -ErrorAction SilentlyContinue
        if ($DryRun) {
            Write-Plan "MSVC build tools" "Visual Studio Build Tools C++ workload"
        } elseif ($winget) {
            Write-Info "installing MSVC build tools (Visual Studio Build Tools)"
            Invoke-Native $winget.Source @("install", "--id", "Microsoft.VisualStudio.2022.BuildTools", "--exact", "--silent", "--accept-package-agreements", "--accept-source-agreements", "--override", "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended")
        } elseif ($choco) {
            Write-Info "installing MSVC build tools (Visual Studio Build Tools)"
            Invoke-Native $choco.Source @("install", "visualstudio2022buildtools", "visualstudio2022-workload-vctools", "--no-progress", "-y")
        } else {
            Stop-WithError "MSVC build tools are required; install Visual Studio Build Tools with the Desktop development with C++ workload"
        }
        if (-not $DryRun) {
            Write-Warning "MSVC build tools installed; restart PowerShell before building Rust crates"
        }
    }

    if ($Desktop) {
        $hasWebView = $false
        if ($programFilesX86) {
            $webviewRoot = Join-Path $programFilesX86 "Microsoft\EdgeWebView\Application"
            $hasWebView = Test-Path -LiteralPath $webviewRoot -PathType Container
        }
        if ($hasWebView) {
            Write-Host "ok      WebView2 runtime"
        } elseif ($DryRun) {
            Write-Plan "WebView2 runtime" "Microsoft Edge WebView2 Evergreen runtime"
        } else {
            $winget = Get-Command "winget" -ErrorAction SilentlyContinue
            if ($winget) {
                Write-Info "installing Microsoft Edge WebView2 runtime"
                Invoke-Native $winget.Source @("install", "--id", "Microsoft.EdgeWebView2Runtime", "--exact", "--silent", "--accept-package-agreements", "--accept-source-agreements")
            } else {
                Write-Warning "WebView2 runtime is required for the desktop shell; install the Evergreen runtime from Microsoft"
            }
        }
    }
}

function Ensure-Rust {
    $rustup = Get-Command "rustup" -ErrorAction SilentlyContinue
    if (-not $rustup) {
        if ($DryRun) {
            Write-Plan "rustup + Rust $RustVersion" "rustup-init from static.rust-lang.org"
            return
        }
        $triple = if ($Arch -eq "arm64") { "aarch64-pc-windows-msvc" } else { "x86_64-pc-windows-msvc" }
        $tmp = New-TempDir
        try {
            $url = "https://static.rust-lang.org/rustup/dist/$triple/rustup-init.exe"
            $installer = Join-Path $tmp "rustup-init.exe"
            $shaFile = Join-Path $tmp "rustup-init.exe.sha256"
            Write-Info "installing rustup and Rust $RustVersion"
            Get-Download $url $installer
            Get-Download "$url.sha256" $shaFile
            $expected = ((Get-Content -LiteralPath $shaFile -Raw).Trim() -split "\s+")[0]
            Test-Sha256 $installer $expected
            Invoke-Native $installer @("-y", "--default-toolchain", $RustVersion, "--profile", "minimal", "--component", "clippy", "--component", "rustfmt", "--component", "rust-src", "--component", "llvm-tools")
        } finally {
            Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
        }
        Add-PathFront $CargoBin
    }
    if ($DryRun) {
        Write-Info "plan    verify pinned Rust $RustVersion toolchain and components with rustup show"
        return
    }
    Add-PathFront $CargoBin
    Push-Location $Root
    try {
        Invoke-Native "rustup" @("show")
        Invoke-Native "rustup" @("component", "add", "clippy", "rustfmt", "rust-src", "llvm-tools")
    } finally {
        Pop-Location
    }
    $installed = Get-ToolVersion "rustc"
    if ($installed -ne $RustVersion) {
        Stop-WithError "expected Rust $RustVersion after rustup setup, found $installed"
    }
    Write-Ok "rustc"
}

function Ensure-Node {
    if ($script:nodeChecked) {
        return
    }
    $script:nodeChecked = $true
    if (Get-Command "node" -ErrorAction SilentlyContinue) {
        $majorText = & node -p "Number(process.versions.node.split('.')[0])" 2>$null | Select-Object -First 1
        if ($majorText -match "^\d+$" -and ([int]$majorText -ge $NodeMinMajor)) {
            Write-Ok "node"
            return
        }
    }
    if ($DryRun) {
        Write-Plan "node $NodeMinMajor+" "official nodejs.org release archive"
        $script:needNodeDir = $true
        return
    }
    $nodeArch = if ($Arch -eq "arm64") { "arm64" } else { "x64" }
    $tmp = New-TempDir
    try {
        Write-Info "installing Node.js $NodeMinMajor (latest release)"
        $shasumsFile = Join-Path $tmp "SHASUMS256.txt"
        Get-Download "https://nodejs.org/dist/latest-v$NodeMinMajor.x/SHASUMS256.txt" $shasumsFile
        $pattern = '  node-v[0-9.]+-win-' + $nodeArch + '\.zip$'
        $line = Get-Content -LiteralPath $shasumsFile | Where-Object { $_ -match $pattern } | Select-Object -First 1
        if (-not $line) {
            Stop-WithError "could not find a Node.js $NodeMinMajor archive for win-$nodeArch"
        }
        $parts = ($line.Trim() -split "\s+")
        $expected = $parts[0]
        $filename = $parts[1]
        if ($filename -notmatch "^node-v([0-9.]+)-") {
            Stop-WithError "could not parse Node.js version from $filename"
        }
        $version = $Matches[1]
        $archive = Join-Path $tmp $filename
        Get-Download "https://nodejs.org/dist/v$version/$filename" $archive
        Test-Sha256 $archive $expected
        $extracted = Join-Path $tmp "extracted"
        Expand-ToolArchive $archive $extracted
        $unpacked = Join-Path $extracted $filename.Replace(".zip", "")
        if (-not (Test-Path -LiteralPath $unpacked -PathType Container)) {
            $unpacked = (Get-ChildItem -LiteralPath $extracted -Directory | Select-Object -First 1).FullName
        }
        if (Test-Path -LiteralPath $NodeDir) {
            Remove-Item -LiteralPath $NodeDir -Recurse -Force
        }
        New-Item -ItemType Directory -Force -Path $ToolsDir | Out-Null
        Move-Item -LiteralPath $unpacked -Destination $NodeDir
    } finally {
        Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
    }
    Add-PathFront $NodeDir
    $script:needNodeDir = $true
    Write-Ok "node"
}

function Ensure-Pnpm {
    if (Test-ToolAtLeast "pnpm" $PnpmVersion) {
        Write-Ok "pnpm"
        return
    }
    Ensure-Node
    if ($DryRun) {
        Write-Plan "pnpm $PnpmVersion" "npm global prefix under tools directory"
        $script:needPnpmDir = $true
        return
    }
    $npm = Get-Command "npm.cmd" -ErrorAction SilentlyContinue
    if (-not $npm) {
        $npm = Get-Command "npm" -ErrorAction SilentlyContinue
    }
    if (-not $npm) {
        Stop-WithError "npm was not found after Node.js setup"
    }
    Write-Info "installing pnpm $PnpmVersion"
    New-Item -ItemType Directory -Force -Path $PnpmPrefix | Out-Null
    $npmArgs = @("install", "--global", "--prefix", $PnpmPrefix, "--no-audit", "--no-fund")
    $npmVersion = & $npm.Source --version 2>$null | Select-Object -First 1
    $npmMajor = 0
    if ("$npmVersion" -match "^(\d+)") { $npmMajor = [int]$Matches[1] }
    if ($npmMajor -ge 12) { $npmArgs += "--allow-scripts=pnpm" }
    $npmArgs += "pnpm@$PnpmVersion"
    Invoke-Native $npm.Source $npmArgs
    Add-PathFront $PnpmPrefix
    $script:needPnpmDir = $true
    Write-Ok "pnpm"
}

function Ensure-Gitleaks {
    if (Test-ToolAtLeast "gitleaks" $GitleaksVersion) {
        Write-Ok "gitleaks"
        return
    }
    if ($DryRun) {
        Write-Plan "gitleaks" $GitleaksVersion
        $script:needBinDir = $true
        return
    }
    $archName = if ($Arch -eq "arm64") { "arm64" } else { "x64" }
    $file = "gitleaks_${GitleaksVersion}_windows_${archName}.zip"
    $base = "https://github.com/gitleaks/gitleaks/releases/download/v$GitleaksVersion"
    $tmp = New-TempDir
    try {
        Write-Info "installing gitleaks $GitleaksVersion"
        $archive = Join-Path $tmp $file
        $checksums = Join-Path $tmp "checksums.txt"
        Get-Download "$base/$file" $archive
        Get-Download "$base/gitleaks_${GitleaksVersion}_checksums.txt" $checksums
        $expected = $null
        foreach ($line in (Get-Content -LiteralPath $checksums)) {
            $parts = ($line.Trim() -split "\s+")
            if ($parts.Length -ge 2 -and $parts[1] -eq $file) {
                $expected = $parts[0]
                break
            }
        }
        if (-not $expected) {
            Stop-WithError "gitleaks checksum entry for $file was not found"
        }
        Test-Sha256 $archive $expected
        $extracted = Join-Path $tmp "extracted"
        Expand-ToolArchive $archive $extracted
        Install-Binary (Find-ExtractedBinary $extracted "gitleaks.exe") "gitleaks.exe"
    } finally {
        Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
    }
    Add-PathFront $BinDir
    $script:needBinDir = $true
    Write-Ok "gitleaks"
}

function Ensure-Typos {
    if (Test-ToolAtLeast "typos" $TyposVersion) {
        Write-Ok "typos"
        return
    }
    if ($DryRun) {
        Write-Plan "typos" $TyposVersion
        $script:needBinDir = $true
        return
    }
    $triple = if ($Arch -eq "arm64") { "aarch64-pc-windows-msvc" } else { "x86_64-pc-windows-msvc" }
    $file = "typos-v$TyposVersion-$triple.zip"
    Write-Info "installing typos $TyposVersion"
    Install-ArchiveTool "typos" "https://github.com/crate-ci/typos/releases/download/v$TyposVersion/$file" $file
    Write-Ok "typos"
}

function Ensure-Shellcheck {
    if (Test-ToolAtLeast "shellcheck" $ShellcheckVersion) {
        Write-Ok "shellcheck"
        return
    }
    if ($DryRun) {
        Write-Plan "shellcheck" $ShellcheckVersion
        $script:needBinDir = $true
        return
    }
    $file = "shellcheck-v$ShellcheckVersion.zip"
    Write-Info "installing shellcheck $ShellcheckVersion"
    Install-ArchiveTool "shellcheck" "https://github.com/koalaman/shellcheck/releases/download/v$ShellcheckVersion/$file" $file
    Write-Ok "shellcheck"
}

function Ensure-Typst {
    if (Get-Command "typst" -ErrorAction SilentlyContinue) {
        if ((Get-ToolVersion "typst") -eq $TypstVersion) {
            Write-Ok "typst"
            return
        }
    }
    if ($DryRun) {
        Write-Plan "typst" $TypstVersion
        $script:needBinDir = $true
        return
    }
    $triple = if ($Arch -eq "arm64") { "aarch64-pc-windows-msvc" } else { "x86_64-pc-windows-msvc" }
    $file = "typst-$triple.zip"
    Write-Info "installing typst $TypstVersion"
    Install-ArchiveTool "typst" "https://github.com/typst/typst/releases/download/v$TypstVersion/$file" $file
    Write-Ok "typst"
}

function Ensure-AstGrep {
    if (Test-ToolAtLeast "ast-grep" $AstGrepVersion) {
        Write-Ok "ast-grep"
        return
    }
    if ($DryRun) {
        Write-Plan "ast-grep" $AstGrepVersion
        $script:needBinDir = $true
        return
    }
    $triple = if ($Arch -eq "arm64") { "aarch64-pc-windows-msvc" } else { "x86_64-pc-windows-msvc" }
    $file = "app-$triple.zip"
    $tmp = New-TempDir
    try {
        Write-Info "installing ast-grep $AstGrepVersion"
        $archive = Join-Path $tmp $file
        Get-Download "https://github.com/ast-grep/ast-grep/releases/download/$AstGrepVersion/$file" $archive
        $extracted = Join-Path $tmp "extracted"
        Expand-ToolArchive $archive $extracted
        Install-Binary (Find-ExtractedBinary $extracted "ast-grep.exe") "ast-grep.exe"
        $sg = Get-ChildItem -LiteralPath $extracted -Recurse -File -Filter "sg.exe" | Select-Object -First 1
        if ($sg) {
            Install-Binary $sg.FullName "sg.exe"
        }
    } finally {
        Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
    }
    Add-PathFront $BinDir
    $script:needBinDir = $true
    Write-Ok "ast-grep"
}

function Ensure-PythonRequirementTool([string]$Tool, [string]$Requirements) {
    if (Get-Command $Tool -ErrorAction SilentlyContinue) {
        Write-Ok $Tool
        return
    }
    if ($DryRun) {
        Write-Plan $Tool "hash-pinned $Requirements"
        $script:needBinDir = $true
        return
    }
    $python = Ensure-Python
    $venv = Join-Path $VenvDir $Tool
    New-Item -ItemType Directory -Force -Path $VenvDir | Out-Null
    $venvPython = Join-Path $venv "Scripts\python.exe"
    if (-not (Test-Path -LiteralPath $venvPython -PathType Leaf)) {
        $venvArgs = @()
        for ($i = 1; $i -lt $python.Length; $i++) {
            $venvArgs += $python[$i]
        }
        $venvArgs += @("-m", "venv", $venv)
        Invoke-Native $python[0] $venvArgs
    }
    Write-Info "installing $Tool from $Requirements"
    $requirementsPath = Join-Path $Root ($Requirements -replace "/", "\")
    Invoke-Native $venvPython @("-m", "pip", "install", "--disable-pip-version-check", "--require-hashes", "--no-deps", "-r", $requirementsPath)
    New-Item -ItemType Directory -Force -Path $BinDir | Out-Null
    $shimPath = Join-Path $BinDir "$Tool.cmd"
    $shim = "@echo off`r`n`"%~dp0..\venvs\$Tool\Scripts\$Tool.exe`" %*`r`n"
    Set-Content -LiteralPath $shimPath -Value $shim -Encoding Ascii -NoNewline
    Add-PathFront $BinDir
    $script:needBinDir = $true
    Write-Ok $Tool
}

function Ensure-CargoTool([string]$Tool, [string]$Crate, [string]$Version) {
    if (Test-ToolAtLeast $Tool $Version) {
        Write-Ok $Tool
        return
    }
    if ($DryRun) {
        Write-Plan $Tool $Version
        return
    }
    Write-Info "installing $Tool $Version with cargo"
    Invoke-Native "cargo" @("install", "--locked", "--version", $Version, $Crate)
    Write-Ok $Tool
}

function Ensure-Hooks {
    if ($NoHooks) {
        return
    }
    if ($DryRun) {
        Write-Host "[dry-run] git config core.hooksPath .githooks"
        return
    }
    Invoke-Native "git" @("config", "core.hooksPath", ".githooks")
    Write-Info "ok      git hooks (.githooks; run from Git Bash or WSL)"
}

function Ensure-FrontendDependencies {
    if ($DryRun) {
        Write-Host "[dry-run] (cd crates/net-ui/web && pnpm install --frozen-lockfile)"
        return
    }
    $pnpm = Get-PnpmExecutable
    if (-not $pnpm) {
        Stop-WithError "pnpm was not found after installation"
    }
    Write-Info "installing frontend dependencies"
    Push-Location (Join-Path $Root "crates\net-ui\web")
    try {
        Invoke-Native $pnpm @("install", "--frozen-lockfile")
    } finally {
        Pop-Location
    }
}

function Ensure-CargoFetch {
    if ($DryRun) {
        Write-Host "[dry-run] cargo fetch --locked"
        return
    }
    Write-Info "fetching Rust workspace dependencies"
    Push-Location $Root
    try {
        Invoke-Native "cargo" @("fetch", "--locked")
    } finally {
        Pop-Location
    }
}

function Ensure-VerificationTools {
    $nightlyInstalled = $false
    if (Get-Command "rustup" -ErrorAction SilentlyContinue) {
        $toolchains = & rustup toolchain list 2>$null
        foreach ($line in $toolchains) {
            if ($line -match "^nightly([- ]|$)") {
                $nightlyInstalled = $true
                break
            }
        }
        if ($nightlyInstalled) {
            $components = & rustup component list --installed --toolchain nightly 2>$null
            $hasMiri = $false
            foreach ($line in $components) {
                if ($line -match "^miri") {
                    $hasMiri = $true
                    break
                }
            }
            if (-not $hasMiri) {
                $nightlyInstalled = $false
            }
        }
    }
    if (-not $nightlyInstalled) {
        if ($DryRun) {
            Write-Plan "nightly Rust" "minimal profile with miri and rust-src components"
        } else {
            Write-Info "installing nightly Rust with miri and rust-src"
            Invoke-Native "rustup" @("toolchain", "install", "nightly", "--profile", "minimal", "--component", "miri", "--component", "rust-src")
        }
    } else {
        Write-Host "ok      nightly Rust with miri"
    }
    Ensure-CargoTool "cargo-nextest" "cargo-nextest" $CargoNextestVersion
    Ensure-CargoTool "cargo-llvm-cov" "cargo-llvm-cov" $CargoLlvmCovVersion
    $kaniInstalled = $false
    if (Get-Command "cargo-kani" -ErrorAction SilentlyContinue) { $kaniInstalled = $true }
    if (Get-Command "kani" -ErrorAction SilentlyContinue) { $kaniInstalled = $true }
    if ($kaniInstalled) {
        Write-Host "ok      kani"
    } elseif ($DryRun) {
        Write-Plan "kani" $KaniVersion
    } else {
        Write-Info "installing Kani $KaniVersion"
        Invoke-Native "cargo" @("install", "kani-verifier", "--version", $KaniVersion, "--locked")
        Write-Host "ok      kani"
    }
    if ($DryRun) {
        Write-Host "[dry-run] (cd crates/net-ui/web && pnpm exec playwright install chromium webkit)"
    } else {
        $pnpm = Get-PnpmExecutable
        Write-Info "installing Playwright browsers (chromium, webkit)"
        Push-Location (Join-Path $Root "crates\net-ui\web")
        try {
            Invoke-Native $pnpm @("exec", "playwright", "install", "chromium", "webkit")
        } finally {
            Pop-Location
        }
    }
}

if ($Lint) {
    Write-Info "scope: core + lint suite (tools dir: $ToolsDir)"
} else {
    Write-Info "scope: core (tools dir: $ToolsDir)"
}
if ($DryRun) {
    Write-Info "dry-run: no changes will be made"
}
if (-not (Confirm-Action "Install missing quantlinks development dependencies?")) {
    Stop-WithError "aborted"
}

if (Test-Path -LiteralPath $BinDir) { Add-PathFront $BinDir }
if (Test-Path -LiteralPath $CargoBin) { Add-PathFront $CargoBin }
if (Test-Path -LiteralPath $NodeDir) { Add-PathFront $NodeDir }
if (Test-Path -LiteralPath $PnpmPrefix) { Add-PathFront $PnpmPrefix }

Ensure-SystemPrerequisites
Ensure-Rust
Ensure-Node
Ensure-Pnpm
Ensure-Hooks
Ensure-FrontendDependencies
Ensure-CargoFetch

if ($Lint) {
    Ensure-Gitleaks
    Ensure-AstGrep
    Ensure-PythonRequirementTool "semgrep" ".github/requirements/semgrep.txt"
    Ensure-PythonRequirementTool "reuse" ".github/requirements/reuse.txt"
    Ensure-CargoTool "cargo-deny" "cargo-deny" $CargoDenyVersion
    Ensure-Typos
    Ensure-Shellcheck
    Ensure-Typst
}

if ($Verification) {
    Ensure-VerificationTools
}

if ($needBinDir) { Add-UserPathEntry $BinDir }
if ($needNodeDir) { Add-UserPathEntry $NodeDir }
if ($needPnpmDir) { Add-UserPathEntry $PnpmPrefix }

if ($DryRun) {
    Write-Info "dry-run complete"
    exit 0
}

Write-Info "verifying installed tools"
$required = @("cargo", "rustc", "node", "pnpm", "git")
$python = Get-PythonCommand
if (-not $python) {
    Stop-WithError "Python 3 was not found on PATH"
}
if ($Lint) {
    $required += @("gitleaks", "ast-grep", "semgrep", "cargo-deny", "reuse", "typos", "shellcheck", "typst")
}
$missing = @()
foreach ($tool in $required) {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) {
        $missing += $tool
    }
}
if ($missing.Length -gt 0) {
    Stop-WithError ("missing tools after installation: " + ($missing -join ", "))
}
if (-not (Test-ToolAtLeast "pnpm" $PnpmVersion)) {
    Stop-WithError "pnpm $PnpmVersion or newer was not found after installation"
}
$nodeMajorText = & node -p "Number(process.versions.node.split('.')[0])" 2>$null | Select-Object -First 1
if (-not ($nodeMajorText -match "^\d+$") -or ([int]$nodeMajorText -lt $NodeMinMajor)) {
    Stop-WithError "Node.js $NodeMinMajor or newer was not found after installation"
}

Write-Info "all requested development tools are ready"
if ($env:SHELL -notmatch "bash" -and -not (Get-Command "bash" -ErrorAction SilentlyContinue)) {
    Write-Warning "developer shell scripts (scripts/*.sh) require Git Bash or WSL; run them from a Git Bash terminal"
}
