[CmdletBinding()]
param(
    [string]$ReleaseRoot,
    [string]$ExpectedVersion = "1.1.0",
    [switch]$AllowPortableOnly
)

$ErrorActionPreference = "Stop"
$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")
if ([string]::IsNullOrWhiteSpace($ReleaseRoot)) {
    $ReleaseRoot = Join-Path $RepoRoot "target\release"
}

$ReleaseRoot = [System.IO.Path]::GetFullPath($ReleaseRoot)
$portableExe = Join-Path $ReleaseRoot "paperdesk-desktop.exe"
$bundleRoot = Join-Path $ReleaseRoot "bundle"
$expectedInstaller = Join-Path $bundleRoot "nsis\paperdesk_${ExpectedVersion}_x64-setup.exe"

Write-Host "[M6][STEP] Check portable Windows executable"
if (-not (Test-Path $portableExe)) {
    throw "Missing portable executable: $portableExe"
}
$portable = Get-Item $portableExe
if ($portable.Length -le 0) {
    throw "Portable executable is empty: $portableExe"
}
Write-Host "[M6][PASS] Portable executable: $($portable.FullName)"

Write-Host "[M6][STEP] Check Windows installer bundle"
if (-not (Test-Path $expectedInstaller)) {
    if ($AllowPortableOnly) {
        Write-Host "[M6][WARN] Expected installer not found; portable-only check allowed."
    }
    else {
        throw "Missing expected installer bundle: $expectedInstaller"
    }
}
else {
    $installer = Get-Item $expectedInstaller
    if ($installer.Length -le 0) {
        throw "Expected installer is empty: $expectedInstaller"
    }
    Write-Host "[M6][PASS] Installer bundle: $($installer.FullName)"
}

Write-Host "[M6][PASS] M6 package check passed"
