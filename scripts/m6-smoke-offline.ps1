[CmdletBinding()]
param(
    [switch]$SkipFrontendBuild,
    [switch]$SkipDesktopBuild
)

$ErrorActionPreference = "Stop"
$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")

function Write-Step {
    param([string]$Message)
    Write-Host "[M6][STEP] $Message"
}

function Write-Pass {
    param([string]$Message)
    Write-Host "[M6][PASS] $Message"
}

function Invoke-Native {
    param(
        [string]$Name,
        [string]$File,
        [string[]]$Arguments,
        [string]$WorkingDirectory = $RepoRoot
    )

    Write-Step $Name
    Push-Location $WorkingDirectory
    try {
        & $File @Arguments
        $exitCode = $LASTEXITCODE
    }
    finally {
        Pop-Location
    }

    if ($exitCode -ne 0) {
        throw "$Name failed with exit code $exitCode"
    }
    Write-Pass $Name
}

function Assert-Command {
    param([string]$Name)
    if (-not (Get-Command $Name -ErrorAction SilentlyContinue)) {
        throw "Required command not found in PATH: $Name"
    }
}

function Assert-DemoTask {
    param(
        [string]$Path,
        [string]$ExpectedDisplayName
    )

    if (-not (Test-Path $Path)) {
        throw "Missing demo task: $Path"
    }
    $payload = Get-Content -Raw $Path | ConvertFrom-Json
    if ($payload.display_name -ne $ExpectedDisplayName) {
        throw "Unexpected display_name in $Path"
    }
    if (-not $payload.raw_input_lines -or $payload.raw_input_lines.Count -lt 1) {
        throw "Demo task has no raw_input_lines: $Path"
    }
}

Write-Step "Validate M6 demo task JSON files"
Assert-DemoTask -Path (Join-Path $RepoRoot "examples\m6-demo-task-offline.json") -ExpectedDisplayName "m6-demo-offline"
Assert-DemoTask -Path (Join-Path $RepoRoot "examples\m6-demo-task-online.json") -ExpectedDisplayName "m6-demo-online"
Write-Pass "Demo task JSON files match the frozen create-task payload shape"

Assert-Command "cargo"
if (-not $SkipFrontendBuild) {
    Assert-Command "npm"
}

Invoke-Native -Name "Offline runtime, default settings, second-start, and mirror artifact tests" `
    -File "cargo" `
    -Arguments @("test", "-p", "paperdesk-core", "--test", "m6_release", "--", "--nocapture")

if (-not $SkipFrontendBuild) {
    Invoke-Native -Name "Desktop UI production build" `
        -File "npm" `
        -Arguments @("run", "build") `
        -WorkingDirectory (Join-Path $RepoRoot "apps\desktop-ui")
}

if (-not $SkipDesktopBuild) {
    Invoke-Native -Name "Tauri desktop debug build" `
        -File "cargo" `
        -Arguments @("build", "-p", "paperdesk-desktop")

    $debugExe = Join-Path $RepoRoot "target\debug\paperdesk-desktop.exe"
    if (-not (Test-Path $debugExe)) {
        throw "Expected debug desktop executable was not produced: $debugExe"
    }
    Write-Pass "Debug desktop executable exists: $debugExe"
}

Write-Pass "M6 offline smoke passed"
