# Arquitectura

Open Pocket gestiona **marcadores**: enlaces con título, etiquetas, notas y favorito. No incluye
lector de artículos; el sitio se abre en el navegador del sistema. La extracción de texto existe,
pero es opcional y está desactivada por defecto.

## Principios

1. **Los ficheros son la verdad.** La biblioteca es una carpeta de documentos portables
   ([`data-format.md`](data-format.md)). Todo lo demás —índice, estado de sincronización, cachés—
   es derivado y reconstruible.
2. **Sin cuenta, sin servidor.** La aplicación funciona con la red apagada y sin registrarse. El
   único servicio de red es la API local de la extensión, que no sale del ordenador.
3. **El usuario es el dueño de los datos.** Exportar es copiar una carpeta; salir es no usar el
   programa. Nada queda encerrado en una base de datos propietaria.
4. **Permisos mínimos.** La extensión sólo actúa cuando pulsas Guardar y sólo habla con
   `127.0.0.1`.

## Componentes

```text
┌──────────────────────────────┐        ┌────────────────────────────┐
│  Extensión (WebExtensions)   │        │  Interfaz de escritorio    │
│  TypeScript · MV3            │        │  Rust + egui/eframe        │
│  popup · options · worker    │        │  biblioteca · lector       │
└──────────────┬───────────────┘        └─────────────┬──────────────┘
               │ HTTP loopback + Bearer                │ llamadas directas
               ▼                                       ▼
      ┌────────────────────────────────────────────────────────┐
      │  pocket-server · API axum (127.0.0.1, token, CORS)     │
      └───────────────────────────┬────────────────────────────┘
                                  │ Arc<Mutex<Service>>
                                  ▼
      ┌────────────────────────────────────────────────────────┐
      │  pocket-core                                           │
      │  model · library · extract · index · sync · import/export │
      └────────────────────────────────────────────────────────┘
                                  ▲
                                  │ misma API
      ┌───────────────────────────┴────────────────────────────┐
      │  pocket-cli · `pocket` (headless, scripts, pruebas)     │
      └────────────────────────────────────────────────────────┘
```

| Crate           | Responsabilidad                                                                 |
| --------------- | ------------------------------------------------------------------------------- |
| `pocket-core`   | Modelo, lectura/escritura de la biblioteca, extracción, índice, Git, import/export. Sin interfaz ni red saliente salvo la descarga de artículos. |
| `pocket-server` | API HTTP local: enrutado, token, CORS, ciclo de vida del servidor.               |
| `pocket-app`    | Ventana nativa (eframe/egui), lector Markdown, ajustes, trabajos en segundo plano. |
| `pocket-cli`    | Todo lo anterior sin ventana: añadir, buscar, exportar, sincronizar, servir.     |

La especificación original hablaba de `desktop/` y `shared/`. En este repositorio el escritorio
son cuatro crates (`crates/pocket-*`) porque el código se comparte entre la ventana, la API y la
CLI; `shared/` mantiene lo que no es Rust (esquemas y fixtures).

## Por qué Rust + egui

| Opción                          | Ventaja                                                    | Motivo para descartarla                                      |
| ------------------------------- | ---------------------------------------------------------- | ------------------------------------------------------------ |
| **Rust + eframe/egui** (elegida)| Un solo binario, sin runtime web, tipografía del sistema, arranque inmediato. | El diseño de la interfaz se escribe a mano.                  |
| Tauri + frontend web            | UI web moderna y reutilizable.                              | Dos toolchains y un runtime web para una app de lectura.     |
| Electron                        | Ecosistema enorme.                                          | 100+ MB, Node y Chromium embebidos para leer texto.          |
| Servidor local + navegador      | Cero toolchain adicional.                                   | No es una aplicación de escritorio; pestañas y permisos del navegador. |

La interfaz sigue el lenguaje visual de Pocket: superficie neutra, un único acento rojo, tarjetas
redondeadas y tipografía del sistema. Como no hay lector, el panel derecho muestra los metadatos
del marcador y un botón para abrirlo en el navegador.

## Por qué una API HTTP local y no *native messaging*

La especificación dejaba abiertas las dos opciones. Se eligió **HTTP en loopback**:

| Criterio                  | API HTTP local                                        | Native messaging                                              |
| ------------------------- | ----------------------------------------------------- | ------------------------------------------------------------- |
| Instalación               | Nada: la app ya escucha.                               | Manifiesto nativo por navegador + claves de registro en Windows + ruta absoluta por sistema. |
| ID de la extensión        | Irrelevante.                                          | Debe ser fijo (clave pública) para que el manifiesto la reconozca. |
| Multi-navegador           | El mismo código para Chrome, Edge y Firefox.           | Ficheros y rutas distintas por navegador y sistema.            |
| Depuración                | `curl`, el smoke test y las herramientas del navegador. | Hay que depurar stdin/stdout de un proceso.                    |
| Superficie de ataque      | Puerto TCP local, mitigado con token + origen + loopback. | Sin puerto, pero con un ejecutable instalado en el sistema. |

Riesgos asumidos y sus mitigaciones:

- **Cualquier programa local puede llamar a la API.** También podría leer los ficheros de la
  biblioteca, así que no cambia el modelo de seguridad: el token evita que lo haga una *página
  web* o un proceso casual, no un programa con los mismos permisos del usuario.
- **Orígenes web.** La API exige `Authorization` (no es una petición simple), comprueba que el
  `Origin`, si existe, sea un esquema de extensión y responde al *preflight* con
  `Access-Control-Allow-Private-Network: true` para que Chrome no bloquee la conexión a loopback.
  Una web abierta en el mismo navegador no puede leer ni escribir.
- **El token se muestra en la UI y se guarda en la configuración** (permisos de usuario en Unix).
  No se escribe nunca en la biblioteca ni se sincroniza.

## Un proceso, tres caras

```text
hilo principal   ── eframe/egui: dibuja la ventana y atiende teclado/ratón
hilo "api"       ── runtime tokio: axum escuchando en 127.0.0.1
hilos de trabajo ── descarga + extracción, sincronización, import/export
```

- GUI y API comparten un `Arc<Mutex<Service>>`: lo que guarda la extensión se escribe en los
  mismos ficheros que está mostrando la ventana.
- La ventana comprueba cada pocos segundos si la biblioteca cambió (huella de `id + updatedAt`) y
  recarga la lista: así aparece un artículo guardado desde el navegador sin reiniciar.
- Las operaciones lentas (red, Git, disco) corren en hilos de trabajo y comunican resultados por
  canales; la interfaz nunca se bloquea con una descarga.
- La CLI usa el mismo `Service`, y `pocket serve` levanta sólo la API (útil para un equipo sin
  entorno gráfico o para el smoke test).

## Flujo de guardado

```text
                app: pegas una URL                  extensión: botón Guardar
                        │                                   │
                        │                                   ├─ ejecuta readPage (título, selección)
                        │                                   └─ POST /v1/articles (token + Origin)
                        ▼                                   ▼
                 Service::save  ◀───────────────────────────┘
                        ├─ normaliza la URL
                        ├─ si `network.fetchContent` está activo, descarga y extrae (opcional)
                        ├─ escribe article.json + content.md (atómico)
                        └─ actualiza el índice en memoria
                        │
                        ▼
             201 Created { id, title, alreadyExisted, … }
```

Guardar un marcador **no descarga la página** por defecto: es instantáneo y funciona sin conexión.
Si el usuario activa la descarga de contenido, la app reutiliza el mismo extractor que sirve para
la importación de enlaces.

## Importación desde navegadores

`pocket-core::browser_bookmarks` lee el fichero `Bookmarks` de cada perfil de Chrome, Edge, Brave,
Chromium, Vivaldi u Opera:

- Chrome lo guarda en `%LOCALAPPDATA%\<navegador>\User Data\<perfil>\Bookmarks` (macOS y Linux
  tienen rutas equivalentes).
- El documento es JSON con un árbol de carpetas y entradas `{type: "url", name, url, date_added}`.
- Las **carpetas se convierten en etiquetas** (máximo tres niveles, ignorando «Barra de
  marcadores» y similares).
- `date_added` es tiempo en microsegundos desde 1601; se convierte a RFC 3339.
- Los duplicados se detectan por URL (sin `www.`, sin barra final, sin fragmento).

Firefox usa SQLite (`places.sqlite`), así que su vía es exportar a HTML e importarlo.

## Búsqueda e índice

El índice es una caché en memoria: una lista de documentos con los campos aplanados y su texto
plano. Se construye al abrir la biblioteca y se refresca con una huella (SHA-256 de
`id + updatedAt + status + contentHash`).

- Consulta: todos los términos deben aparecer (AND), insensible a mayúsculas y acentos tal como
  estén escritos.
- Ranking: peso 6 para el título, 4 etiquetas, 3 notas, 2 URL, 1 cuerpo; desempate por fecha.
- Filtros: etiqueta, estado, favoritos, ocultar archivados.
- Reconstruible: `pocket reindex`, Ajustes → Reconstruir índice, o borrar `.open-pocket/`.

**Decisión: sin SQLite.** El MVP compila sin dependencias en C (ver más abajo), y a esta escala
—bibliotecas personales de miles de artículos— un índice en memoria con `contains` es más simple,
no se corrompe y no necesita migraciones. La interfaz (`SearchIndex`) está aislada para poder
añadir FTS5 más adelante sin tocar el formato de datos.

## Compilación sin dependencias nativas

El entorno de desarrollo original no podía compilar C (el compilador MSVC fallaba al invocarse
desde `cc-rs`), así que todo el árbol se mantiene **libre de C**:

- HTTP con `reqwest` + `native-tls` (Schannel en Windows, Security.framework en macOS, OpenSSL del
  sistema en Linux) en lugar de `rustls`/`aws-lc-sys`.
- SQLite sustituido por el índice en memoria descrito arriba.
- `scraper`/`html5ever` y `egui` son Rust puro.

Consecuencia práctica: en Linux hace falta OpenSSL instalado (habitual) y no hace falta `cmake`,
`nasm` ni un compilador de C además de enlazar Rust.

## Consistencia y errores

- Escritura atómica: temporal en el mismo directorio + `rename`; `article.json` al final.
- Los errores se modelan en un enum con `code()` estable (`invalid_url`, `not_found`,
  `sync_conflict`, `git_unavailable`…), que la API traduce a códigos HTTP y la CLI a mensajes.
- La sincronización nunca fuerza: ante conflictos hace `merge --abort` y devuelve los ficheros en
  conflicto, dejando la copia local intacta.

## Alternativas descartadas

- **Base de datos como fuente de verdad**: contradice el objetivo de datos portables.
- **Servidor propio para sincronizar**: crea cuentas y dependencia de infraestructura, justo lo
  que la especificación excluye.
- **Extensión publicada en tiendas**: el MVP se instala en modo desarrollo (ver
  [`extension-dev-mode.md`](extension-dev-mode.md)).
