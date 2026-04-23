[CmdletBinding()]
param(
    [string]$ReleaseRoot,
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
$installers = @()
if (Test-Path $bundleRoot) {
    $installers = Get-ChildItem -Path $bundleRoot -Recurse -File -ErrorAction SilentlyContinue |
        Where-Object { $_.Extension -in @(".msi", ".exe") -and $_.Length -gt 0 }
}

if ($installers.Count -eq 0) {
    if ($AllowPortableOnly) {
        Write-Host "[M6][WARN] Installer bundle not found; portable-only check allowed."
    }
    else {
        throw "Missing installer bundle under: $bundleRoot"
    }
}
else {
    foreach ($installer in $installers) {
        Write-Host "[M6][PASS] Installer candidate: $($installer.FullName)"
    }
}

Write-Host "[M6][PASS] M6 package check passed"
