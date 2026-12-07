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

### Rutas v2 (Raindrop local)

| Método | Ruta | Descripción |
| --- | --- | --- |
| `GET` | `/v1/collections` | Árbol plano de colecciones con `parentId`, `path` y recuentos, más Unsorted y Papelera. |
| `POST` | `/v1/collections` | Crea una colección (`title`, `parentId?`, `icon?`, `color?`, `view?`). |
| `PATCH` | `/v1/collections/{id}` | Renombra, mueve (`parentId`), reordena (`sort`) o cambia icono, color y vista. |
| `DELETE` | `/v1/collections/{id}?strategy=unsorted\|trash` | Borra la colección y sus descendientes; los marcadores van a Unsorted (por defecto) o a la papelera. |
| `GET` | `/v1/collections/{id}/bookmarks` | Marcadores de la colección, con `includeChildren`, `limit` y `offset`; incluye las subcolecciones. |
| `GET` | `/v1/bookmarks` | Lista y busca. Parámetros: `q`, `collectionId`, `tag`, `domain`, `type`, `status`, `favorite`, `trash`, `includeArchived`, `limit`, `offset`. |
| `POST` | `/v1/bookmarks` | Guarda un marcador; acepta `collectionId`, `description` y `type` además de los campos v1. |
| `GET` | `/v1/bookmarks/{id}` | Metadatos + Markdown + highlights. |
| `PATCH` | `/v1/bookmarks/{id}` | Edita título, descripción, nota, etiquetas, colección (`collectionId: null` = Unsorted), tipo, favorito, estado, exclusión de sync o `trashed`. |
| `DELETE` | `/v1/bookmarks/{id}` | Mueve a la papelera. Con `?permanent=true` borra de verdad. |
| `GET` / `POST` | `/v1/bookmarks/{id}/highlights` | Lista o crea highlights del marcador. |
| `GET` | `/v1/highlights` | Página global; filtros `q`, `articleId`, `collectionId`, `limit`, `offset`. |
| `PATCH` / `DELETE` | `/v1/highlights/{id}` | Edita o borra un highlight por su id global. |
| `GET` | `/v1/trash` | Marcadores en la papelera. |
| `POST` | `/v1/trash/empty` | Vacía la papelera y sus portadas; devuelve `{ "removed": n }`. |
| `POST` | `/v1/trash/{id}/restore` | Restaura un marcador a su colección original (o Unsorted si ya no existe). |
| `GET` | `/v1/search?q=` | Búsqueda con la gramática de Raindrop (`#tag`, `collection:`, `is:trash`…); `includeArchived` opcional. |

`/v1/articles` sigue siendo el alias v1 de `/v1/bookmarks` para leer, guardar y editar. Su
`DELETE` conserva el comportamiento antiguo (**borrado permanente**); el borrado suave vive en
`DELETE /v1/bookmarks/{id}`.

### Colecciones

```http
POST /v1/collections
Authorization: Bearer <token>
Content-Type: application/json

{ "title": "Seguridad", "parentId": null, "icon": "shield", "color": "#e5484d", "view": "grid" }
```

```json
{
  "id": "c_7f3a2b91",
  "title": "Seguridad",
  "parentId": null,
  "sort": 0,
  "icon": "shield",
  "color": "#e5484d",
  "view": "grid",
  "path": "Seguridad",
  "directCount": 12,
  "totalCount": 37,
  "createdAt": "2026-12-05T04:00:00Z",
  "updatedAt": "2026-12-05T04:00:00Z"
}
```

`GET /v1/collections` devuelve `{ "collections": [...], "unsorted": {"id":"-1","count":n}, "trash": {"id":"-99","count":n}, "count": n }`.
La lista es plana: el cliente arma el árbol con `parentId` y `sort`. `GET /v1/collections/{id}/bookmarks`
añade `children` con las subcolecciones directas. `DELETE` nunca borra marcadores: los mueve.

### Highlights

```http
POST /v1/bookmarks/{id}/highlights
{ "text": "…", "note": "…", "color": "blue", "position": { "start": 120, "end": 180 } }
```

`color` acepta `yellow`, `red`, `green`, `blue`, `purple`, `pink` y `orange`; un valor desconocido
cae en `yellow` para no perder el highlight. `position` es opcional. En `PATCH`, `"position": null`
quita el selector y omitirlo lo deja igual.

### Papelera

- Un marcador con `trashedAt` no aparece en listas ni búsquedas normales; `?trash=true` o
  `is:trash` lo muestran.
- Al restaurar se conserva `collectionId`; si la colección ya no existe, cae en Unsorted.
- Vaciar la papelera borra la carpeta del marcador, su portada y su entrada del índice.

### Búsqueda v2

```text
texto libre      "frase exacta"     #etiqueta      -excluir
collection:Seguridad   domain:github.com   type:video
created:>=2026-01-01  created:<2025-01-01  updated:>2026-06-01
is:favorite   is:unsorted   is:trash   has:highlight   highlight:"texto"
```

`GET /v1/search?q=` devuelve el mismo objeto que `/v1/bookmarks` (`items`, `count`, `total`,
`offset`, `limit`, `query`). Los resultados incluyen `collectionId`, `type`, `trashed`,
`highlightCount`, `cover` y `favicon`.


### Lo que usa la extensión (0.4)

- `GET /v1/collections` y `GET /v1/tags` al abrir el popup.
- `GET /v1/bookmarks?q=<url>` para detectar si el marcador ya existe (comparando la URL
  normalizada).
- `PATCH /v1/bookmarks/{id}` para actualizar título, etiquetas, nota o colección de un marcador
  existente **sin reescribir `content.md`**.
- `POST /v1/bookmarks` sólo para marcadores nuevos, con `collectionId`, `notes`, `tags`, `title` y,
  opcionalmente, `html`. La extensión no envía `selection` al guardar: ese texto va sólo al
  highlight, para no sustituir el contenido.
- `POST /v1/bookmarks/{id}/highlights` con `text` y `color`; el popup omite `position` porque los
  offsets del DOM no equivalen a los de `content.md`.
- `GET /v1/bookmarks/{id}` sólo para no duplicar un highlight idéntico.
- Si `/v1/bookmarks` responde `404 not_found` (app v1), la extensión reintenta `POST /v1/articles`
  sin colección.

### CLI v2

La CLI usa las mismas operaciones que la API:

```bash
pocket collections                       # árbol con recuentos
pocket collection-add "Seguridad" --color "#e5484d" --view grid
pocket collection-update c_7f3a2b91 --title "Security" --parent root
pocket move 20261205T120000Z-3f9a2c c_7f3a2b91
pocket collection-delete c_7f3a2b91 --trash
pocket trash                             # lista la papelera
pocket trash --restore 20261205T120000Z-3f9a2c
pocket trash --empty
pocket highlights --query rust
pocket highlight-add 20261205T120000Z-3f9a2c "texto" --color blue
pocket backup [destino]                  # copia completa (por defecto .open-pocket/backups/library-<UTC>)
pocket restore <origen>                  # restaura una copia de seguridad completa
```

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
| 404  | `not_found`, `collection_not_found`, `highlight_not_found` | El recurso no existe.              |
| 409  | `sync_conflict`, `collection_cycle`           | Conflicto de Git o una colección que se movería dentro de sí misma. |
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
