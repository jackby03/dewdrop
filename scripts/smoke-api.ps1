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
# Start from an empty library so counts and searches are deterministic.
Remove-Item $library -Recurse -Force -ErrorAction SilentlyContinue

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

    Check "crear colecciones anidadas (v2)" {
        $parentBody = @{ title = "QA smoke"; color = "#3b82f6"; view = "grid" } | ConvertTo-Json
        $parent = Invoke-RestMethod -Uri "$base/v1/collections" -Method Post -Headers $auth `
            -ContentType "application/json" -Body $parentBody -TimeoutSec 10
        if (-not $parent.id) { throw "la colección padre no tiene id" }
        if ($parent.path -ne "QA smoke") { throw "ruta inesperada: $($parent.path)" }
        $childBody = @{ title = "Rust smoke"; parentId = $parent.id; view = "list" } | ConvertTo-Json
        $child = Invoke-RestMethod -Uri "$base/v1/collections" -Method Post -Headers $auth `
            -ContentType "application/json" -Body $childBody -TimeoutSec 10
        if ($child.parentId -ne $parent.id) { throw "parentId inesperado: $($child.parentId)" }
        if ($child.path -ne "QA smoke/Rust smoke") { throw "ruta inesperada: $($child.path)" }
        $script:parentCollection = $parent.id
        $script:childCollection = $child.id
        "padre $($parent.id), hija $($child.path)"
    }

    Check "guardar marcador v2 en la colección" {
        $html = Get-Content (Join-Path $root $Fixture) -Raw
        $body = @{
            url          = "https://cuaderno.example/raindrop-smoke"
            title        = "Marcador v2 del smoke test"
            description  = "Descripción escrita por el usuario"
            html         = $html
            tags         = @("v2-smoke", "rapidez")
            collectionId = $script:childCollection
            type         = "article"
            favorite     = $true
        } | ConvertTo-Json -Depth 5
        $saved = Invoke-RestMethod -Uri "$base/v1/bookmarks" -Method Post -Headers $extensionHeaders `
            -ContentType "application/json" -Body $body -TimeoutSec 30
        if (-not $saved.id) { throw "sin id en la respuesta" }
        if ($saved.collectionId -ne $script:childCollection) { throw "colección inesperada: $($saved.collectionId)" }
        if ($saved.description -ne "Descripción escrita por el usuario") { throw "descripción perdida" }
        $script:smokeBookmark = $saved.id
        "id $($script:smokeBookmark) en $($script:childCollection)"
    }

    Check "la colección lista el marcador con sus hijas" {
        $list = Invoke-RestMethod -Uri "$base/v1/collections/$($script:parentCollection)/bookmarks?includeChildren=true" `
            -Headers $auth -TimeoutSec 10
        if ($list.total -lt 1) { throw "la colección padre no ve el marcador de la hija" }
        if (-not ($list.items | Where-Object { $_.id -eq $script:smokeBookmark })) {
            throw "el marcador no está en la lista"
        }
        "$($list.total) marcador(es) en el subárbol"
    }

    Check "búsqueda v2 con etiqueta y favorito" {
        $q = [uri]::EscapeDataString("#v2-smoke is:favorite")
        $found = Invoke-RestMethod -Uri "$base/v1/search?q=$q" -Headers $auth -TimeoutSec 10
        if (-not ($found.items | Where-Object { $_.id -eq $script:smokeBookmark })) {
            throw "la búsqueda no devolvió el marcador"
        }
        "$($found.total) resultado(s)"
    }

    Check "highlight creado, listado y editado" {
        $body = @{
            text     = "texto resaltado del smoke"
            note     = "nota del highlight"
            color    = "blue"
            position = @{ start = 3; end = 20 }
        } | ConvertTo-Json -Depth 4
        $highlight = Invoke-RestMethod -Uri "$base/v1/bookmarks/$($script:smokeBookmark)/highlights" `
            -Method Post -Headers $auth -ContentType "application/json" -Body $body -TimeoutSec 10
        if (-not $highlight.id) { throw "el highlight no tiene id" }
        if ($highlight.color -ne "blue") { throw "color inesperado: $($highlight.color)" }
        $global = Invoke-RestMethod -Uri "$base/v1/highlights?q=resaltado" -Headers $auth -TimeoutSec 10
        if ($global.total -lt 1) { throw "el highlight no aparece en la página global" }
        $patch = @{ note = "nota editada" } | ConvertTo-Json
        $edited = Invoke-RestMethod -Uri "$base/v1/highlights/$($highlight.id)" -Method Patch -Headers $auth `
            -ContentType "application/json" -Body $patch -TimeoutSec 10
        if ($edited.note -ne "nota editada") { throw "la nota no se actualizó" }
        $script:smokeHighlight = $highlight.id
        "$($global.total) highlight(s) en la página global"
    }

    Check "papelera: mover, listar y restaurar" {
        $deleted = Invoke-RestMethod -Uri "$base/v1/bookmarks/$($script:smokeBookmark)" -Method Delete `
            -Headers $auth -TimeoutSec 10
        if (-not $deleted.trashed) { throw "el marcador no se marcó como trashed" }
        $trash = Invoke-RestMethod -Uri "$base/v1/trash" -Headers $auth -TimeoutSec 10
        if (-not (@($trash) | Where-Object { $_.id -eq $script:smokeBookmark })) {
            throw "el marcador no está en la papelera"
        }
        $normal = Invoke-RestMethod -Uri "$base/v1/search?q=$([uri]::EscapeDataString('#v2-smoke'))" -Headers $auth -TimeoutSec 10
        if ($normal.items | Where-Object { $_.id -eq $script:smokeBookmark }) {
            throw "el marcador en papelera aparece en la búsqueda normal"
        }
        $restored = Invoke-RestMethod -Uri "$base/v1/trash/$($script:smokeBookmark)/restore" -Method Post `
            -Headers $auth -TimeoutSec 10
        if ($restored.trashedAt) { throw "el marcador sigue en papelera" }
        "restaurado a $($restored.collectionId)"
    }

    Check "borrar colección mueve sus marcadores a Unsorted" {
        $body = @{ title = "QA temporal" } | ConvertTo-Json
        $temporary = Invoke-RestMethod -Uri "$base/v1/collections" -Method Post -Headers $auth `
            -ContentType "application/json" -Body $body -TimeoutSec 10
        $saveBody = @{
            url          = "https://cuaderno.example/temporal-smoke"
            title        = "Marcador temporal"
            collectionId = $temporary.id
        } | ConvertTo-Json
        $temporaryBookmark = Invoke-RestMethod -Uri "$base/v1/bookmarks" -Method Post -Headers $auth `
            -ContentType "application/json" -Body $saveBody -TimeoutSec 30
        $removed = Invoke-RestMethod -Uri "$base/v1/collections/$($temporary.id)?strategy=unsorted" `
            -Method Delete -Headers $auth -TimeoutSec 10
        if ($removed.removed -lt 1) { throw "la colección no se borró" }
        if ($removed.movedToUnsorted -lt 1) { throw "no se movió ningún marcador a Unsorted" }
        $moved = Invoke-RestMethod -Uri "$base/v1/bookmarks/$($temporaryBookmark.id)" -Headers $auth -TimeoutSec 10
        if ($null -ne $moved.collectionId) { throw "el marcador sigue en $($moved.collectionId)" }
        "marcador en Unsorted"
    }

    Check "vaciar la papelera borra de verdad" {
        $saveBody = @{
            url   = "https://cuaderno.example/borrado-smoke"
            title = "Marcador para vaciar"
        } | ConvertTo-Json
        $doomed = Invoke-RestMethod -Uri "$base/v1/bookmarks" -Method Post -Headers $auth `
            -ContentType "application/json" -Body $saveBody -TimeoutSec 30
        Invoke-RestMethod -Uri "$base/v1/bookmarks/$($doomed.id)" -Method Delete -Headers $auth -TimeoutSec 10 | Out-Null
        $emptied = Invoke-RestMethod -Uri "$base/v1/trash/empty" -Method Post -Headers $auth -TimeoutSec 20
        if ($emptied.removed -lt 1) { throw "no se borró ningún marcador" }
        try {
            Invoke-RestMethod -Uri "$base/v1/bookmarks/$($doomed.id)" -Headers $auth -TimeoutSec 10 | Out-Null
            throw "el marcador borrado todavía existe"
        } catch {
            if ($_.Exception.Message -eq "el marcador borrado todavía existe") { throw }
        }
        "$($emptied.removed) marcador(es) borrados"
    }

    Check "el alias v1 sigue funcionando" {
        $v1 = Invoke-RestMethod -Uri "$base/v1/articles?q=Marcador" -Headers $auth -TimeoutSec 10
        if ($v1.count -lt 1) { throw "el alias v1 no encuentra el marcador v2" }
        if (-not ($v1.items | Where-Object { $_.id -eq $script:smokeBookmark })) {
            throw "el alias v1 no devuelve los campos v2"
        }
        "$($v1.count) resultado(s) por /v1/articles"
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
