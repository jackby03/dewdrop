# Historial de cambios

El formato sigue [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y el proyecto usa
versionado semántico. La versión del *formato de datos* (`schemaVersion`) se documenta aparte en
[`docs/data-format.md`](docs/data-format.md).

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
- El escritorio son cuatro crates (`pocket-core`, `pocket-server`, `pocket-app`, `pocket-cli`) en
  vez de un único `desktop/`.

### Pendiente

- Prueba manual de la extensión en Chrome, Edge y Firefox y actualización de la matriz.
- Sincronización automática en segundo plano fuera de la ventana (hoy corre con la app abierta).
- Capturas de páginas que requieren JavaScript sin enviar el HTML desde la extensión.
- Publicación de binarios y de la extensión en tiendas (fuera del alcance del MVP).

[0.1.0]: https://github.com/open-pocket/open-pocket/releases/tag/v0.1.0
