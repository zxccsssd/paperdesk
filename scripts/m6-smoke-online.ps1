[CmdletBinding()]
param(
    [string]$Doi = "10.1371/journal.pone.0000308",
    [string]$ContactEmail = $env:PAPERDESK_CONTACT_EMAIL
)

$ErrorActionPreference = "Stop"
$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")

if ([string]::IsNullOrWhiteSpace($ContactEmail)) {
    $ContactEmail = "researcher@example.com"
}

function Invoke-Native {
    param(
        [string]$Name,
        [string]$File,
        [string[]]$Arguments,
        [string]$WorkingDirectory = $RepoRoot
    )

    Write-Host "[M6][STEP] $Name"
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
    Write-Host "[M6][PASS] $Name"
}

if (-not (Get-Command "cargo" -ErrorAction SilentlyContinue)) {
    throw "Required command not found in PATH: cargo"
}

$previousDoi = $env:PAPERDESK_M6_ONLINE_DOI
$previousEmail = $env:PAPERDESK_CONTACT_EMAIL

try {
    $env:PAPERDESK_M6_ONLINE_DOI = $Doi
    $env:PAPERDESK_CONTACT_EMAIL = $ContactEmail

    Invoke-Native -Name "Real provider online minimal chain for $Doi" `
        -File "cargo" `
        -Arguments @("test", "-p", "provider-http", "--test", "m6_online_smoke", "--", "--ignored", "--nocapture")
}
finally {
    $env:PAPERDESK_M6_ONLINE_DOI = $previousDoi
    $env:PAPERDESK_CONTACT_EMAIL = $previousEmail
}

Write-Host "[M6][PASS] M6 online smoke passed"
