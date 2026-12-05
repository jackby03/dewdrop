# Smoke test for the Open Pocket local API.
#
# Starts a headless API (`pocket serve`), sends the same requests the browser
# extension makes and checks status codes and CORS headers. Exits non-zero when
# something fails, so it can be used in CI.
#
#   pwsh -NoProfile -File scripts/smoke-api.ps1
#   pwsh -NoProfile -File scripts/smoke-api.ps1 -Port 47851 -Keep
#
# Requires a built CLI: cargo build -p pocket-cli

param(
    [string]$WorkDir = ".dsh-tmp/smoke-api",
    [int]$Port = 47831,
    [string]$Fixture = "shared/fixtures/article-notas.html",
    [switch]$Keep
)

$ErrorActionPreference = "Stop"
# Resolve the repository root from the script location so it works from any cwd.
$root = Split-Path -Parent $PSScriptRoot
$pocket = Join-Path $root "target/debug/pocket.exe"

if (-not (Test-Path $pocket)) {
    throw "Falta $pocket. Ejecuta: cargo build -p pocket-cli"
}

$work = Join-Path $root $WorkDir
$config = Join-Path $work "config.json"
$library = Join-Path $work "library"
New-Item -ItemType Directory -Force $work | Out-Null

$results = [System.Collections.Generic.List[object]]::new()

function Check {
    param(
        [string]$Name,
        [scriptblock]$Body
    )
    try {
        $detail = & $Body
        $results.Add([pscustomobject]@{ Name = $Name; Ok = $true; Detail = $detail })
    } catch {
        $results.Add([pscustomobject]@{ Name = $Name; Ok = $false; Detail = $_.Exception.Message })
    }
}

$stdout = Join-Path $work "serve.out"
$stderr = Join-Path $work "serve.err"
Remove-Item $stdout, $stderr -ErrorAction SilentlyContinue

$process = Start-Process -FilePath $pocket `
    -ArgumentList @("--config", $config, "--library", $library, "serve", "--print-token", "--port", $Port) `
    -RedirectStandardOutput $stdout -RedirectStandardError $stderr -PassThru -NoNewWindow

try {
    $info = $null
    for ($attempt = 0; $attempt -lt 60; $attempt++) {
        Start-Sleep -Milliseconds 200
        if (Test-Path $stdout) {
            $line = Get-Content $stdout -ErrorAction SilentlyContinue | Where-Object { $_.Trim().StartsWith("{") } | Select-Object -First 1
            if ($line) {
                $info = $line | ConvertFrom-Json
                break
            }
        }
        if ($process.HasExited) { break }
    }
    if (-not $info) {
        throw "La API no arrancó. stderr: $(Get-Content $stderr -ErrorAction SilentlyContinue | Out-String)"
    }

    $base = $info.baseUrl
    $token = $info.token
    $auth = @{ Authorization = "Bearer $token" }
    $extensionOrigin = "chrome-extension://abcdefghijklmnopabcdefghijklmnop"
    $extensionHeaders = @{
        Authorization = "Bearer $token"
        Origin        = $extensionOrigin
    }

    Write-Output "API en $base (token ${token:0:4}…)"

    Check "health responde y exige token" {
        $health = Invoke-RestMethod -Uri "$base/v1/health" -Headers $auth -TimeoutSec 10
        if ($health.status -ne "ok") { throw "estado inesperado: $($health.status)" }
        if (-not $health.tokenRequired) { throw "tokenRequired debería ser true" }
        "versión $($health.version), $($health.articles) artículos"
    }

    Check "sin token devuelve 401" {
        try {
            Invoke-WebRequest -Uri "$base/v1/health" -TimeoutSec 10 | Out-Null
        } catch {
            $status = [int]$_.Exception.Response.StatusCode
            if ($status -ne 401) { throw "se esperaba 401, llegó $status" }
            return "401"
        }
        throw "la petición sin token no falló"
    }

    Check "preflight CORS desde una extensión" {
        $response = Invoke-WebRequest -Uri "$base/v1/articles" -Method Options -TimeoutSec 10 -Headers @{
            Origin                         = $extensionOrigin
            "Access-Control-Request-Method" = "POST"
            "Access-Control-Request-Headers" = "authorization,content-type"
        }
        if ($response.StatusCode -ne 204) { throw "se esperaba 204, llegó $($response.StatusCode)" }
        $allowed = $response.Headers["Access-Control-Allow-Origin"]
        if ($allowed -ne $extensionOrigin) { throw "origen no reflejado: $allowed" }
        $privateNetwork = $response.Headers["Access-Control-Allow-Private-Network"]
        if ($privateNetwork -ne "true") { throw "falta Access-Control-Allow-Private-Network" }
        "204 con cabeceras CORS"
    }

    Check "un sitio web no puede usar la API" {
        try {
            Invoke-WebRequest -Uri "$base/v1/health" -Method Options -Headers @{
                Origin = "https://sitio-malicioso.example"
            } -TimeoutSec 10 | Out-Null
        } catch {
            $status = [int]$_.Exception.Response.StatusCode
            if ($status -ne 403) { throw "se esperaba 403, llegó $status" }
            return "403"
        }
        throw "el preflight de un sitio web no fue rechazado"
    }

    Check "guardar como lo hace la extensión" {
        $html = Get-Content (Join-Path $root $Fixture) -Raw
        $body = @{
            url   = "https://cuaderno.example/desde-extension-smoke"
            title = "Guardado desde la extensión"
            html  = $html
            tags  = @("extension", "smoke")
        } | ConvertTo-Json -Depth 5
        $response = Invoke-RestMethod -Uri "$base/v1/articles" -Method Post -Headers $extensionHeaders `
            -ContentType "application/json" -Body $body -TimeoutSec 30
        if (-not $response.id) { throw "sin id en la respuesta" }
        if ($response.extractionFailed) { throw "la extracción falló: $($response.message)" }
        "id $($response.id), $($response.wordCount) palabras"
    }

    Check "el artículo aparece en la búsqueda" {
        $list = Invoke-RestMethod -Uri "$base/v1/articles?q=ficheros%20planos" -Headers $auth -TimeoutSec 10
        if ($list.count -lt 1) { throw "no se encontró el artículo guardado" }
        "$($list.count) resultado(s)"
    }

    Check "cambiar estado y etiquetas" {
        $list = Invoke-RestMethod -Uri "$base/v1/articles?q=desde-extension-smoke" -Headers $auth -TimeoutSec 10
        $id = $list.items[0].id
        $patch = @{ status = "read"; favorite = $true; notes = "nota del smoke test" } | ConvertTo-Json
        $article = Invoke-RestMethod -Uri "$base/v1/articles/$id" -Method Patch -Headers $auth `
            -ContentType "application/json" -Body $patch -TimeoutSec 10
        if ($article.status -ne "read") { throw "el estado no se actualizó" }
        "estado $($article.status)"
    }

    Check "estado de sincronización sin remoto" {
        $sync = Invoke-RestMethod -Uri "$base/v1/sync" -Headers $auth -TimeoutSec 20
        if ($sync.hasRemote) { throw "no debería haber remoto en el smoke test" }
        "git disponible: $($sync.gitAvailable)"
    }

    Check "URL inválida devuelve 400 con código" {
        $body = @{ url = "javascript:alert(1)" } | ConvertTo-Json
        try {
            Invoke-RestMethod -Uri "$base/v1/articles" -Method Post -Headers $auth -ContentType "application/json" -Body $body -TimeoutSec 10 | Out-Null
        } catch {
            $status = [int]$_.Exception.Response.StatusCode
            $payload = $_.ErrorDetails.Message | ConvertFrom-Json
            if ($status -ne 400) { throw "se esperaba 400, llegó $status" }
            if ($payload.error.code -ne "invalid_url") { throw "código inesperado: $($payload.error.code)" }
            return "400 invalid_url"
        }
        throw "la URL inválida fue aceptada"
    }
} finally {
    if (-not $process.HasExited) {
        Stop-Process -Id $process.Id -Force
        $process.WaitForExit(5000) | Out-Null
    }
}

$failed = @($results | Where-Object { -not $_.Ok })
$results | Format-Table -AutoSize Name, Ok, Detail | Out-String -Width 160 | Write-Output

if ($failed.Count -gt 0) {
    Write-Output "FALLARON $($failed.Count) de $($results.Count) comprobaciones"
    exit 1
}

Write-Output "OK: $($results.Count) comprobaciones superadas"
if (-not $Keep) {
    Remove-Item (Join-Path $work "library") -Recurse -Force -ErrorAction SilentlyContinue
}
exit 0
