# Plan: Open Pocket como «Raindrop.io local»

> Estado: aprobado el 5 de diciembre de 2026. Alcance: 1.0 completo (F0–F8). F0 en curso.
> Referencia: Raindrop.io ([app](https://app.raindrop.io), [API de raindrops](https://developer.raindrop.io/v1/raindrops), [API de colecciones](https://developer.raindrop.io/v1/collections), [export](https://help.raindrop.io/export), [import](https://help.raindrop.io/import), [Raindrop 7.0 beta](https://blog.raindrop.io/v7/)).
> Base de partida: Open Pocket 0.3.2 (275 marcadores, 20 carpetas, API local, extensión, IA opcional).
> Modelo congelado: [`data-format.md`](data-format.md) v2 y [ADR 0001](adr/0001-formato-v2.md).

## 1. Objetivo

Convertir Open Pocket en una **copia local de Raindrop.io**: misma ergonomía (colecciones
anidadas, vistas, portadas, highlights, papelera, búsqueda con filtros) pero con los datos en tu
disco, sin cuenta, sin nube y sin telemetría.

**Definición de éxito (1.0):** una persona que usa Raindrop a diario puede importar su export,
trabajar una semana sin echar nada en falta y exportar de vuelta sin perder colecciones,
etiquetas, notas, highlights ni fechas.

## 2. Alcance

### Dentro (paridad funcional)

| Raindrop | Open Pocket local |
|---|---|
| Colecciones anidadas, icono, color, orden, vista por colección | Igual, en ficheros (`collections.json`) |
| Unsorted y Trash | Igual, como colecciones del sistema |
| Bookmarks: título, URL, descripción, nota, tipo, portada, tags, favorito | Igual |
| Highlights (texto, nota, color, fecha) y página de highlights | Igual, locales |
| Vistas list / simple / grid / masonry, orden y paginación | Igual (masonry puede llegar después) |
| Búsqueda con filtros (`#tag`, `type:`, `domain:`, fechas, favoritos) | Igual, parser propio |
| Multi-selección, acciones en lote, drag & drop | Igual |
| Import HTML/CSV/JSON/TXT (+ navegadores) | Igual (HTML, CSV, JSON; TXT si es trivial) |
| Export HTML/CSV/TXT/JSON | Igual |
| Extensión: guardar con colección y tags, resaltar selección | Igual |
| Copia permanente de la página (Pro en Raindrop) | Local y opcional (`original.html` + texto) |
| Duplicados y enlaces rotos | Igual (duplicados ya existe; rotos en fase 8) |
| Recordatorios | Fase posterior (notificación local; no MVP) |

### Fuera (no se copia)

- Cuentas, equipos, colecciones compartidas, páginas públicas, embed.
- OAuth, API en la nube, apps móviles, sync multi-dispositivo propio.
- Portadas generadas por el servicio de capturas de Raindrop; aquí se resuelven en local
  (OpenGraph/favicon y, opcionalmente, Chrome headless instalado).
- Stella AI en la nube: se mantiene el organizador local y el asistente BYO-key que ya existe.

## 3. Principios

1. **Ficheros primero**: la biblioteca sigue siendo portable y legible; ningún dato sólo en una BD.
2. **Sin dependencias C**: se mantiene la restricción (nada de SQLite/openssl). Índice opcional en
   Rust puro (`redb`) si hace falta escala.
3. **Red sólo a petición**: guardar un enlace no descarga nada; metadatos/portada/archivo son
   acciones explícitas.
4. **API local estable**: la extensión no se rompe durante la migración (`/v1/articles` sigue).
5. **Español en la UI**, inglés en código, formatos y esquemas.
6. **Cada fase deja la app usable** (no big-bang).

## 4. Estado actual y hueco

Ya existe: biblioteca portable, búsqueda en memoria, etiquetas, notas, favoritos, carpetas planas,
importación de Chrome/Edge/Brave, exportación HTML, API con token, extensión, sync Git, IA opcional,
duplicados, organizador por reglas y pruebas de núcleo verdes.

Falta para Raindrop: **colecciones como entidad** (id, padre, orden, icono, vista), **Unsorted/Trash**,
**highlights**, **descripción y tipo**, **portadas**, **vistas grid/masonry**, **multi-selección y
drag & drop**, **búsqueda con sintaxis**, **import/export Raindrop**, **extensión con selector de
colección**.

## 5. Modelo de datos v2

### 5.1 Colecciones (`collections.json`, nuevo)

```json
{
  "schemaVersion": 1,
  "collections": [
    {
      "id": "c_7f3a2b91",
      "title": "Seguridad",
      "parentId": null,
      "sort": 0,
      "icon": "shield",
      "color": "#e5484d",
      "view": "list",
      "createdAt": "2026-12-05T04:00:00Z",
      "updatedAt": "2026-12-05T04:00:00Z"
    }
  ]
}
```

- `parentId: null` = raíz. Profundidad máxima 32 (Raindrop permite anidar; el límite evita árboles
  patológicos).
- `sort` = orden entre hermanas; drag & drop lo reescribe (`0..n-1`).
- `view`: `list | simple | grid | masonry`, por colección; `null` hereda la vista global.
- `expanded` no se guarda aquí: es estado de interfaz y vive en `.open-pocket/ui-state.json`.
- Sistema: `-1` Unsorted y `-99` Trash no se guardan como entradas; se representan con
  `collectionId: null` (Unsorted) y `trashedAt` (Trash).

### 5.2 Marcador (`articles/<id>/article.json`, extensión aditiva)

Campos nuevos (todos opcionales para leer v1):

| Campo | Tipo | Notas |
|---|---|---|
| `collectionId` | string \| null | `null` = Unsorted |
| `description` | string | descripción del usuario (≤10 000); **no** reutiliza `excerpt` |
| `type` | `link\|article\|image\|video\|document\|audio` | inferido o manual |
| `cover` | string \| null | ruta relativa `assets/covers/<id>.jpg` |
| `favicon` | string \| null | `assets/favicons/<hash>.png` |
| `highlights` | array | ver 5.3 |
| `trashedAt` | string \| null | papelera |
| `broken` | bool | enlace caído |
| `updatedAt` | string | última edición |
| `reminder` | string \| null | RFC 3339 (fase posterior) |

Se mantienen `folder`, `tags`, `notes`, `favorite`, `status`, `savedAt`, `syncExcluded` para
compatibilidad. `folder` queda como alias de migración y se deja de escribir al migrar.

### 5.3 Highlight (embebido en el marcador)

```json
{ "id": "h_1a2b", "text": "...", "note": "...", "color": "yellow",
  "createdAt": "...", "position": { "start": 120, "end": 180 } }
```

Embebido = portable y sin ficheros huérfanos; la página global de highlights se construye en el
índice. `position` es opcional (selector de texto); sin ella, el highlight sigue siendo válido.

### 5.4 Assets

```text
Open Pocket/
  collections.json
  articles/<id>/{article.json, content.md, original.html?}
  assets/covers/<id>.jpg
  assets/favicons/<host-hash>.png
  .open-pocket/            (cache, backups, locks; fuera de Git)
```

### 5.5 Migración v1 → v2 (automática, con copia)

1. Al abrir una biblioteca v1: copia de seguridad (`export` a `.open-pocket/backups/`).
2. Construir el árbol de colecciones a partir de los `folder` existentes (`Seguridad/Hacking` →
   dos colecciones anidadas; reutilizar la colección con el mismo título y padre). La migración
   **no** aplica sinónimos ni el organizador: conserva la estructura tal cual; consolidar es una
   acción posterior y opcional.
3. Asignar `collectionId`; `null` → Unsorted.
4. Escribir `collections.json` y reescribir `article.json` con los campos nuevos (aditivo).
5. Mantener `folder` una versión más (sólo lectura) para no romper la extensión v1.
6. Informar en UI: «275 marcadores migrados a 20 colecciones» con enlace al backup.

## 6. Arquitectura

Se mantiene el dibujo actual:

```text
Extensión (MV3) ──HTTP 127.0.0.1 + token──▶ pocket-server ──▶ pocket-core ──▶ ficheros
                                                │                │
                                                ▼                ├─ índice en memoria
                                          app egui ◀─────────────┘  (opcional: redb cache)
```

- **`pocket-core`**: nuevos módulos `collections.rs`, `highlights.rs`, `search/` (parser), `assets.rs`,
  `migrate.rs`, `import/raindrop.rs`; `organize` pasa a saber de colecciones.
- **`pocket-server`**: endpoints nuevos (§9); `/v1/articles` se mantiene como alias.
- **`pocket-app`**: se parte la UI en `ui/sidebar.rs`, `ui/content.rs`, `ui/details.rs`, `ui/modals.rs`.
- **Índice**: caché persistente `redb` (Rust puro, [ADR 0002](adr/0002-indice-persistente.md)) a
  partir de ~5 000 marcadores, o siempre que haga falta cumplir el arranque en caliente de 10 000
  en menos de 1,5 s. Se carga al abrir y se reconcilia en segundo plano por `(mtime, tamaño)`;
  nunca es la fuente de verdad y se puede borrar o reconstruir.

## 7. Experiencia (UI)

### 7.1 Layout de tres paneles

```text
┌───────────────┬─────────────────────────────────────────────┬───────────────┐
│ logo / Nuevo  │ Colección ▾  ·  275   [lista|grid] [orden]  │  Detalle      │
│ Buscar        │ filtros activos (chips)                      │  título/URL   │
│ Todos         │ ┌─────────────────────────────────────────┐ │  descripción  │
│ Sin clasificar│ │ filas o tarjetas                         │ │  colección    │
│ Favoritos     │ │                                         │ │  etiquetas    │
│ Highlights    │ │                                         │ │  highlights   │
│ Papelera      │ └─────────────────────────────────────────┘ │  notas/fechas │
│ COLECCIONES ▾ │                                             │               │
│  Seguridad    │                                             │               │
│   Hacking     │                                             │               │
│ ETIQUETAS     │                                             │               │
└───────────────┴─────────────────────────────────────────────┴───────────────┘
```

- Detalle como panel lateral fijo (como Raindrop) con opción de ocultarlo.
- Sidebar: arrastrar marcadores sobre una colección; arrastrar colecciones para reordenar o anidar;
  clic derecho → renombrar, nuevo subcolección, icono/color, vista, eliminar (con confirmación y
  mover contenido a Unsorted).
- Papelera: restaurar, vaciar; Unsorted: bandeja de entrada.

### 7.2 Vistas

- **Lista** (por defecto): favicon, título, dominio · fecha, tags, nº de highlights, ★.
- **Simple**: una línea por marcador.
- **Grid**: tarjetas con portada (o degradado por dominio), título y dominio; 3–5 columnas según ancho.
- **Masonry**: fase posterior si da tiempo.

Orden por fecha (asc/desc), título, dominio, favoritos; paginación por bloques («cargar más») para
no penalizar con miles de filas.

### 7.3 Interacciones y atajos

- Ctrl/Cmd+K búsqueda, Ctrl/Cmd+N nuevo, `J/K` navegar, `Enter` abrir, `X` seleccionar,
  `F` favorito, `E` editar, `Del` papelera, `Ctrl+A` todo, `Esc` cerrar.
- Multi-selección con Ctrl/Shift; barra de acciones: mover a colección, etiquetar, favorito, papelera.
- Guardado rápido: pegar URL → guardar en Unsorted con título provisional; metadatos después.

### 7.4 Nuevo marcador / edición

- Modal con URL, título, descripción, colección (selector con búsqueda), etiquetas (chips con
  sugerencias), tipo, nota.
- «Guardar y archivar página» opcional (descarga texto/HTML) — equivalente local del archivo
  permanente de Raindrop Pro.
- Portada: botón «Generar portada» (OpenGraph/favicon), «Capturar con Chrome» (si está instalado) y
  «Quitar».

### 7.5 Highlights

- En el detalle: lista de highlights con color, texto, nota, fecha; añadir/editar/borrar a mano.
- En la extensión: seleccionar texto → «Resaltar en Open Pocket» (crea highlight y, si no existe, el
  marcador).
- Página global «Highlights» con búsqueda y salto al marcador.

### 7.6 Papelera y Unsorted

- Trash: no aparece en búsquedas normales; restaurar a su colección original o a Unsorted.
- Vaciar papelera borra carpetas de `articles/` y assets asociados.

## 8. Búsqueda

Gramática (parser propio, sin regex costosas):

```text
texto libre           "frase exacta"       #etiqueta
collection:Seguridad  domain:github.com    type:video
created:>=2026-01-01  created:<2025-01-01  updated:>2026-06-01
is:favorite           is:unsorted          is:trash
has:highlight         highlight:"parcial"  -palabra (excluir)
```

- Combinables; `is:` y `collection:` se traducen a filtros del índice.
- Ranking: título > etiquetas > descripción/nota > highlight > contenido (`content.md`).
- Debounce 150 ms; resultados <100 ms con 10 000 marcadores.

## 9. API local v2 (compatible)

Mantener `/v1/articles` (alias de `/v1/bookmarks`) durante 1.x.

| Método | Ruta | Uso |
|---|---|---|
| GET/POST | `/v1/collections` | árbol y creación |
| PATCH/DELETE | `/v1/collections/{id}` | renombrar/mover/ordenar/borrar |
| GET | `/v1/collections/{id}/bookmarks` | contenido + subcolecciones |
| POST | `/v1/bookmarks` | guardar (acepta `collectionId`, `description`, `type`) |
| PATCH/DELETE | `/v1/bookmarks/{id}` | editar/mover/papelera |
| POST | `/v1/bookmarks/{id}/highlights` | crear highlight |
| PATCH/DELETE | `/v1/highlights/{id}` | editar/borrar |
| GET | `/v1/highlights` | página global |
| POST | `/v1/trash/empty` | vaciar papelera |
| GET | `/v1/search?q=` | sintaxis de §8 |

Errores nuevos: `collection_not_found`, `collection_cycle`, `highlight_not_found`.

## 10. Extensión v2

- Popup 380×560: colección (recientes + buscar), etiquetas con sugerencias, nota corta,
  «Guardar», «Guardar y resaltar selección».
- Menú contextual: «Guardar en Open Pocket», «Resaltar selección».
- Atajo `Alt+Shift+S`.
- Estado: aviso si la app no está abierta (con botón «Reintentar»).
- `manifest.firefox.json` actualizado; mantener compatibilidad con la API actual.

## 11. Import / export

### Import

| Formato | Qué conserva |
|---|---|
| HTML Netscape (Raindrop, navegadores) | árbol de colecciones, títulos, URLs, fechas, tags (`TAGS=`) |
| CSV Raindrop | título, URL, descripción, nota, colección, tags, fecha, favorito, portada |
| JSON propio | todo (highlights incluidos) |
| JSON Raindrop (API) | campos de raindrop; highlights si vienen |
| TXT | una URL por línea → Unsorted |

Previsualización con recuento («X marcadores, Y colecciones, Z etiquetas, H highlights») antes de
escribir; importación idempotente por URL normalizada.

### Export

- **HTML**: árbol de colecciones + tags + descripción (`<DD>`), importable por navegadores y Raindrop.
- **CSV**: columnas documentadas (`title,url,description,note,collection,tags,created,favorite,cover,highlights`); al importar/exportar Raindrop, `description` se mapea a su `excerpt`.
- **JSON**: copia completa (v2).
- **TXT**: URLs.

Pruebas de ida y vuelta con fixtures: exportar → importar en biblioteca vacía → comparar.

## 12. Portadas, favicons y archivo local

1. **Favicon**: `<link rel="icon">` o `/favicon.ico`, máx. 64 KB, caché por host.
2. **Portada**: `og:image` / `twitter:image` / `<link rel="image_src">`, máx. 400 KB, redimensionada
   a 640 px de ancho (crate `image`, Rust puro).
3. **Captura opcional**: Chrome/Edge/Brave instalado en modo headless
   (`--headless=new --screenshot=... --window-size=1280,800 --virtual-time-budget=4000`), sólo si el
   usuario lo pide (individual o lote). Sin servicio en la nube.
4. **Sin red**: degradado determinista por dominio + inicial. La UI nunca se bloquea esperando red.
5. **Archivo**: `original.html` + `content.md` bajo demanda; límite de tamaño configurable; excluido
   de Git por defecto.

## 13. Fases, entregables y criterios de aceptación

Estimaciones en días de desarrollo ideales (una persona; ~6 h efectivas). No incluyen esperas ni
revisiones.

| Fase | Contenido | Días | Aceptación |
|---|---|---|---|
| **F0** Diseño | Esquema v2, migración, fixtures Raindrop, ADR de almacenamiento | 2–3 | `docs/data-format.md` v2 + fixtures + plan de migración revisado |
| **F1** Colecciones | `collections.rs`, CRUD, árbol, orden, Unsorted/Trash, migración, API `/v1/collections`, CLI, tests | 5–7 | Importar la biblioteca actual → 20 colecciones anidadas; 0 pérdidas; API probada |
| **F2** Shell Raindrop | Layout 3 paneles, sidebar, lista/grid, orden, multi-selección, lote, detalle editable, modal nuevo, atajos | 6–8 | 275 marcadores navegables; mover 20 en lote; drag & drop funciona |
| **F3** Búsqueda y tags | Parser §8, filtros, ranking, gestor de etiquetas, chips | 4–6 | `#tag`, `type:`, `domain:`, fechas y `is:` combinados; <100 ms/10k |
| **F4** Highlights | Modelo, editor, página global, captura en extensión | 4–5 | Crear/editar/borrar; buscables; exportados en JSON/HTML |
| **F5** Import/export | Raindrop HTML/CSV/JSON, navegadores, TXT, export HTML/CSV/JSON, previsualización | 4–6 | Ida y vuelta sin pérdidas en fixtures; recuentos correctos |
| **F6** Extensión v2 | Selector de colección, tags, highlight, menú contextual, atajo | 4–6 | Guardar en colección desde Chrome/Edge/Brave; resaltar selección |
| **F7** Portadas y escala | Favicon/OG/captura Chrome, caché, índice redb, rendimiento | 5–7 | 10 000 marcadores: arranque en caliente <1,5 s, búsqueda p95 <100 ms, grid fluido |
| **F8** Pulido 1.0 | Onboarding, docs, backups, CI, capturas, empaquetado | 4–6 | 1.0 instalable; README/docs; suite verde |

**Total: ~38–54 días** (8–11 semanas a tiempo completo).

### Hitos

- **M1 «Colecciones»** (F0+F1): la app ya organiza como Raindrop, sin cambiar el resto.
- **M2 «Raindrop local usable»** (F2+F3): navegación, vistas, búsqueda y edición diaria.
- **M3 «Paridad de datos»** (F4+F5): highlights e import/export de Raindrop.
- **M4 «Extensión»** (F6): captura completa desde el navegador.
- **M5 «1.0»** (F7+F8): portadas, escala, documentación y release.

### Versión mínima recomendada (si quieres valor antes)

**F0–F5 sin F7/F8** ≈ 25–35 días: ya puedes importar tu Raindrop, organizar, buscar, resaltar y
exportar. Las portadas se quedan en favicon/degradado; la escala se valida con 10k sintéticos.

## 14. Riesgos y mitigaciones

| Riesgo | Mitigación |
|---|---|
| Explosión de alcance (Raindrop es enorme) | Fases cerradas; fuera: sharing, móvil, OAuth, recordatorios |
| Migración de datos | Copia automática antes; migración aditiva; tests con biblioteca v1 real (275) |
| Colecciones en Git: conflictos en `collections.json` | Un solo fichero pequeño; merge por id; cache fuera de Git; documento de sync |
| egui para drag & drop/masonry | API de drag de egui + tests manuales; masonry opcional al final |
| Imágenes: memoria y decodificación | Límites de tamaño, caché en disco, miniaturas 640 px, carga diferida |
| Red/privacidad al traer portadas | Opt-in por acción, sin precarga masiva, dominios excluibles |
| Rendimiento 50k | Índice redb + paginación; benchmark en CI con 10k sintéticos |
| Sin dependencias C | redb y `image` son Rust puro; Chrome headless es opcional |
| Extensión v1 rota por cambios de API | `/v1/articles` como alias; tests de contrato de ambos |

## 15. Calidad

- **Unitarias**: modelo, colecciones (ciclos, orden), parser de búsqueda, migración, import/export,
  highlights.
- **Golden fixtures**: `shared/fixtures/raindrop-{export.html,csv,json}`, `chrome-bookmarks.json`,
  biblioteca v1 con carpetas.
- **API**: tests de integración para cada endpoint; compatibilidad v1.
- **UI**: capturas automáticas (claro/oscuro, lista/grid, detalle, papelera, import) con el banco
  `--screenshot`; revisión manual por fase.
- **Rendimiento**: script que genera 10 000 marcadores y mide arranque/búsqueda.
- **Puertas**: `fmt`, `clippy -D warnings`, workspace tests, extensión typecheck/test, smoke HTTP.

## 16. Decisiones cerradas (5 de diciembre de 2026)

| Tema | Decisión |
|---|---|
| **Nombre** | *Open Pocket*, subtítulo «tu Raindrop local», durante 1.0. Un cambio a *Open Raindrop* se decide en F8 y no afecta al formato ni a las rutas. |
| **Multi-colección** | Una sola por marcador, como Raindrop (`collectionId`); `null` = Unsorted. |
| **Descripción** | Campo nuevo `description`; `excerpt` sigue siendo el extracto automático y derivado. |
| **Portadas** | Favicon + OpenGraph con opt-in; captura Chrome opcional. Nunca se descargan al guardar el enlace. |
| **Highlights** | Sí, en F4, embebidos en `article.json`. |
| **Recordatorios** | Fuera de 1.0; `reminder` se reserva y se conserva al importar/exportar. |
| **Archivo permanente** | Local y opcional (`original.html` + texto), no automático. |
| **Escala** | 10 000 marcadores en 1.0; 50 000 como techo probado. |
| **Idioma** | UI en español; nombres de campos, formato y código en inglés. |
| **Alcance** | 1.0 completo, F0–F8. |
| **Migración** | Aditiva, exacta por rutas `folder`, con copia de seguridad e idempotente. |
| **Assets en Git** | Excluidos por defecto; opt-in `sync.includeAssets`; `original.html` con `sync.includeOriginalHtml`. |
| **Almacenamiento** | Ficheros como fuente de verdad; `redb` opcional sólo como caché derivada del índice. |
| **Versión** | `0.4.0` al cerrar F1 (colecciones); `1.0.0` en F8. Durante el desarrollo la extensión puede ir por delante del workspace. |

## 17. Mapa de cambios en el repositorio

```text
crates/pocket-core/src/
  collections.rs      nuevo: árbol, orden, ciclos, borrado seguro
  highlights.rs       nuevo: modelo y validación
  search/query.rs     nuevo: parser de sintaxis
  assets.rs           nuevo: favicon/portada, límites, caché
  migrate.rs          nuevo: v1 → v2 con backup
  import/raindrop.rs  nuevo: HTML/CSV/JSON/TXT
  export/raindrop.rs  nuevo: HTML/CSV/JSON/TXT
  organize.rs         adaptar: carpetas → colecciones
  service.rs          CRUD de colecciones/highlights/trash, búsqueda v2
crates/pocket-server/src/lib.rs    endpoints §9
crates/pocket-app/src/
  ui/sidebar.rs       nuevo
  ui/content.rs       nuevo (lista/grid)
  ui/details.rs       nuevo (edición + highlights)
  ui/modals.rs        nuevo (nuevo marcador, import, settings)
  app.rs              estado y acciones
extension/src/        popup v2, highlight, context menu
shared/schemas/       collections.schema.json, article.schema.json v2
shared/fixtures/      raindrop-export.*, biblioteca-v1/
docs/                 data-format v2, api v2, plan (este), import-export, shortcuts
```

## 18. Ejecución (aprobada)

Estado al 6 de diciembre de 2026:

- **F0 cerrada:** modelo v2, ADR 0001, esquemas y migración documentados.
- **F1 cerrada:** `pocket-core` con colecciones, highlights, búsqueda, migración, assets e
  import/export Raindrop; migración real de 275 marcadores a 29 colecciones con copia y sin
  pérdidas; API v2 y CLI conectadas al núcleo; `/v1/articles` sigue como alias.
- **F2 UI de escritorio completa** (tres paneles, vistas, lote, drag & drop, detalle, highlights);
  falta la prueba manual de drag & drop, atajos y portada real, que hace QA.
- **F4/F5/F6 entregadas:** highlights, import/export Raindrop y extensión 0.4.0 con 35 pruebas.
- **F7 cerrada en rendimiento:** [ADR 0002](adr/0002-indice-persistente.md) implementado con
  índice `redb`: 10 000 marcadores abren en caliente en 202-236 ms (presupuesto 1,5 s), búsqueda
  p95 de 63 ms y peor caso de 78 ms (presupuesto 100 ms). El arranque en frío tarda 7,1 s, sin
  bloquear la ventana y permitido por el ADR.
- **Bug corregido:** el guardado repetido sin extracción conserva `content.md` y el snapshot, con
  prueba de regresión en core y API.
- **Puerta de calidad verde:** 232 pruebas Rust, 35 de extensión, 18 comprobaciones de smoke HTTP y
  el banco de 10 000.
- **F8 en curso:**
  - Onboarding implementado en `pocket-app` (modal de bienvenida con 0 marcadores para importar, crear colección/marcador o cargar ejemplos).
  - Backup y restore completo de biblioteca (`backup_library` / `restore_backup`) implementado en `pocket-core`.
  - `fmt --check`, `clippy --workspace -D warnings` y `pocket-app` (5/5) en verde; la ejecución de binarios de prueba de `pocket-core` y `open-pocket.exe` en este entorno falló al iniciar con `0xc0000142` (`STATUS_DLL_INIT_FAILED`), pendiente de correr en entorno gráfico/local normal.
- **Versión:** el workspace está en `0.4.0` (coincide con la extensión); `1.0.0` se aplica al cerrar F8.

Siguiente:

1. Ejecutar `backup_and_restore_round_trip` y `performance` (memoria a 10 000 marcadores) fuera del entorno con `0xc0000142`.
2. Pruebas manuales en entorno gráfico real: capturas claro/oscuro, drag & drop, atajos, portada y extensión en Chrome/Edge/Brave/Firefox.
3. F8 cierre: docs finales, tag y release `1.0.0`.
