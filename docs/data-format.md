# Formato de la biblioteca

Open Pocket es un **gestor de marcadores** y su biblioteca **son ficheros**: una carpeta que puedes copiar, leer, editar,
versionar con Git o abrir dentro de veinte años sin este programa. El resto de la aplicación
(índice de búsqueda, estado de sincronización, cachés) es derivado y se puede reconstruir.

Este documento es la especificación normativa del formato. Los esquemas ejecutables están en
[`shared/schemas/`](../shared/schemas/).

## Estructura

```text
mi-biblioteca/
  library.json                 metadatos de la biblioteca
  articles/
    <id>/
      article.json             metadatos del marcador (obligatorio)
      content.md               notas o texto legible en Markdown (puede estar vacío)
      original.html            copia del HTML original (opcional, casi nunca se usa)
  .open-pocket/                estado local, nunca se sincroniza
  .gitignore                   generado y gestionado por Open Pocket
```

`<id>` es el nombre de la carpeta y también el identificador del artículo. Tiene la forma
`20261204T120000Z-3f9a2c`: una marca temporal UTC compacta y un sufijo hexadecimal. Ordena
cronológicamente, es legible y es seguro en cualquier sistema de ficheros. Los identificadores
admiten también letras, dígitos, `-`, `_` y `.` (hasta 96 caracteres) para permitir bibliotecas
creadas a mano, pero nunca pueden empezar por `.` ni contener `..` ni separadores de ruta.

## `library.json`

Metadatos de la biblioteca. No es imprescindible para leer los artículos, pero identifica el
formato y la herramienta que lo creó.

```json
{
  "schemaVersion": 1,
  "createdAt": "2026-12-04T12:00:00Z",
  "name": null,
  "generator": "open-pocket/0.1.0"
}
```

| Campo           | Tipo           | Obligatorio | Descripción                              |
| --------------- | -------------- | ----------- | ---------------------------------------- |
| `schemaVersion` | entero         | sí          | Versión del formato de biblioteca.       |
| `createdAt`     | string RFC 3339 | sí         | Cuándo se creó la biblioteca.            |
| `name`          | string \| null | no          | Nombre visible; si falta, se usa la ruta. |
| `generator`     | string \| null | no          | Herramienta y versión que lo escribió.    |

## `article.json`

Metadatos de un artículo. Se escribe **al final** de cada guardado: si el proceso se interrumpe,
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
  "updatedAt": "2026-12-04T12:00:00Z",
  "status": "unread",
  "favorite": false,
  "tags": [],
  "notes": "",
  "excerpt": "Primeras líneas…",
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

| Campo           | Tipo   | Descripción                                                     |
| --------------- | ------ | --------------------------------------------------------------- |
| `schemaVersion` | entero | Versión de este documento (`1`).                                 |
| `id`            | string | Identificador y nombre de la carpeta. Inmutable.                 |
| `url`           | string | URL original. No se normaliza ni se acorta.                      |
| `savedAt`       | string | Fecha de guardado, RFC 3339 en UTC.                              |
| `updatedAt`     | string | Última modificación de los metadatos, RFC 3339 en UTC.           |

### Campos opcionales

| Campo              | Tipo            | Por defecto        | Descripción                                                    |
| ------------------ | --------------- | ------------------ | -------------------------------------------------------------- |
| `title`            | string          | `""`               | Si está vacío, se muestra la URL.                               |
| `author`           | string \| null  | `null`             | Autor detectado o `null`.                                       |
| `siteName`         | string \| null  | `null`             | Nombre del sitio (`og:site_name` o el dominio).                 |
| `publishedAt`      | string \| null  | `null`             | Fecha de publicación; RFC 3339 preferido, se acepta `YYYY-MM-DD`. |
| `status`           | `unread` \| `read` \| `archived` | `unread` | Estado de lectura.                              |
| `favorite`         | booleano        | `false`            | Marcado como favorito.                                          |
| `tags`             | array de string | `[]`               | Etiquetas normalizadas en minúsculas, sin `#`, sin duplicados.   |
| `folder`           | string \| null  | `null`             | Ruta de carpeta con `/`, máximo 3 niveles (p. ej. `Trabajo/Clientes`). |
| `notes`            | string          | `""`               | Notas libres del usuario. Admite Markdown.                       |
| `excerpt`          | string \| null  | `null`             | Extracto del texto para la lista. Derivado.                      |
| `wordCount`        | entero \| null  | `null`             | Palabras del texto plano. Derivado.                              |
| `readingMinutes`   | entero \| null  | `null`             | Estimación a 220 palabras/minuto. Derivada.                      |
| `lang`             | string \| null  | `null`             | Idioma declarado por la página.                                  |
| `contentFile`      | string          | `"content.md"`     | Nombre del fichero legible dentro de la carpeta.                 |
| `originalHtmlFile` | string \| null  | `null`             | `"original.html"` si se guardó el HTML.                          |
| `contentHash`      | string \| null  | `null`             | SHA-256 de `content.md`, para detectar reescrituras.             |
| `syncExcluded`     | booleano        | `false`            | Excluido de la sincronización Git.                               |

Los campos desconocidos se **conservan** al reescribir el fichero (se guardan y se devuelven tal
cual), para que una versión futura no pierda datos al abrir la biblioteca con una versión antigua.

### Reglas de normalización

- Las etiquetas se guardan en minúsculas, sin `#`, sin espacios al principio o al final, con los
  espacios internos colapsados, sin duplicados, máximo 40 caracteres y 50 etiquetas.
- `updatedAt` cambia con cualquier modificación de metadatos, no con una simple lectura.
- `id` y `url` no cambian nunca automáticamente.
- El guardado es idempotente: volver a guardar la misma URL actualiza el artículo existente en
  lugar de duplicarlo (se comparan las URL ignorando `www.`, la barra final y el fragmento).

## `content.md`

Texto legible en Markdown. En un marcador normal está **vacío**: el contenido de la página vive en
el navegador, no en la biblioteca. Se rellena cuando:

- el usuario activa `network.fetchContent` y la app descarga el artículo, o
- la extensión envía el HTML de la página y se extrae el texto.

Los campos `excerpt`, `wordCount` y `readingMinutes` son derivados de este fichero y valen `null`
cuando está vacío.

Contenido admitido (subconjunto de CommonMark):

Open Pocket escribe un subconjunto deliberado de CommonMark:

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

## Índice y estado local

`.open-pocket/` contiene estado desechable:

- `sync-state.json`: última sincronización, último error, commits pendientes.

El índice de búsqueda vive en memoria y se construye a partir de los ficheros al abrir la
aplicación. No hay base de datos que migrar ni que se pueda corromper: si algo va mal, se
reconstruye (`pocket reindex` o Ajustes → Reconstruir índice).

## Compatibilidad y evolución

- `schemaVersion` identifica el documento; la constante `LIBRARY_SCHEMA_VERSION` del código es la
  versión que entiende esta compilación.
- Un `library.json` con una versión **mayor** que la soportada hace que la importación falle con
  un error claro (`unsupported`) en lugar de perder datos.
- Los cambios futuros serán aditivos: campos nuevos opcionales, nunca reutilizar un nombre con
  otro significado.

## Verificación

Las pruebas de `pocket-core` cubren el ida y vuelta de todos estos documentos, la escritura
atómica, la conservación de campos desconocidos, la normalización de etiquetas y la
reconstrucción del índice. Los fixtures de ejemplo están en [`shared/fixtures/`](../shared/fixtures/):

- [`article-basico.html`](../shared/fixtures/article-basico.html) — página con cabecera,
  navegación, barra lateral, comentarios y pie que deben descartarse.
- [`article-largo.html`](../shared/fixtures/article-largo.html) y
  [`article-notas.html`](../shared/fixtures/article-notas.html) — artículo largo con listas,
  citas y código, y artículo técnico.
- [`bundle-ejemplo.json`](../shared/fixtures/bundle-ejemplo.json) — exportación JSON real de un
  artículo, válida según [`export.schema.json`](../shared/schemas/export.schema.json).

Los tipos TypeScript equivalentes (para scripts y clientes de la API) están en
[`shared/types/open-pocket.d.ts`](../shared/types/open-pocket.d.ts).
