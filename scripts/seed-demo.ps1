# Seed a demo library for screenshots and local testing.
#
# Usage (from the repository root):
#   pwsh -NoProfile -File scripts/seed-demo.ps1 [-Destination .dsh-tmp/demo]
#
# It creates a portable library plus a configuration file, exactly as the app
# would, using the fixtures in shared/fixtures.

param(
    [string]$Destination = ".dsh-tmp/demo"
)

$ErrorActionPreference = "Stop"
$root = (Get-Location).Path
$config = Join-Path $Destination "config.json"
$library = Join-Path $Destination "library"
$pocket = Join-Path $root "target/debug/pocket.exe"
$fixtures = Join-Path $root "shared/fixtures"

if (-not (Test-Path $pocket)) {
    throw "compila primero la CLI: cargo build -p pocket-cli"
}

New-Item -ItemType Directory -Force $Destination | Out-Null

function Add-Article {
    param(
        [string]$Url,
        [string]$Html,
        [string]$Title,
        [string[]]$Tags,
        [string]$Notes = "",
        [switch]$Favorite
    )
    $arguments = @("--config", $config, "--library", $library, "add", $Url, "--title", $Title, "--json")
    if ($Html) { $arguments += @("--html", (Join-Path $fixtures $Html)) }
    foreach ($tag in $Tags) { $arguments += @("--tag", $tag) }
    if ($Notes) { $arguments += @("--notes", $Notes) }
    if ($Favorite) { $arguments += "--favorite" }
    $output = & $pocket @arguments
    if ($LASTEXITCODE -ne 0) { throw "pocket add falló: $output" }
    ($output | ConvertFrom-Json).id
}

$first = Add-Article -Url "https://cuaderno.example/como-leer-mejor" -Html "article-basico.html" `
    -Title "Cómo leer mejor en pantalla" -Tags @("lectura", "diseño") `
    -Notes "Revisar el ancho de línea del lector y probar la fuente serif." -Favorite

$second = Add-Article -Url "https://cuaderno.example/arte-de-guardar" -Html "article-largo.html" `
    -Title "El arte de guardar para después" -Tags @("ensayo", "lectura")

$third = Add-Article -Url "https://cuaderno.example/rust-ficheros" -Html "article-notas.html" `
    -Title "Notas sobre Rust y los ficheros planos" -Tags @("rust", "datos") -Favorite

$fourth = Add-Article -Url "https://cuaderno.example/tipografia" -Html "article-basico.html" `
    -Title "Tipografía para lectura en pantalla" -Tags @("diseño", "tipografía")

$fifth = Add-Article -Url "https://cuaderno.example/enlace-sin-contenido" -Html $null `
    -Title "Una página que no se pudo extraer"

$sixth = Add-Article -Url "https://cuaderno.example/arquitectura-local-first" -Html "article-largo.html" `
    -Title "Arquitectura local-first, sin servidores" -Tags @("producto", "datos")

# Reading states and notes, as if the library had been used for a while.
& $pocket --config $config --library $library status $first read | Out-Null
& $pocket --config $config --library $library status $second read | Out-Null
& $pocket --config $config --library $library status $fifth archived | Out-Null
& $pocket --config $config --library $library note $third "Comprobar si el índice se reconstruye tras un git pull." | Out-Null

Write-Output "Biblioteca de demostración lista en $library"
Write-Output "Configuración: $config"
Write-Output "Ábrela con: cargo run -p pocket-app -- --config $config --library $library"
