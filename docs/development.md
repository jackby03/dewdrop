# Desarrollo

Dewdrop es un gestor de marcadores escrito en Rust (app de escritorio, API local y
CLI) con una extensión WebExtensions en TypeScript.

## Requisitos

| Herramienta | Versión        | Para qué                                   |
| ----------- | -------------- | ------------------------------------------ |
| Rust        | 1.92 o superior | Aplicación, API, CLI y pruebas.            |
| Node.js     | 20 o superior   | Compilar la extensión.                     |
| pnpm o npm  | cualquiera reciente | Dependencias de la extensión (`typescript`, `@types/chrome`). |
| Git         | 2.20 o superior | Pruebas de sincronización y uso real (opcional). |
| OpenSSL     | del sistema     | Sólo Linux: `libssl-dev` para `native-tls`. |

No hace falta compilador de C, CMake ni NASM: el árbol de dependencias es Rust puro más la
biblioteca TLS del sistema (ver [`architecture.md`](architecture.md#compilación-sin-dependencias-nativas)).

## Comandos habituales

```bash
# Comprobar y probar todo
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Aplicación de escritorio (abre la ventana y la API local)
cargo run -p pocket-app

# CLI
cargo run -p pocket-cli -- info
cargo run -p pocket-cli -- add https://example.com/articulo --tag lectura
cargo run -p pocket-cli -- search "ficheros planos"

# Sólo la API, sin ventana
cargo run -p pocket-cli -- serve --print-token

# Extensión
cd extension
pnpm install
pnpm run typecheck
pnpm test
pnpm run build          # o build:firefox

# Carpetas y salud de la biblioteca
cargo run -p pocket-cli -- organize
cargo run -p pocket-cli -- organize --apply --dedupe
cargo run -p pocket-cli -- folders
cargo run -p pocket-cli -- duplicates
cargo run -p pocket-cli -- folder <id> "Trabajo/Clientes"

# Asistente de IA (necesita clave)
cargo run -p pocket-cli -- ai models
cargo run -p pocket-cli -- ai organize --unorganised

# Importar los marcadores de los navegadores instalados
cargo run -p pocket-cli -- import-browser --list
cargo run -p pocket-cli -- import-browser --all

# Exportar para Chrome/Edge/Brave/Firefox
cargo run -p pocket-cli -- export bookmarks.html

# Pruebas de extremo a extremo por HTTP
pwsh -NoProfile -File scripts/smoke-api.ps1

# Biblioteca de demostración para capturas
pwsh -NoProfile -File scripts/seed-demo.ps1
```

## Estructura

```text
crates/
  pocket-core/      biblioteca, extracción, índice, sync, import/export
    src/model.rs      Article + Status (formato de article.json)
    src/library.rs    lectura/escritura atómica de la biblioteca
    src/extract/      descarga y extracción opcional de texto
    src/browser_bookmarks.rs  importación de Chrome/Edge/Brave
    src/ai.rs         cliente OpenAI-compatible y motor de organización
    src/index.rs      índice en memoria y ranking
    src/sync/         Git: init, commit, fetch, merge, push
    src/import_export.rs
    src/service.rs    fachada que usan la ventana, la API y la CLI
    src/config.rs     configuración y token
  pocket-server/    API axum (loopback, token, CORS) + pruebas de integración
  pocket-app/       ventana eframe/egui
    src/app.rs        estado, acciones y trabajos en segundo plano
    src/ui/sidebar.rs barra lateral: vistas, colecciones anidadas y etiquetas
    src/ui/content.rs vistas lista, simple y cuadrícula; selección y orden
    src/ui/details.rs detalle editable, portada, colección, etiquetas e highlights
    src/ui/highlights.rs página global de highlights
    src/ui/dialogs.rs ajustes, duplicados e IA
    src/ui/modals.rs  nuevo marcador, colecciones, confirmaciones y atajos
    src/theme.rs      paleta y tipografía
  pocket-cli/       `pocket`
shared/
  schemas/          JSON Schema de article.json, config y exportación
  fixtures/         páginas HTML reales para pruebas y demos
extension/          WebExtensions MV3 en TypeScript
scripts/            smoke test, semilla de demo, iconos
docs/               esta documentación
```

## Pruebas

- **`pocket-core`** (200 pruebas): ida y vuelta del formato, escritura atómica, normalización de
  etiquetas, extracción sobre fixtures, conversión a Markdown, índice y ranking, import/export y
  sincronización Git real contra repositorios bare temporales (incluye detección de conflictos y
  modo sin conexión).
- **`pocket-server`** (24 pruebas de integración): router ejecutado en proceso con
  `tower::ServiceExt::oneshot`; cubre token, CORS, guardado, búsqueda, PATCH, borrado y errores.
- **`pocket-app`**: pruebas unitarias de las etiquetas de vistas y orden, las coberturas de
  respaldo y las utilidades de URL.
- **`scripts/smoke-api.ps1`**: extremo a extremo real, con servidor en un puerto y peticiones
  idénticas a las de la extensión.

Las pruebas de Git se saltan solas si `git` no está disponible. Las de ficheros usan directorios
temporales, así que no tocan tu biblioteca.

## Añadir un campo al formato

1. `model.rs`: añade el campo con `#[serde(default)]` y el nombre en camelCase.
2. `library.rs`: inclúyelo en `save_article`/`save_metadata` si aplica.
3. `shared/schemas/article.schema.json`: actualiza el esquema.
4. `docs/data-format.md`: documenta tipo, obligatoriedad y valor por defecto.
5. `index.rs`: si debe ser buscable, añádelo al `haystack` y al ranking.
6. Añade una prueba de ida y vuelta que compruebe que un JSON sin el campo sigue cargando.

## Añadir un endpoint

1. `pocket-server/src/lib.rs`: handler + ruta + tipo de respuesta (`camelCase`).
2. Reutiliza `Service`; si es lento, envuélvelo en `blocking(...)`.
3. Documenta la ruta en [`api.md`](api.md) con un ejemplo y su código de error.
4. Añade una prueba en `crates/pocket-server/tests/api.rs`.

## Convenciones

- Código, nombres de tipos y comentarios técnicos: **inglés**.
- Interfaz, mensajes de error de usuario, documentación y commits: **español**.
- `rustfmt` con `max_width = 100`; `clippy` con los lints del workspace (`all`) y `-D warnings` en CI.
- Los errores de `pocket-core` llevan contexto y un `code()` estable; nunca `unwrap` en código de
  producción (sí está permitido para selectores CSS constantes y en pruebas).
- Escritura de ficheros siempre atómica (`fsutil::write_atomic`).

## Depuración

```bash
# Logs de la aplicación
RUST_LOG=debug cargo run -p pocket-app

# La API a mano
curl -s http://127.0.0.1:47821/v1/health -H "Authorization: Bearer $TOKEN"

# Ver los ficheros que produce una operación
pocket add https://example.com --html shared/fixtures/article-notas.html
find "Documentos/Open Pocket" -maxdepth 3 -type f
```

La ventana tiene un modo de captura para revisar la interfaz sin hacer clic:

```bash
cargo run -p pocket-app -- --library .dsh-tmp/demo/library --no-api \
  --screenshot .dsh-tmp/demo/shot.png
# --dialog add|settings para capturar los diálogos
```

## Antes de enviar un cambio

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
(cd extension && pnpm run typecheck && pnpm test && pnpm run build)
pwsh -NoProfile -File scripts/smoke-api.ps1
```
