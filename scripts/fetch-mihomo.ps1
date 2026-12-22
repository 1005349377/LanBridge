#requires -Version 5.1
<#
.SYNOPSIS
    Download the pinned Mihomo sidecar binary for LanBridge.

.DESCRIPTION
    The 61 MB Mihomo executable is intentionally NOT stored in Git.
    This script downloads the pinned release archive from GitHub
    (optionally through a mirror prefix), verifies the archive SHA-256,
    extracts the executable, verifies its SHA-256 again, and places it at
    src-tauri/binaries/mihomo-x86_64-pc-windows-msvc.exe.

    The pinned version and hashes must match src-tauri/src/mihomo/binary.rs
    (EXPECTED_VERSION / EXPECTED_SHA256).

.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts/fetch-mihomo.ps1

.EXAMPLE
    # GitHub is slow on this machine: use a proxy prefix before the full URL
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts/fetch-mihomo.ps1 -Mirror https://gh-proxy.com/

.EXAMPLE
    # Offline: reuse an archive that was already downloaded by other means
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts/fetch-mihomo.ps1 -ZipPath D:\tmp\mihomo.zip
#>
[CmdletBinding()]
param(
    [string]$Mirror = "",
    [string]$ZipPath = "",
    [string]$Destination = "",
    [switch]$Force
)

$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

# ---- Pinned release (keep in sync with src-tauri/src/mihomo/binary.rs) ----
$Version        = "1.19.35"
$AssetName      = "mihomo-windows-amd64-v$Version.zip"
$ReleaseUrl     = "https://github.com/MetaCubeX/mihomo/releases/download/v$Version/$AssetName"
$ExpectedZipSha = "802bfedf75c9ae55dbf8140941467dffb38750e802a2332dc3f6ad66fc436a18"
$InnerExeName   = "mihomo-windows-amd64.exe"
$ExpectedExeSha = "ae3ac5ffb692123e0ab06a0a2620a73381d945a5222ed9c3a843038e0c203db0"
# ---------------------------------------------------------------------------

function Get-Sha256([string]$Path) {
    return (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
}

$repoRoot = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($Destination)) {
    $Destination = Join-Path $repoRoot "src-tauri\binaries\mihomo-x86_64-pc-windows-msvc.exe"
}
$targetDir = Split-Path -Parent $Destination

if ((Test-Path -LiteralPath $Destination) -and (-not $Force)) {
    $current = Get-Sha256 $Destination
    if ($current -eq $ExpectedExeSha) {
        Write-Host "[ok] Mihomo v$Version already present and verified: $Destination"
        exit 0
    }
    Write-Host "[warn] Existing file does not match the pinned SHA-256, re-fetching: $Destination"
}

$cacheDir = Join-Path $env:TEMP "lanbridge-mihomo"
New-Item -ItemType Directory -Force -Path $cacheDir | Out-Null
$zipFile = if ([string]::IsNullOrWhiteSpace($ZipPath)) { Join-Path $cacheDir $AssetName } else { $ZipPath }

$needDownload = $true
if (Test-Path -LiteralPath $zipFile) {
    $cached = Get-Sha256 $zipFile
    if ($cached -eq $ExpectedZipSha) {
        Write-Host "[ok] Using cached archive: $zipFile"
        $needDownload = $false
    } elseif (-not [string]::IsNullOrWhiteSpace($ZipPath)) {
        throw "Provided -ZipPath does not match the expected SHA-256.`n  file:     $cached`n  expected: $ExpectedZipSha"
    } else {
        Remove-Item -LiteralPath $zipFile -Force
    }
}

if ($needDownload) {
    $url = if ([string]::IsNullOrWhiteSpace($Mirror)) { $ReleaseUrl } else { $Mirror.TrimEnd("/") + "/" + $ReleaseUrl }
    Write-Host "[info] Downloading $AssetName (about 22 MB)"
    Write-Host "[info] From: $url"
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    try {
        Invoke-WebRequest -Uri $url -OutFile $zipFile -UseBasicParsing
    } catch {
        throw "Download failed: $($_.Exception.Message)`nTry again with -Mirror <proxy prefix> or pass a locally downloaded archive via -ZipPath."
    }
    $gotZipSha = Get-Sha256 $zipFile
    if ($gotZipSha -ne $ExpectedZipSha) {
        Remove-Item -LiteralPath $zipFile -Force -ErrorAction SilentlyContinue
        throw "Archive SHA-256 mismatch.`n  got:      $gotZipSha`n  expected: $ExpectedZipSha"
    }
    Write-Host "[ok] Archive SHA-256 verified"
}

$extractDir = Join-Path $cacheDir ("extract-" + [Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $extractDir | Out-Null
try {
    Expand-Archive -LiteralPath $zipFile -DestinationPath $extractDir -Force
    $inner = Join-Path $extractDir $InnerExeName
    if (-not (Test-Path -LiteralPath $inner)) {
        throw "Archive does not contain $InnerExeName"
    }
    $gotExeSha = Get-Sha256 $inner
    if ($gotExeSha -ne $ExpectedExeSha) {
        throw "Executable SHA-256 mismatch.`n  got:      $gotExeSha`n  expected: $ExpectedExeSha"
    }
    New-Item -ItemType Directory -Force -Path $targetDir | Out-Null
    Copy-Item -LiteralPath $inner -Destination $Destination -Force
} finally {
    Remove-Item -LiteralPath $extractDir -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host "[ok] Installed Mihomo v$Version to $Destination"
Write-Host "[ok] SHA-256: $ExpectedExeSha"
exit 0
