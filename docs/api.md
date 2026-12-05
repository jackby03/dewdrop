# API local

La aplicación de escritorio expone una API HTTP **sólo en loopback** para que la extensión (y
cualquier script) pueda guardar artículos. No hay API remota: este es el único endpoint de red
que sirve Open Pocket.

- Base: `http://127.0.0.1:47821` por defecto (puerto configurable en Ajustes → API local).
- Autenticación: `Authorization: Bearer <token>` en **todas** las rutas. El token se genera al
  primer arranque y se muestra en Ajustes → API local.
- Cuerpo máximo: 16 MiB (el HTML de una página grande cabe de sobra).
- Formato: JSON en UTF-8; los errores tienen siempre la misma forma.

## Arranque

```powershell
# La app de escritorio arranca la API automáticamente.
cargo run -p pocket-app

# Sólo la API, sin ventana (útil en un servidor doméstico o para pruebas):
cargo run -p pocket-cli -- serve --print-token
```

`pocket serve --print-token` imprime una línea JSON con `baseUrl`, `token` y `version` y se queda
en primer plano; `Ctrl+C` la detiene.

## Rutas

| Método   | Ruta                | Descripción                                                  |
| -------- | ------------------- | ------------------------------------------------------------ |
| `GET`    | `/`                 | Índice de la API (nombre, versión, rutas).                    |
| `GET`    | `/v1/health`        | Estado, versión, número de artículos y ruta de la biblioteca. |
| `GET`    | `/v1/articles`      | Lista/busca marcadores. Parámetros: `q`, `tag`, `folder`, `domain`, `unfiled`, `status`, `favorite`, `includeArchived`, `limit`. |
| `GET`    | `/v1/folders`       | Carpetas con su número de marcadores (subárbol incluido).     |
| `POST`   | `/v1/articles`      | Guarda un marcador (por defecto sin descargar la página).     |
| `GET`    | `/v1/articles/{id}` | Metadatos + Markdown del artículo.                            |
| `PATCH`  | `/v1/articles/{id}` | Cambia título, estado, favorito, etiquetas, carpeta, notas o exclusión de sync. |
| `DELETE` | `/v1/articles/{id}` | Borra el artículo de la biblioteca.                           |
| `GET`    | `/v1/tags`          | Etiquetas en uso con su recuento.                             |
| `GET`    | `/v1/sync`          | Estado de Git (nunca toca la red).                            |
| `POST`   | `/v1/sync`          | Ejecuta una sincronización (puede tardar).                    |
| `POST`   | `/v1/index`         | Reconstruye el índice desde los ficheros.                     |

## Guardar un artículo

```http
POST /v1/articles
Authorization: Bearer <token>
Content-Type: application/json

{
  "url": "https://example.com/articulo",
  "title": "Título de la pestaña",      // opcional
  "tags": ["lectura", "diseño"],        // opcional
  "folder": "Diseño/Referencias",       // opcional
  "html": "<!doctype html>…",           // opcional: evita la descarga
  "selection": "texto seleccionado",    // opcional: se usa si no hay extracción
  "notes": "",                          // opcional
  "favorite": false                     // opcional
}
```

Respuesta `201 Created`:

```json
{
  "id": "20261204T120000Z-3f9a2c",
  "title": "Cómo leer mejor en pantalla",
  "url": "https://example.com/articulo",
  "status": "unread",
  "tags": ["lectura", "diseño"],
  "wordCount": 268,
  "readingMinutes": 2,
  "savedAt": "2026-12-04T12:00:00Z",
  "alreadyExisted": false,
  "extractionFailed": false,
  "message": "Artículo guardado"
}
```

Notas:

- Guardar un marcador **no descarga la página**: la aplicación escribe el enlace y devuelve el
  resultado al instante. Si el usuario activa `network.fetchContent` (Ajustes), o si se envía
  `html`, la app extrae también el texto del artículo y rellena los campos de lectura.
- Si la descarga o la extracción fallan, el enlace se guarda igualmente con
  `extractionFailed: true` y el motivo en `message`.
- Guardar dos veces la misma URL actualiza el artículo existente (`alreadyExisted: true`) en lugar
  de duplicarlo.

## Buscar

```http
GET /v1/articles?q=ficheros%20planos&tag=rust&status=read&limit=20
Authorization: Bearer <token>
```

```json
{
  "items": [
    {
      "id": "20261204T120000Z-3f9a2c",
      "title": "Notas sobre Rust y los ficheros planos",
      "url": "https://example.com/rust",
      "snippet": "…los ficheros planos obligan a decidir…",
      "savedAt": "2026-12-04T12:00:00Z",
      "status": "read",
      "tags": ["rust", "datos"],
      "favorite": true,
      "wordCount": 145,
      "readingMinutes": 1,
      "score": 42
    }
  ],
  "count": 1,
  "query": "ficheros planos"
}
```

## Errores

```json
{ "error": { "code": "invalid_url", "message": "URL inválida: «javascript:alert(1)» (sólo se admiten http y https)" } }
```

| HTTP | `code`                                        | Cuándo                                          |
| ---- | --------------------------------------------- | ----------------------------------------------- |
| 400  | `invalid_url`, `invalid_argument`, `invalid_id`, `not_a_library` | Datos de entrada incorrectos. |
| 401  | `unauthorized`                                | Falta el token o no coincide.                   |
| 403  | `origin_not_allowed`                          | `Origin` que no es una extensión.               |
| 404  | `not_found`                                   | El artículo no existe.                          |
| 409  | `sync_conflict`                               | Conflictos de Git sin resolver.                 |
| 422  | `unsupported`                                 | Operación no soportada por esta versión.        |
| 502  | `network`, `extract_failed`                   | Falló la descarga o la extracción.              |
| 503  | `git_unavailable`                             | Git no está instalado o no se puede ejecutar.   |
| 500  | `io`, `invalid_json`, `git_failed`, `config`  | Errores inesperados (se registran en el log).   |

## CORS y red privada

- Sólo se aceptan orígenes con esquema de extensión (`chrome-extension://`, `moz-extension://`,
  `safari-web-extension://`, `ms-browser-extension://`). Un `Origin` web recibe `403`.
- `OPTIONS` responde `204` con `Access-Control-Allow-Origin` reflejado, métodos, cabeceras,
  `Access-Control-Max-Age` y `Access-Control-Allow-Private-Network: true` (necesario para que
  Chrome permita a una extensión llamar a loopback).
- Las peticiones sin `Origin` (curl, PowerShell, la CLI) son aceptadas si llevan el token.

## Ejemplos

```bash
# PowerShell
$token = (Get-Content "$env:APPDATA\open-pocket\config.json" | ConvertFrom-Json).api.token
Invoke-RestMethod http://127.0.0.1:47821/v1/health -Headers @{ Authorization = "Bearer $token" }
```

```bash
# curl
curl -s http://127.0.0.1:47821/v1/articles \
  -H "Authorization: Bearer $TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"url":"https://example.com/articulo","tags":["lectura"]}'
```

El script [`scripts/smoke-api.ps1`](../scripts/smoke-api.ps1) ejecuta la secuencia completa
(salud, 401, preflight CORS, origen no permitido, guardado con HTML, búsqueda, PATCH y errores)
contra un servidor real.

## Versionado

Las rutas llevan prefijo `/v1/`. Los cambios incompatibles abrirán `/v2/`; los campos nuevos se
añaden sin romper a los clientes antiguos.
