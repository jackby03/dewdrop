# Auditoría de Clean Code — Dewdrop (open-raindrop/needlefish)

- **Fecha:** 2026-12-08
- **Alcance:** workspace Rust (`pocket-core`, `pocket-server`, `pocket-app`, `pocket-cli`, ~27k líneas) + extensión TypeScript
- **Rol:** auditoría de solo lectura — no se modificó código

## Resumen ejecutivo

La arquitectura de alto nivel es sólida: separación de crates limpia
(`core` sin UI ni red saliente; `server`/`app`/`cli` delgados sobre `Service`),
documentación de arquitectura y ADRs, tests, lints de workspace y `unsafe`
prohibido.

La deuda técnica está concentrada en **organización a nivel de archivo**:
funciones monolíticas de 800–1000 líneas, un struct de estado con ~83 campos,
una fachada de servicio con 87 métodos públicos y duplicaciones de bootstrap.

## Índice de hallazgos

| # | Severidad | Hallazgo | Ubicación |
|---|-----------|----------|-----------|
| 1 | Crítico | `handle()` — 986 líneas, un `match` con ~30 comandos | `crates/pocket-cli/src/main.rs:545` |
| 2 | Crítico | `apply()` — 844 líneas, dispatcher de todas las acciones | `crates/pocket-app/src/app.rs:1017` |
| 3 | Crítico | `PocketApp` — ~83 campos en un solo struct | `crates/pocket-app/src/app.rs:439` |
| 4 | Alto | `Service` — 87 métodos públicos (fachada acumulativa) | `crates/pocket-core/src/service.rs` |
| 5 | Alto | Doble API `/v1/articles` vs `/v1/bookmarks` | `crates/pocket-server/src/v2.rs` |
| 6 | Alto | Módulo `v2` que sirve rutas `/v1/*` (nombre engañoso) | `crates/pocket-server/src/v2.rs:31` |
| 7 | Medio | Bootstrap del servidor duplicado 3 veces | `app.rs:1992`, `main.rs:91`, `main.rs:1848` |
| 8 | Medio | Funciones largas restantes (>140 líneas) | ver detalle abajo |
| 9 | Medio | `#[allow(dead_code)]` en UI | `ui/dialogs.rs:1267`, `ui/highlights.rs:204` |
| 10 | Bajo | ~529 `unwrap()`/`expect()` (mayoría en tests) | varios |
| 11 | Bajo | Naming `pocket-*`/`OPEN_POCKET_*` bajo marca Dewdrop | workspace |

## Detalle

### 1–2. Funciones monolíticas (crítico)

`handle()` en el CLI y `apply()` en la app son dispatchers gigantes: cada
comando/acción nueva engorda la función, mezcla parsing, lógica de negocio e
I/O, y hace inviable testear brazos individuales.

- `crates/pocket-cli/src/main.rs:545-1530` — `fn handle(service, command, config_path)`
- `crates/pocket-app/src/app.rs:1017-1860` — `fn apply(&mut self, action: Action)`

**Recomendación:** extraer cada brazo a una función/módulo por dominio
(`commands/add.rs`, `commands/search.rs`, … en CLI;
`app/actions/collections.rs`, `app/actions/sync.rs`, … en app).

### 3. `PocketApp` como god object (crítico)

~83 campos en `app.rs:439-536`. El patrón correcto ya existe parcialmente
(`ReaderState`, `CollectionDialog`, `ScreenshotRequest` extraídos), pero la
migración quedó incompleta. Agrupar por feature: `SelectionState`,
`SyncState`, `ApiState`, `SettingsState`, `ReaderState` (ya existe).

### 4. `Service` fachada acumulativa (alto)

87 métodos públicos cubriendo artículos, colecciones, highlights, trash,
sync, stats, organize y AI. Cada consumidor ve toda la superficie.

**Recomendación:** evaluar segregación por contexto de uso o módulos de
comando internos; al menos documentar qué métodos forman la API pública
estable.

### 5–6. Doble superficie de API y versionado confuso (alto)

- `/v1/articles` y `/v1/bookmarks` coexisten como alias del mismo `Article`,
  con conversiones (`from_article` en `v2.rs:439`, `into_id` en `v2.rs:529`).
  Deuda de compatibilidad permanente: cada cambio de modelo toca dos
  serializers.
- El módulo se llama `v2` pero enruta `/v1/*` (`v2.rs:31-61`). El nombre
  contradice el contenido.

**Recomendación:** deprecar una de las rutas con timeline y renombrar el
módulo (`collections.rs`, `bookmarks.rs`, …) o alinear versionado real.

### 7. Bootstrap del servidor duplicado (medio)

La secuencia `ApiState::new` → `spawn` → manejo de token está repetida en:

- `crates/pocket-app/src/app.rs:1992` (`restart_api`)
- `crates/pocket-app/src/main.rs:91`
- `crates/pocket-cli/src/main.rs:1848-1849` (`serve`)

**Recomendación:** una sola función de bootstrap compartida (p. ej.
`pocket_server::serve_with_token(...)`).

### 8. Funciones largas restantes (medio)

| Ubicación | Líneas | Función |
|---|---|---|
| `pocket-app/src/app.rs:2153` | 171 | `keyboard()` |
| `pocket-app/src/app.rs:2011` | 142 | `handle_messages()` |
| `pocket-app/src/app.rs:540` | 126 | `PocketApp::new` |
| `pocket-server/src/v2.rs:545` | 121 | `create_bookmark` |
| `pocket-server/src/v2.rs:324` | 115 | `collection_bookmarks` |
| `pocket-core/src/service.rs:282` | 166 | `Service::save` |

`keyboard()` mezcla atajos + mutación de estado + foco; `handle_messages()`
es una cadena de `if let` candidata a tabla de dispatch.

### 9. Código muerto silenciado (medio)

- `crates/pocket-app/src/ui/dialogs.rs:1267` — `#[allow(dead_code)]`
- `crates/pocket-app/src/ui/highlights.rs:204` — `#[allow(dead_code)]`

**Recomendación:** eliminar o justificar con comentario.

### 10. `unwrap()`/`expect()` (bajo)

~529 ocurrencias totales; la gran mayoría en tests. Concentración en
`service.rs` (62), `migrate.rs` (45), `import_export.rs` (45),
`raindrop/mod.rs` (35), `sync/mod.rs` (31), `index.rs` (28). Pendiente:
verificar cuántas están en rutas de error de producción vs. bloques
`#[cfg(test)]`.

### 11. Naming técnico vs. marca (bajo)

Crates `pocket-*`, binario `pocket`, env vars `OPEN_POCKET_*`, carpeta
`.open-pocket/` bajo la marca "Dewdrop". Documentado como decisión
intencional en `README.md`; deuda latente solo si se decide unificar el
identificador.

## Anti-patrones de Clean Architecture

Verificación de direcciones de dependencia y fronteras (agregado en segunda pasada):

### A1. Fachada que filtra — consumidores bypassean `Service` (alto)

`Service` expone getters de infraestructura (`library()`, `index()`,
`collections()` en `service.rs:178,200,206`) y los consumidores los usan para
acceder a datos crudos saltándose las invariantes del servicio:

- `pocket-server/src/v2.rs:136` — `service.library().list()` (lista sin filtros del servicio)
- `pocket-server/src/v2.rs:911` — `service.library().load_meta(&id)` (lee `article.json` directo de disco, saltándose indexado/estado)
- `pocket-server/src/v2.rs:348,358` — `service.library().list().iter().filter(...)` reimplementa lógica de conteo que debería vivir en `Service`
- `pocket-cli/src/main.rs:821,993,1277,1300` — mismo patrón

**Consecuencia:** la "única puerta" al dominio es ilusoria; cualquier consumidor
puede leer el almacenamiento por debajo del servicio. Si `Service` agrega una
invariante (índice consistente, normalización), estos accesos directos la
violan silenciosamente.

**Recomendación:** hacer los getters `pub(crate)` o reemplazarlos por métodos
de consulta en `Service` (`service.articles()`, `service.article_meta(id)`).

### A2. Dominio con infraestructura adentro — `extract` hace HTTP (medio)

`pocket-core` contiene `HttpFetcher` (reqwest) en `extract/fetch.rs`. La
inversión de dependencia existe (`trait Fetcher` + `open_with_fetcher` en
`service.rs:160`), lo cual es correcto, pero el crate de dominio sigue
conociendo el detalle de red: timeouts, TLS, charset, compresión viven en core.

Para un proyecto local-first es una decisión pragmática y está documentada
("sin red saliente salvo descargas explícitas"), pero si el dominio creciera
(sync remoto, providers de AI) convendría mover `HttpFetcher` a un crate de
infraestructura o feature-gatearlo.

### A3. `Service` mezcla tres responsabilidades (medio)

Un solo struct posee: biblioteca (`Library`), índice de búsqueda
(`SearchIndex`), árbol de colecciones (`CollectionTree`), configuración
(`AppConfig` con `settings_mut`/`replace_settings`/`persist_settings`) y el
fetcher. Es una "application service" que se convirtió en service locator /
God object del dominio — raíz de los 87 métodos públicos (hallazgo #4).

### A4. DTOs paralelos en el servidor sin anti-corruption layer formal (medio)

`v2.rs` define tipos de respuesta propios y convierte con `from_article`
(`v2.rs:439`) / `into_id` (`v2.rs:529`) en cada handler. Es una ACL manual
repetida por ruta: cada cambio en `Article` exige tocar N conversiones.
Sumado a la dualidad `/v1/articles` vs `/v1/bookmarks` (hallazgo #5), el
contrato HTTP está duplicado dos veces sobre el mismo modelo.

### A5. Singleton mutable compartido — `Arc<Mutex<Service>>` (bajo)

`ApiState` envuelve `Service` en `Arc<Mutex<…>>` (`lib.rs:37-44`): todos los
handlers serializan sobre un único lock. Correcto para una app local de un
solo usuario, pero es un anti-patrón de concurrencia si el servidor creciera
(locks en I/O, head-of-line blocking). Alternativa: `tokio::sync::Mutex` con
scoping mínimo, o separar lectura (index) de escritura (library).

### A6. Lógica de aplicación en los bordes (bajo)

- CLI: `handle()` mezcla parsing de `Command`, formateo de salida y orquestación
  de `Service` en el mismo match de 986 líneas.
- App: `apply()` ejecuta mutaciones de estado de UI y de dominio sin frontera
  clara entre "action handler" y "domain command".

Ambos bordes carecen de una capa de aplicación delgada que traduzca
comandos externos → casos de uso de `Service`.

## Lo que NO es anti-patrón aquí

- **Dirección de dependencias:** unidireccional y correcta
  (`app`/`cli`/`server` → `core`; `core` no conoce a nadie). Cargo.toml lo
  garantiza.
- **Inversión de dependencias para fetch:** `trait Fetcher` +
  `open_with_fetcher` permite tests sin red (`service.rs:160`).
- **Servidor delgado:** los handlers delegan en `Service` (correcto, salvo los
  bypasses del hallazgo A1).
- **Sin framework pesado ni ORM:** archivos como fuente de verdad + índice
  derivado = arquitectura hexagonal pragmática bien aplicada al dominio
  (documentos, no entidades relacionales).

## Aspectos positivos

- Capas limpias y dependencia unidireccional (`app`/`cli`/`server` → `core`).
- Módulos de `core` cohesivos y de tamaño razonable (`extract/`, `sync/`,
  `raindrop/`).
- Tests unitarios junto al código + integración (`tests/api.rs`,
  `tests/v2.rs`, `roundtrip.rs`, `performance.rs`).
- Cero TODOs acumulados (1 en todo el repo) y cero bloques de código
  comentado.
- `unsafe_code = forbid` y lints de clippy en workspace.
- Principio arquitectónico sólido: "los ficheros son la verdad", índice
  derivado reconstruible.

## Prioridad de refactor sugerida

0. Cerrar los bypasses de `Service` (A1): getters de infraestructura →
   métodos de consulta, antes de cualquier refactor grande.
1. Extraer brazos de `handle()` (CLI) y `apply()` (app) a módulos por dominio.
2. Agrupar campos de `PocketApp` en sub-structs por feature.
3. Resolver dualidad `articles`/`bookmarks` y renombrar módulo `v2`.
4. Centralizar bootstrap del servidor.
5. Eliminar `allow(dead_code)` y auditar unwraps en producción.
