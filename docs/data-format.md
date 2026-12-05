# Formato de la biblioteca

Open Pocket es una **copia local de Raindrop.io**: marcadores con colecciones anidadas, etiquetas,
descripción, highlights y portada, guardados en ficheros. La biblioteca es una carpeta que puedes
copiar, leer, editar, versionar con Git o abrir dentro de veinte años sin este programa. Todo lo
demás (índice de búsqueda, estado de sincronización, cachés, estado de la interfaz) es derivado y
se puede reconstruir.

Este documento es la especificación normativa del **formato 2** de la biblioteca. Los esquemas
ejecutables están en [`shared/schemas/`](../shared/schemas/).

## Estructura

```text
mi-biblioteca/
  library.json                 metadatos de la biblioteca
  collections.json             árbol de colecciones
  articles/
    <id>/
      article.json             metadatos del marcador (obligatorio)
      content.md               texto legible en Markdown (puede estar vacío)
      original.html            copia del HTML original (opcional)
  assets/
    covers/<id>.jpg            portada de un marcador (opcional)
    favicons/<host-hash>.png   favicon por dominio (opcional)
  .open-pocket/                estado local, nunca se sincroniza
  .gitignore                   generado y gestionado por Open Pocket
```

`<id>` es el nombre de la carpeta y el identificador del artículo. Tiene la forma
`20261204T120000Z-3f9a2c`: marca temporal UTC compacta y sufijo hexadecimal. Ordena
cronológicamente, es legible y es seguro en cualquier sistema de ficheros. Los identificadores
admiten letras, dígitos, `-`, `_` y `.` (hasta 96 caracteres), pero nunca pueden empezar por `.`
ni contener `..` ni separadores de ruta.

Los identificadores de colección tienen la forma `c_7f3a2b91` (`c_` y ocho dígitos
hexadecimales en minúscula). Son inmutables y no dependen del título ni de la posición.

## `library.json`

Metadatos de la biblioteca. Identifica el formato y la herramienta que lo creó.

```json
{
  "schemaVersion": 2,
  "createdAt": "2026-12-04T12:00:00Z",
  "name": null,
  "generator": "open-pocket/0.4.0"
}
```

| Campo           | Tipo            | Obligatorio | Descripción                               |
| --------------- | --------------- | ----------- | ----------------------------------------- |
| `schemaVersion` | entero          | sí          | Versión del formato de biblioteca (`2`).  |
| `createdAt`     | string RFC 3339 | sí          | Cuándo se creó la biblioteca.             |
| `name`          | string \| null  | no          | Nombre visible; si falta, se usa la ruta. |
| `generator`     | string \| null  | no          | Herramienta y versión que lo escribió.    |

Una biblioteca con `schemaVersion` mayor que el soportado se rechaza con `unsupported`; una
biblioteca v1 (sin `collections.json`) se migra automáticamente al abrirla (ver
[Migración](#migración-v1--v2)).

## `collections.json`

Árbol completo de colecciones. Es un único fichero para que reordenar o mover una colección sea
una escritura atómica y no queden árboles a medias. El estado de la interfaz (qué colección está
expandida, seleccionada o desplazada) **no** vive aquí: se guarda en `.open-pocket/ui-state.json`.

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
    },
    {
      "id": "c_1b9e04da",
      "title": "Hacking",
      "parentId": "c_7f3a2b91",
      "sort": 0,
      "icon": null,
      "color": null,
      "view": "grid",
      "createdAt": "2026-12-05T04:00:00Z",
      "updatedAt": "2026-12-05T04:00:00Z"
    }
  ]
}
```

| Campo       | Tipo            | Obligatorio | Descripción                                                        |
| ----------- | --------------- | ----------- | ------------------------------------------------------------------ |
| `schemaVersion` | entero      | sí          | Versión de este documento (`1`).                                   |
| `id`        | string          | sí          | `c_` + 8 hex; inmutable.                                            |
| `title`     | string          | sí          | Nombre visible, 1–200 caracteres, sin caracteres de control.        |
| `parentId`  | string \| null  | sí          | Colección padre; `null` = raíz.                                     |
| `sort`      | entero          | sí          | Orden entre hermanas, ascendente. Se renumera al mover.             |
| `icon`      | string \| null  | no          | Nombre de icono integrado o un emoji; máximo 32 caracteres.         |
| `color`     | string \| null  | no          | Color de acento `#rrggbb` en minúscula, o `null`.                   |
| `view`      | string \| null  | no          | `list`, `simple`, `grid`, `masonry`; `null` = vista global.        |
| `createdAt` | string RFC 3339 | sí          | Creación.                                                           |
| `updatedAt` | string RFC 3339 | sí          | Última modificación de la colección.                                |

### Reglas del árbol

- `parentId` debe existir y no puede formar un ciclo. Profundidad máxima: 32 niveles.
- Hermanas se ordenan por `sort`, luego `createdAt` y finalmente `id`. Tras un movimiento se
  reescribe `sort` con índices `0..n-1`; no se usan huecos.
- Títulos repetidos están permitidos (la identidad es el `id`), también entre hermanas.
- **Unsorted** (Sin clasificar) y **Trash** (Papelera) no se guardan aquí: son vistas del sistema.
  Un marcador sin colección (`collectionId: null`) está en Unsorted; uno con `trashedAt` está en
  Trash. Así no hay colecciones especiales que borrar, mover o duplicar.
- Borrar una colección borra su subárbol. Por defecto sus marcadores (incluidos los de las
  subcolecciones) pasan a Unsorted; con `strategy=trash` pasan a la papelera. La interfaz muestra
  el recuento antes de confirmar.
- Renombrar o mover una colección no toca `article.json`: los marcadores apuntan al `id`.
- Si un `collectionId` apunta a una colección inexistente (fichero editado a mano), el índice la
  trata como Unsorted y avisa; no se borra nada.

## `article.json`

Metadatos de un marcador. Se escribe **al final** de cada guardado: si el proceso se interrumpe,
nunca queda un `article.json` que apunte a un `content.md` inexistente.

```json
{
  "schemaVersion": 1,
  "id": "20261204T120000Z-3f9a2c",
  "url": "https://example.com/articulo",
  "title": "Título del artículo",
  "author": null,
  "siteName": "Example",
  "publishedAt": null,
  "savedAt": "2026-12-04T12:00:00Z",
  "updatedAt": "2026-12-05T09:30:00Z",
  "status": "unread",
  "favorite": false,
  "tags": ["rust", "lectura"],
  "collectionId": "c_1b9e04da",
  "description": "Nota corta del usuario para la lista.",
  "notes": "Notas libres en Markdown.",
  "type": "article",
  "cover": "assets/covers/20261204T120000Z-3f9a2c.jpg",
  "favicon": "assets/favicons/9f2c41d0a7b3e8c1.png",
  "highlights": [
    {
      "id": "h_a1b2c3d4",
      "text": "La frase resaltada.",
      "note": "Por qué me interesa.",
      "color": "yellow",
      "createdAt": "2026-12-05T09:20:00Z",
      "position": { "start": 120, "end": 138 }
    }
  ],
  "trashedAt": null,
  "broken": false,
  "reminder": null,
  "excerpt": "Primeras líneas del texto extraído…",
  "wordCount": 1240,
  "readingMinutes": 6,
  "lang": "es",
  "contentFile": "content.md",
  "originalHtmlFile": null,
  "contentHash": "f4317763…",
  "syncExcluded": false
}
```

### Campos obligatorios

| Campo           | Tipo            | Descripción                                        |
| --------------- | --------------- | -------------------------------------------------- |
| `schemaVersion` | entero          | Versión de este documento (`1`; ver más abajo).     |
| `id`            | string          | Identificador y nombre de la carpeta. Inmutable.    |
| `url`           | string          | URL original. No se normaliza ni se acorta.         |
| `savedAt`       | string RFC 3339 | Fecha de guardado en UTC.                           |
| `updatedAt`     | string RFC 3339 | Última modificación de los metadatos, en UTC.       |

### Campos de Raindrop (nuevos en v2)

Todos son opcionales: una biblioteca v1 se lee sin ellos y una v2 sigue siendo legible por un
lector que sólo entienda v1 porque los campos desconocidos se conservan.

| Campo          | Tipo            | Por defecto | Descripción                                                                 |
| -------------- | --------------- | ----------- | --------------------------------------------------------------------------- |
| `collectionId` | string \| null  | `null`      | Colección; `null` = Unsorted. Una sola colección por marcador, como Raindrop. |
| `description`  | string          | `""`        | Descripción escrita por el usuario, hasta 10 000 caracteres.                |
| `type`         | enum            | `"link"`    | `link`, `article`, `image`, `video`, `document` o `audio`.                  |
| `cover`        | string \| null  | `null`      | Ruta relativa `assets/covers/<id>.jpg`.                                     |
| `favicon`      | string \| null  | `null`      | Ruta relativa `assets/favicons/<hash>.png`.                                 |
| `highlights`   | array           | `[]`        | Highlights embebidos (ver abajo).                                           |
| `trashedAt`    | string \| null  | `null`      | Fecha en que se movió a la papelera; `null` = activo.                       |
| `broken`       | booleano        | `false`     | El último chequeo marcó el enlace como caído.                               |
| `reminder`     | string \| null  | `null`      | RFC 3339. Reservado; se conserva aunque 1.0 no lo use.                      |

**`description` no es `excerpt`.** `description` es texto del usuario y se muestra en la lista;
`excerpt` es el extracto automático de `content.md` (máximo 240 caracteres) y se reconstruye al
guardar contenido. Al importar el JSON de Raindrop, su campo `excerpt` se guarda en
`description`; al exportar, se hace el camino inverso. Así ninguna importación pisa el extracto
automático.

`type` se infiere de la URL y del contenido (`og:type`, extensión, `Content-Type`) y el usuario
puede corregirlo. Un valor desconocido al importar se normaliza a `link`; el valor original queda
en el export si se conserva como campo extra.

### Campos de v1 que se mantienen

| Campo              | Tipo            | Por defecto    | Descripción                                                    |
| ------------------ | --------------- | -------------- | -------------------------------------------------------------- |
| `title`            | string          | `""`           | Si está vacío, se muestra la URL.                              |
| `author`           | string \| null  | `null`         | Autor detectado.                                               |
| `siteName`         | string \| null  | `null`         | Nombre del sitio (`og:site_name` o el dominio).                |
| `publishedAt`      | string \| null  | `null`         | Publicación; RFC 3339 preferido, se acepta `YYYY-MM-DD`.       |
| `status`           | `unread` \| `read` \| `archived` | `unread` | Estado de lectura.                            |
| `favorite`         | booleano        | `false`        | Marcado como favorito.                                         |
| `tags`             | array de string | `[]`            | Etiquetas normalizadas.                                        |
| `folder`           | string \| null  | `null`         | **Heredado.** Ruta de carpeta v1; sólo lectura desde v2.        |
| `notes`            | string          | `""`           | Notas libres del usuario. Admite Markdown.                     |
| `excerpt`          | string \| null  | `null`         | Extracto automático; derivado, no editable.                    |
| `wordCount`        | entero \| null  | `null`         | Palabras del texto plano. Derivado.                            |
| `readingMinutes`   | entero \| null  | `null`         | Estimación a 220 palabras/minuto. Derivada.                    |
| `lang`             | string \| null  | `null`         | Idioma declarado por la página.                                |
| `contentFile`      | string          | `"content.md"` | Fichero legible dentro de la carpeta.                          |
| `originalHtmlFile` | string \| null  | `null`         | `original.html` si se guardó el HTML.                          |
| `contentHash`      | string \| null  | `null`         | SHA-256 de `content.md`, para detectar reescrituras.           |
| `syncExcluded`     | booleano        | `false`        | Excluido de la sincronización Git.                             |

`folder` se conserva para no perder información y para que un export v1 sea completo, pero v2 no
lo escribe ni lo usa para organizar: la fuente de verdad es `collectionId`. No se borra durante
la migración.

Los campos desconocidos se **conservan** al reescribir el fichero (se guardan y se devuelven tal
cual), para que una versión futura no pierda datos al abrir la biblioteca con una versión antigua.

### Reglas de normalización

- Las etiquetas se guardan en minúsculas, sin `#`, sin espacios al principio o al final, con los
  espacios internos colapsados, sin duplicados, máximo 40 caracteres y 50 etiquetas.
- `updatedAt` cambia con cualquier modificación de metadatos, no con una simple lectura.
- `id` y `url` no cambian nunca automáticamente.
- El guardado es idempotente: volver a guardar la misma URL actualiza el artículo existente en
  lugar de duplicarlo (se comparan las URL ignorando `www.`, la barra final y el fragmento).
- `trashedAt` no cambia `collectionId`: al restaurar se vuelve a la colección original; si ya no
  existe, a Unsorted.
- Un marcador en la papelera no aparece en la lista ni en la búsqueda normal (`is:trash` lo
  incluye); sus assets se conservan hasta vaciar la papelera.

## Highlights

Se guardan **embebidos** en `article.json` para que un marcador con sus highlights sea un solo
documento portable, sin ficheros huérfanos. La página global de highlights se construye en el
índice.

| Campo       | Tipo           | Obligatorio | Descripción                                                     |
| ----------- | -------------- | ----------- | --------------------------------------------------------------- |
| `id`        | string         | sí          | `h_` + 8 hex; único dentro del marcador.                        |
| `text`      | string         | sí          | Texto resaltado, 1–10 000 caracteres.                           |
| `note`      | string         | no          | Nota del usuario, hasta 10 000 caracteres; `""` por defecto.    |
| `color`     | string         | no          | `yellow` (por defecto), `red`, `orange`, `green`, `teal`, `blue`, `indigo`, `purple`, `pink`, `brown`, `gray` o `cyan`. |
| `createdAt` | string RFC 3339 | sí         | Creación.                                                       |
| `updatedAt` | string RFC 3339 | no         | Última edición de texto o nota.                                 |
| `position`  | objeto \| null  | no          | `{ "start": 120, "end": 138 }`: offsets de caracteres en `content.md` al crearlo. Es una pista; si no coincide, el highlight sigue siendo válido por su texto. |

Los ids son únicos dentro de un marcador; la API global localiza el marcador recorriendo el
índice. Al borrar un marcador se borran sus highlights.

## `content.md`

Texto legible en Markdown. En un marcador normal está **vacío**: el contenido de la página vive
en el navegador, no en la biblioteca. Se rellena cuando:

- el usuario activa `network.fetchContent` y la app descarga el artículo, o
- la extensión envía el HTML de la página y se extrae el texto, o
- el usuario archiva la página (`original.html` + texto).

Los campos `excerpt`, `wordCount` y `readingMinutes` son derivados de este fichero y valen `null`
cuando está vacío.

Contenido admitido (subconjunto de CommonMark):

- encabezados `#` … `######`
- párrafos, con líneas separadas por una línea en blanco
- énfasis `**negrita**`, `*cursiva*`, `~~tachado~~`, `` `código` ``
- enlaces `[texto](https://…)` e imágenes `![alt](https://…)`
- listas `- ` y `1. `, con anidamiento por indentación
- citas `> `
- bloques de código con vallas ` ``` ` y lenguaje opcional
- tablas de tuberías `| a | b |`
- separadores `---`

Cualquier otro Markdown se conserva como texto. Los enlaces e imágenes se resuelven a absolutos
al extraer, así que el fichero no depende de la URL original para ser legible.

El fichero termina siempre en un único salto de línea. Un fichero vacío es válido.

## `original.html`

Copia sin tocar del HTML recibido, para auditar lo que se guardó o reprocesar la extracción en el
futuro. Es **opcional** y está desactivada por defecto (`storage.keepOriginalHtml`): ocupa mucho
más y no hace falta para leer. Cuando está activa, no se sincroniza salvo que el usuario active
`sync.includeOriginalHtml`.

## Assets

Las imágenes se resuelven en local, nunca con el servicio de capturas de Raindrop.

| Ruta                              | Contenido                                                | Límite   |
| --------------------------------- | -------------------------------------------------------- | -------- |
| `assets/covers/<id>.jpg`          | Portada del marcador, 640 px de ancho, JPEG calidad 82.  | 400 KB   |
| `assets/favicons/<host-hash>.png` | Favicon del dominio, 32×32, PNG. `host-hash` = SHA-256 del host, primeros 16 hex. | 64 KB |

- La descarga es **opt-in por acción** (botón «Generar portada», «Traer favicon» o lote explícito).
  Guardar un enlace no descarga nada.
- Orden de la portada: `og:image`, `twitter:image`, `<link rel="image_src">`. Si no hay, se usa un
  degradado determinista por dominio; no se inventa una imagen.
- Si la descarga, el formato o el tamaño fallan, se guarda el marcador sin portada y se informa;
  nunca se bloquea el guardado.
- Los assets se excluyen de Git por defecto (`sync.includeAssets=false`); con la opción activa se
  sincronizan. `.open-pocket/` nunca se sincroniza.
- Al vaciar la papelera se borran los assets de los marcadores borrados; los favicons se comparten
  por host y se limpian cuando ningún marcador los usa.
- Hasta F7, el nombre del asset es un **slot estable** (`.jpg` para portada, `.png` para favicon) y
  los bytes conservan su formato real (PNG, JPEG o WebP), detectado por *magic bytes*; los lectores
  decodifican por contenido, no por extensión. F7 recodifica la portada a JPEG de 640 px y el
  favicon a PNG de 32×32.

## Índice y estado local

`.open-pocket/` contiene estado desechable:

- `sync-state.json`: última sincronización, último error, commits pendientes.
- `ui-state.json`: colección expandida/seleccionada, scroll y filtros de la ventana.
- `backups/`: copias anteriores a migraciones.
- `index.redb`: caché opcional del índice cuando la biblioteca supera ~5 000 marcadores.

El índice de búsqueda vive en memoria y se construye a partir de los ficheros al abrir la
aplicación. `index.redb` es sólo una caché reconstruible (clave `id` + mtime); nunca es la fuente
de verdad. Si algo va mal, se borra o se reconstruye (`pocket reindex` o Ajustes → Reconstruir
índice).

## Migración v1 → v2

Se ejecuta automáticamente al abrir una biblioteca con `library.json` `schemaVersion: 1` o sin
`collections.json`. Es **aditiva y sin pérdidas**: no borra `folder`, `content.md` ni
`original.html`.

1. **Copia de seguridad** en `.open-pocket/backups/pre-v2-<UTC>.json` (export lógico completo con
   todos los metadatos e highlights) y comprobación de que el recuento coincide.
2. **Árbol de colecciones**: cada ruta `folder` distinta se convierte en colecciones anidadas por
   sus segmentos, reutilizando la colección existente con el mismo título y padre. No se aplican
   sinónimos ni el organizador: la migración conserva la estructura tal cual. `folder: null` o `""`
   deja el marcador en Unsorted.
3. **Asignación**: se escribe `collectionId` en cada `article.json` (aditivo, atómico) y se
   conserva `folder`.
4. **Escritura del árbol**: `collections.json` se escribe de forma atómica; `library.json` se
   actualiza a `schemaVersion: 2` **al final**.
5. **Informe**: «N marcadores migrados a M colecciones» con enlace a la copia de seguridad.

Si el proceso se interrumpe, la migración es idempotente: al reintentar, los `collectionId` ya
escritos se respetan, las colecciones existentes se reutilizan y `library.json` sigue en 1 hasta
el último paso. Si falla la copia de seguridad, no se migra nada.

### Restaurar una biblioteca v1

La aplicación no ofrece downgrade automático. Para volver a 0.3.x: cierra la app, restaura la
biblioteca desde `.open-pocket/backups/pre-v2-<UTC>.json` con `pocket import`, o conserva una copia
completa de la carpeta antes de migrar. `folder` sigue en los ficheros, así que una copia previa
abre sin cambios en la versión anterior.

## Compatibilidad y evolución

- `library.json` `schemaVersion` es la versión del **conjunto** (layout, colecciones, assets).
  `article.json` sigue en `schemaVersion: 1` porque todos los campos nuevos son opcionales y
  aditivos; un lector v1 los conserva como campos desconocidos.
- Un `library.json` con una versión **mayor** que la soportada hace que la apertura falle con un
  error claro (`unsupported`) en lugar de perder datos. Por eso una biblioteca migrada a v2 no se
  abre con 0.3.x.
- Los cambios futuros serán aditivos: campos nuevos opcionales, nunca reutilizar un nombre con
  otro significado.
- `/v1/articles` se mantiene como alias de `/v1/bookmarks` durante 1.x; los clientes v1 siguen
  funcionando contra una biblioteca v2.

## Verificación

Las pruebas de `pocket-core` cubren el ida y vuelta de todos estos documentos, la escritura
atómica, la conservación de campos desconocidos, la normalización de etiquetas, el árbol de
colecciones (ciclos, orden, borrado), los highlights, la migración v1 → v2 y la reconstrucción del
índice. Los fixtures están en [`shared/fixtures/`](../shared/fixtures/):

- [`article-basico.html`](../shared/fixtures/article-basico.html) — página con cabecera,
  navegación, barra lateral, comentarios y pie que deben descartarse.
- [`article-largo.html`](../shared/fixtures/article-largo.html) y
  [`article-notas.html`](../shared/fixtures/article-notas.html) — artículo largo con listas,
  citas y código, y artículo técnico.
- [`bundle-ejemplo.json`](../shared/fixtures/bundle-ejemplo.json) — exportación JSON real de un
  artículo, válida según [`export.schema.json`](../shared/schemas/export.schema.json).
- `raindrop-export.{html,csv,json}` y `biblioteca-v1/` — importación real de Raindrop y migración.

Los tipos TypeScript equivalentes (para scripts y clientes de la API) están en
[`shared/types/open-pocket.d.ts`](../shared/types/open-pocket.d.ts).
