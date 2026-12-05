# ADR 0001: formato v2 en ficheros y colecciones como entidad

- **Estado:** aceptado
- **Fecha:** 5 de diciembre de 2026
- **Decisores:** Tech Lead, con el alcance aprobado por el usuario («desarrollo completo»)
- **Ámbito:** `pocket-core`, formatos de `shared/schemas`, migración y documentación

## Contexto

Open Pocket 0.3.2 guarda marcadores en ficheros con una carpeta plana (`folder`). El objetivo del
proyecto es una copia local y open source de Raindrop.io: colecciones anidadas con orden, icono y
vista; Unsorted y Papelera; descripción, tipo, portada y favicon; highlights; búsqueda con sintaxis;
import/export de Raindrop y extensión con selector de colección.

Hay que fijar el modelo antes de escribir código para que Core, API, UI y extensión trabajen contra
el mismo contrato. Las decisiones abiertas del plan eran: `description` frente a `excerpt`,
migración sin pérdidas, ruta canónica, sincronización de assets y almacenamiento.

## Decisiones

### 1. Los ficheros siguen siendo la única fuente de verdad

No hay base de datos propietaria. `library.json` y `collections.json` son documentos; cada
marcador es una carpeta con `article.json` y `content.md`. El índice de búsqueda es derivado.

**Consecuencia:** exportar es copiar la carpeta; el índice se reconstruye; una caché `redb`
opcional (Rust puro) puede acelerar arranques de más de ~5 000 marcadores, pero nunca es
autoritativa.

### 2. Las colecciones son una entidad, en un solo `collections.json`

El árbol completo (id, padre, orden, icono, color, vista, fechas) vive en un fichero pequeño.
Reordenar o mover es una escritura atómica, no una operación sobre N ficheros. El estado de la
interfaz (expandido, seleccionado, scroll) queda fuera, en `.open-pocket/ui-state.json`, para no
generar ruido ni conflictos de Git.

**Alternativas descartadas:**

- Una carpeta por colección con metadatos dentro: mover un subárbol obliga a tocar muchas rutas y
  deja huérfanos si falla a medias.
- Guardar el árbol en `library.json`: mezcla metadatos estables con datos que cambian a diario y
  complica la migración.
- Colecciones derivadas de `folder`: no permite orden, iconos, vistas ni colecciones vacías.

**Coste asumido:** `collections.json` puede dar conflictos de Git. Se mitiga con un fichero
pequeño, ids estables, escritura atómica y resolución manual; no se fusiona solo.

### 3. Una sola colección por marcador, `collectionId: null` = Unsorted

Es el modelo de Raindrop y evita ambigüedad al mover, borrar y sincronizar. Las etiquetas siguen
siendo la dimensión transversal; no se añaden colecciones múltiples.

### 4. `description` es un campo nuevo; `excerpt` sigue siendo derivado

En v1, `excerpt` es el extracto automático de `content.md` (240 caracteres) y se recalcula al
guardar. Reutilizarlo para la descripción del usuario habría pisado datos y roto la derivación.

- `description`: texto del usuario, hasta 10 000 caracteres, editable, se muestra en la lista.
- `excerpt`: extracto automático, no editable, se reconstruye.
- Import/export de Raindrop: su `excerpt` se mapea a `description` y viceversa.

### 5. Highlights embebidos en `article.json`

Un highlight pertenece a un marcador y se exporta con él. Guardarlo dentro evita ficheros
huérfanos y hace que copiar la carpeta baste. La página global y la búsqueda de highlights se
construyen en el índice. Los ids (`h_` + 8 hex) son únicos dentro del marcador; la API global
recorre el índice.

### 6. Migración v1 → v2 aditiva, exacta y con copia

Las rutas `folder` se convierten en colecciones por sus segmentos, **sin** aplicar sinónimos ni el
organizador: la migración conserva la estructura, no la reinterpreta. `folder` no se borra; se
conserva como campo heredado de sólo lectura. Antes de tocar nada se escribe un export completo en
`.open-pocket/backups/pre-v2-<UTC>.json`; si la copia falla, no se migra. El proceso es idempotente
y `library.json` pasa a `schemaVersion: 2` en el último paso.

**Consecuencia:** una biblioteca v2 no se abre con 0.3.x (el lector rechaza versiones mayores). Es
deliberado: una versión antigua no entiende `collectionId` y podría desorganizar la biblioteca.
Volver atrás es restaurar la copia o una copia completa previa.

### 7. `library.json` v2; `article.json` sigue en v1

`article.json` sólo gana campos opcionales y conserva los desconocidos, así que su número de
versión no cambia. La versión del conjunto (layout, colecciones, assets) la marca
`library.json: schemaVersion: 2`. Esto mantiene el formato de artículo compatible y concentra la
barrera de versión en un solo documento.

### 8. Assets locales, excluidos de Git por defecto

Portadas (`assets/covers/<id>.jpg`, 640 px, JPEG, ≤400 KB) y favicons
(`assets/favicons/<host-hash>.png`, 32×32, ≤64 KB). Se descargan sólo por acción explícita; nunca
al guardar un enlace. Se excluyen de Git salvo `sync.includeAssets=true`; `original.html` sigue la
misma regla con `sync.includeOriginalHtml`. Así el repositorio no engorda y el dato esencial
(metadatos, texto) sigue sincronizado.

### 9. Unsorted y Trash son vistas, no colecciones

`collectionId: null` es Unsorted; `trashedAt` distinto de `null` es Trash. No se guardan
colecciones del sistema, no se pueden renombrar ni borrar y no aparecen en `collections.json`. Al
restaurar se conserva la colección original; si ya no existe, el marcador va a Unsorted.

### 10. Borrado de colecciones explícito y con recuento

Borrar una colección borra su subárbol y mueve sus marcadores a Unsorted (por defecto) o a la
papelera (`strategy=trash`). La interfaz muestra cuántos marcadores y subcolecciones se ven
afectados antes de confirmar. No hay borrado recursivo silencioso.

## Consecuencias

- Core implementa `collections.rs`, `highlights.rs`, `search/query.rs`, `assets.rs`, `migrate.rs`,
  `import/raindrop.rs` y `export/raindrop.rs`; `organize` pasa a operar sobre colecciones.
- API añade `/v1/collections`, `/v1/highlights`, `/v1/trash` y `/v1/search`; `/v1/articles` se
  mantiene como alias.
- UI parte la ventana en sidebar, contenido, detalle y modales; el árbol y el drag & drop usan
  `collections.json`, no `folder`.
- Extensión gana selector de colección, etiquetas, nota y «resaltar selección».
- QA añade fixtures de ida y vuelta, migración sobre una biblioteca v1 real y rendimiento con
  10 000 marcadores.
- El plan y este ADR son la referencia si aparece una discrepancia.

## Decisiones que siguen abiertas (no bloquean F0)

- **Nombre del producto:** se mantiene *Open Pocket* con el subtítulo «tu Raindrop local» durante
  1.0; un cambio a *Open Raindrop* se decide en F8 y no afecta al formato ni a las rutas.
- **Recordatorios:** fuera de 1.0; el campo `reminder` se acepta y se conserva para no perder datos
  en futuras importaciones.
- **Masonry:** la vista se admite en el esquema y se implementa si F2/F7 la necesitan; no bloquea
  la paridad de datos.

## Referencias

- [`docs/data-format.md`](../data-format.md) — especificación normativa.
- [`docs/plan-raindrop-local.md`](../plan-raindrop-local.md) — fases y criterios de aceptación.
- [`docs/architecture.md`](../architecture.md) — componentes y flujos.
- Esquemas: [`shared/schemas/article.schema.json`](../../shared/schemas/article.schema.json) y
  [`shared/schemas/collections.schema.json`](../../shared/schemas/collections.schema.json).
