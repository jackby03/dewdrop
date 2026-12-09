# Historial de cambios

El formato sigue [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y el proyecto usa
versionado semántico. La versión del *formato de datos* (`schemaVersion`) se documenta aparte en
[`docs/data-format.md`](docs/data-format.md).

## [Sin publicar]

### Cambiado

- Renombrado completo a **Dewdrop**: crates `dewdrop-*`, carpeta local `.dewdrop/`,
  configuración `dewdrop/`, variables `DEWDROP_*`, nombre de la API y de la extensión. Las
  instalaciones antiguas se siguen leyendo: `OPEN_POCKET_*` y `open-pocket/` funcionan como
  *fallback* y `.open-pocket/` se migra al abrir la biblioteca.
- `backup`/`restore` pasan del CLI a **Ajustes → Datos** de la app.
- El smoke test HTTP del CLI pasa a ser la prueba de integración `http_smoke.rs`, que levanta el
  servidor real en un puerto efímero igual que la extensión.
- **Interfaz de escritorio**: nueva identidad visual (neutros fríos, acento teal y rojo sólo para
  errores, una escala tipográfica y cuatro radios), sidebar redimensionable y colapsable
  (`Ctrl+B`), foco de teclado visible en las vistas, etiquetas de campo legibles y Ajustes →
  Datos reorganizado. El ancho de los paneles se guarda en la configuración.

### Eliminado

- El CLI `pocket` (`crates/pocket-cli`), `scripts/smoke-api.ps1` y `scripts/seed-demo.ps1`: el
  producto se usa desde la app de escritorio.

### Corregido

- Clippy: variable sin usar en la prueba de backup/restore de `dewdrop-core`.
- Pruebas de integración de la API desalineadas con la versión 1.0.0 y con los mensajes traducidos.
- Mensajes de la API unificados en inglés en las rutas v1 y v2.
- Documentación: comando de build de la extensión, recuentos de pruebas, tabla de compatibilidad,
  ruta del módulo de Raindrop, ejemplo de `generator` y User-Agent de privacidad.
- `CONTRIBUTING.md` citaba la licencia MIT; el proyecto es AGPL-3.0.
- `fsutil::write_atomic` ya no devuelve error cuando la copia de respaldo tras un `rename`
  fallido ha escrito el fichero correctamente (sólo registra un aviso).

## [1.0.0] - 2026-12-06

Cierre de la versión 1.0.0 (F0–F8): copia local completa de Raindrop.io en Rust.

### Añadido

- **Onboarding en UI**: modal de bienvenida al abrir una biblioteca vacía para importar desde Raindrop o navegador, crear la primera colección/marcador o cargar ejemplos.
- **Backup y restore completo**: `Service::backup_library` / `Service::restore_backup` en `dewdrop-core` y comandos `pocket backup [destino]` y `pocket restore <origen>` en el CLI.

## [0.4.0] - 2026-12-06

Open Pocket como copia local de Raindrop.io: el formato de biblioteca pasa a la versión 2.

### Añadido

- **Colecciones anidadas** como entidad (`collections.json`): árbol con orden, icono, color y vista
  por colección; Sin clasificar y Papelera como vistas del sistema.
- **Highlights** embebidos en cada marcador, con color y nota, página global y búsqueda.
- **Búsqueda con sintaxis**: texto libre, `"frase"`, `#etiqueta`, `-palabra`, `collection:`,
  `domain:`, `type:`, fechas (`created:`, `updated:`), `is:` y `has:highlight`.
- **Campos de Raindrop** en el marcador: colección, descripción (separada del extracto automático),
  tipo, portada, favicon, papelera, enlace roto y recordatorio reservado.
- **Papelera** con restaurar y vaciar.
- **Import/export de Raindrop** en HTML, CSV, JSON y TXT, con previsualización e idempotencia por
  URL.
- **API v2 y CLI**: colecciones, highlights, papelera y búsqueda; `/v1/articles` se mantiene como
  alias.
- **Extensión 0.4.0**: selector de colección, etiquetas sugeridas, nota, guardar y resaltar
  selección con 12 colores, menú contextual y atajos.
- **App de escritorio**: layout de tres paneles, vistas lista/simple/cuadrícula, multi-selección con
  acciones en lote, drag & drop, detalle editable y modales.

### Cambiado

- `library.json` pasa a `schemaVersion: 2`; `article.json` sigue en 1 porque los cambios son
  aditivos.
- `folder` queda como campo heredado de sólo lectura: la organización usa `collectionId`.
- El índice se guarda en `.open-pocket/index.redb` (redb, caché reconstruible): 10 000 marcadores
  abren en caliente en 202-236 ms y la búsqueda tiene un p95 de 63 ms.

### Corregido

- Volver a guardar la misma URL sin extracción nueva ya no vacía `content.md` ni borra el snapshot.
- `collection:<id>` incluye las subcolecciones.

### Migración

- Las bibliotecas v1 se migran al abrir, con copia previa en `.open-pocket/backups/` y sin perder
  `folder`, contenido ni HTML original. Una biblioteca v2 no se abre con 0.3.x.

## [0.3.2] — 2026-12-05

### Añadido

- **Organizador determinista** (`pocket organize`, botón en *Salud*): consolida carpetas heredadas,
  clasifica por dominio y tema, separa seguridad en Plataformas/Herramientas/Certificaciones/CTF y
  conserva las carpetas propias que no reconoce.
- **Deduplicación exacta** por URL normalizada (sin `www.`, esquema, fragmento, parámetros de
  seguimiento ni barra final). `--dedupe` borra las copias sobrantes conservando la más completa.
- `docs/organizacion.md` con las reglas y el procedimiento de copia de seguridad.

## [0.3.1] — 2026-12-05

### Corregido

- **Crear y mover carpetas desde la interfaz**: el campo de carpeta se veía como una etiqueta, no
  había selector cuando el marcador no tenía carpeta y «Mover» con el campo vacío no hacía nada.
  Ahora es un campo visible con marcador de posición, botón «Crear carpeta»/«Mover»/«Quitar carpeta»
  y un menú «Elegir…» siempre disponible.
- Menú contextual en la lista (clic derecho): abrir, mover a carpeta, nueva carpeta, favorito,
  archivar y eliminar.
- «＋ Nueva carpeta» en la barra lateral: enfoca el campo del marcador seleccionado.

### Añadido

- **Carpetas desde etiquetas**: botón en *Salud* y comando `pocket autofolder [--apply]` que usa la
  primera etiqueta de cada marcador sin carpeta para crear la carpeta (útil tras importar de un
  navegador).

## [0.3.0] — 2026-12-05

### Añadido

- **Carpetas** jerárquicas por marcador (`folder` en `article.json`), con árbol en la barra lateral,
  filtro por subárbol, editor en el detalle, `pocket folders` y `pocket folder <id> <ruta>`.
- **Detección de dominios**: sección *Sitios* con los dominios más usados y filtro por dominio.
- **Salud de la biblioteca**: páginas guardadas varias veces, dominios repetidos y marcadores sin
  carpeta o sin etiquetas, con acciones para abrir o eliminar duplicados.
- **Asistente de IA opcional** para organizar: proveedor **OpenCode Go** y cualquier API compatible
  con OpenAI; listado de modelos, propuesta revisable de carpetas/etiquetas/duplicados y aplicación
  explícita. Ajustes → Asistente IA, botón **IA**, y `pocket ai config|models|organize`.
- **Ajustes → Extensión** con instrucciones para Chrome, Edge y Brave, copia de la dirección y el
  token, y apertura de la carpeta `extension/dist`.
- API: parámetros `folder`, `domain` y `unfiled` en la búsqueda, campo `folder` al guardar/editar y
  ruta `GET /v1/folders`.
- Pruebas del cliente de IA contra un servidor HTTP local (modelos, plan y error 403).

### Cambiado

- El detalle muestra la carpeta y el dominio del marcador.
- La barra lateral agrupa biblioteca, carpetas, sitios y etiquetas con desplazamiento propio.

## [0.2.0] — 2026-12-05

Cambio de producto: Open Pocket pasa a ser un **gestor de marcadores**. El lector de artículos se
retira; la app abre los enlaces en el navegador.

### Añadido

- **Importación de marcadores de Chrome, Edge y Brave** leyendo directamente el fichero `Bookmarks`
  de cada perfil (también Chromium, Vivaldi y Opera). Las carpetas se convierten en etiquetas, se
  convierten las fechas de Chrome (1601) y se omiten los duplicados.
- Comando `pocket import-browser` (`--list`, `--browser`, `--all`, `--file`).
- Ajustes → Datos con los perfiles detectados y su número de marcadores, botón de importación y
  «Volver a buscar perfiles».
- Exportación a **HTML de marcadores agrupado por etiqueta**, importable por Chrome, Edge, Brave y
  Firefox.
- Vista de detalle del marcador: abrir en el navegador, favorito, archivar, copiar URL, etiquetas,
  notas y eliminar. Doble clic en la lista abre el enlace.
- Nueva paleta y componentes inspirados en Pocket (acento rojo, superficie neutra, tarjetas
  redondeadas, tipografía del sistema).

### Cambiado

- Guardar un enlace **no descarga la página** por defecto (`network.fetchContent`), así que es
  instantáneo y funciona sin conexión. La extracción de texto queda como opción.
- El estado de lectura se reduce a *archivado*; los filtros son Todos, Favoritos y Archivados.
- `pocket add` gana `--fetch` para quien quiera guardar también el texto.
- La configuración tolera ficheros antiguos: las secciones nuevas usan valores por defecto.

### Corregido

- El panel de contenido se desplazaba fuera de su columna cuando un hijo era más ancho que ella.
- Los enlaces con imágenes anidadas ya no filtran Markdown crudo ni URLs enormes.

### Eliminado

- Lector de artículos, renderizador Markdown y su tipografía serif.
- Filtros Pendientes/Leídos y el estado de lectura correspondiente.

## [0.1.0] — 2026-12-04

Primera versión funcional: el MVP completo descrito en el manifiesto del proyecto.

### Añadido

- **Biblioteca local en ficheros**: `articles/<id>/article.json` + `content.md` (+ `original.html`
  opcional), escritura atómica y campos desconocidos conservados.
- **Extracción de artículos**: descarga HTTP, metadatos (OpenGraph, Twitter, JSON-LD, `<time>`),
  heurística de contenido principal y conversión a Markdown (encabezados, listas, citas, código,
  tablas, enlaces e imágenes), con exclusión de navegación, barras laterales, comentarios y avisos.
- **Guardado tolerante a fallos**: si la extracción falla se guarda el enlace y se informa del
  motivo.
- **Búsqueda** en título, texto, URL, notas y etiquetas, con ranking, filtros por etiqueta, estado
  y favoritos, y reconstrucción del índice desde los ficheros.
- **Organización**: estados pendiente/leído/archivado, favoritos, etiquetas normalizadas y notas.
- **Importar y exportar**: carpeta portable, backup JSON único y marcadores HTML (Netscape);
  importación de los tres formatos, con detección de duplicados.
- **Sincronización Git opcional** con GitHub, GitLab o cualquier remoto: commit automático, fetch,
  merge, push sin `--force`, detección de conflictos con `merge --abort`, funcionamiento sin
  conexión y exclusiones por artículo o del HTML.
- **API local** en loopback con token Bearer, CORS restringido a extensiones, comprobación de
  origen y cabecera de red privada.
- **Aplicación de escritorio** en Rust + egui: lista, lector con tipografía del sistema, modo claro
  y oscuro, diálogo de guardado, ajustes (biblioteca, API, sync, lectura, datos) y tareas en
  segundo plano.
- **CLI** `pocket` con los mismos comandos sin ventana: `add`, `list`, `search`, `show`, `status`,
  `tag`, `note`, `favorite`, `delete`, `tags`, `info`, `reindex`, `import`, `export`, `sync`,
  `serve`, `token`, `remote`.
- **Extensión WebExtensions MV3** en TypeScript: popup con etiquetas, opciones con prueba de
  conexión, captura de título/selección/HTML opcional, compilación con `tsc` y manifiestos para
  Chromium y Firefox.
- **Documentación**: formato, arquitectura, API, sincronización, privacidad, instalación en modo
  desarrollo, desarrollo, compatibilidad y contribución.
- **Pruebas**: 112 del núcleo, 15 de integración de la API, pruebas del renderizador Markdown y un
  smoke test HTTP que reproduce las peticiones de la extensión.
- **CI** para Linux y Windows: formato, clippy, pruebas, smoke test y compilación de la extensión.

### Decisiones

- Sin SQLite: el índice es una caché en memoria reconstruible, y el árbol de dependencias se
  mantiene libre de C ([`docs/architecture.md`](docs/architecture.md#compilación-sin-dependencias-nativas)).
- API HTTP local en lugar de *native messaging*, con token y origen restringido.
- El escritorio son cuatro crates (`dewdrop-core`, `dewdrop-server`, `dewdrop-app`, `pocket-cli`) en
  vez de un único `desktop/`.

### Pendiente

- Prueba manual de la extensión en Chrome, Edge y Firefox y actualización de la matriz.
- Sincronización automática en segundo plano fuera de la ventana (hoy corre con la app abierta).
- Capturas de páginas que requieren JavaScript sin enviar el HTML desde la extensión.
- Publicación de binarios y de la extensión en tiendas (fuera del alcance del MVP).

[0.1.0]: https://github.com/open-pocket/open-pocket/releases/tag/v0.1.0
