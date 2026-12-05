# Full local quality gate for open-raindrop.
#
#   pwsh -NoProfile -File scripts/qa-gate.ps1
#   pwsh -NoProfile -File scripts/qa-gate.ps1 -Performance
#
# Runs formatting, clippy, workspace tests (including the Raindrop round-trip
# fixtures), the extension typecheck/build/tests and the HTTP smoke test. The
# optional -Performance switch also runs the 10 000 bookmark benchmark.
#
# It points TEMP/TMP at the workspace because some sandboxes deny the system
# temp directory to test binaries.

param(
    [switch]$Performance
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$temp = Join-Path $root ".dsh-tmp/qa-temp"
New-Item -ItemType Directory -Force $temp | Out-Null
$env:TEMP = $temp
$env:TMP = $temp

$results = [System.Collections.Generic.List[object]]::new()

function Invoke-Gate {
    param(
        [string]$Name,
        [scriptblock]$Body
    )
    $started = Get-Date
    Write-Output "==> $Name"
    & $Body
    if ($LASTEXITCODE -ne 0) {
        throw "$Name falló con código $LASTEXITCODE"
    }
    $seconds = [math]::Round(((Get-Date) - $started).TotalSeconds, 1)
    $script:results.Add([pscustomobject]@{ Name = $Name; Ok = $true; Detail = "$seconds s" })
}

try {
    Invoke-Gate "Formato" { cargo fmt --all -- --check }
    Invoke-Gate "Clippy" { cargo clippy --workspace --all-targets -- -D warnings }
    Invoke-Gate "Tests del workspace" { cargo test --workspace }
    Invoke-Gate "Puerta de la extensión" {
        Push-Location extension
        try {
            pnpm run typecheck
            if ($LASTEXITCODE -ne 0) { throw "typecheck falló" }
            pnpm run build
            if ($LASTEXITCODE -ne 0) { throw "build falló" }
            pnpm test
            if ($LASTEXITCODE -ne 0) { throw "tests fallaron" }
            pnpm run build:firefox
            if ($LASTEXITCODE -ne 0) { throw "build:firefox falló" }
        } finally {
            Pop-Location
        }
    }
    Invoke-Gate "Compilar CLI" { cargo build -p pocket-cli }
    Invoke-Gate "Smoke HTTP v1 + v2" { pwsh -NoProfile -File scripts/smoke-api.ps1 }
    if ($Performance) {
        Invoke-Gate "Rendimiento 10k" {
            cargo test -p pocket-core --release --test performance -- --ignored --nocapture
        }
    }
} catch {
    $results.Add([pscustomobject]@{ Name = "Puerta"; Ok = $false; Detail = $_.Exception.Message })
} finally {
    $failed = @($results | Where-Object { -not $_.Ok })
    $results | Format-Table -AutoSize Name, Ok, Detail | Out-String -Width 140 | Write-Output
    if ($failed.Count -gt 0) {
        Write-Output "PUERTA EN ROJO: $($failed.Count) paso(s) fallaron"
        exit 1
    }
    Write-Output "PUERTA VERDE: $($results.Count) pasos"
}
