# Dewdrop

**Gestor de marcadores local-first y open source (AGPL-3.0)**, inspirado en Raindrop.io. Guarda tus sitios favoritos en tu disco, con colecciones anidadas, highlights, etiquetas, notas y búsqueda avanzada sin conexión. Importa desde Raindrop, Chrome, Edge, Brave o Firefox y expórtalos cuando quieras.

![Gestor de marcadores de Open Pocket](docs/images/app-light.png)

Sin cuentas. Sin servidores. Sin telemetría. La biblioteca son ficheros que puedes copiar,
versionar con Git o abrir dentro de veinte años.

**Objetivo:** ser una copia local y open source de [Raindrop.io](https://raindrop.io): la misma
ergonomía (colecciones anidadas, vistas, highlights, búsqueda con filtros) con los datos en tu
disco, sin cuenta ni nube. El plan y las fases de esa migración están en
[`docs/plan-raindrop-local.md`](docs/plan-raindrop-local.md).

---

## Qué hace

- **Guarda** un enlace desde la app o desde la extensión del navegador.
- **Organiza** con carpetas (`Trabajo/Clientes`), etiquetas, favoritos y archivo.
- **Detecta** dominios repetidos y páginas guardadas dos veces, y **organiza con reglas**
  ([`docs/organizacion.md`](docs/organizacion.md)).
- **Ordena con IA** (opcional): un modelo propone carpetas y etiquetas, tú aplicas.
- **Organiza con reglas** (sin IA): consolida carpetas heredadas, clasifica por dominio y detecta
  duplicados exactos. `pocket organize`.
- **Busca** al instante en título, URL, notas y etiquetas.
- **Abre** el sitio en tu navegador con un clic (o doble clic en la lista).
- **Importa** los marcadores de **Chrome, Edge y Brave** directamente de su perfil, o desde un
  HTML exportado (también de Firefox).
- **Exporta** a un HTML que **Chrome, Edge, Brave y Firefox** importan, agrupado por etiqueta.
- **Sincroniza** (opcional) con un repositorio Git privado, detectando conflictos en lugar de
  pisarlos.
- **Funciona sin conexión** y sin cuenta: la biblioteca vive en tu carpeta.

## Estado

Versión **1.0.0** (licencia **AGPL-3.0**). Probado en Windows 11: 232 pruebas Rust (189 de núcleo, 7 de la caché del
índice, 3 de ida y vuelta, 3 del servidor, 15 de API v1, 9 de API v2, 5 de la app y 1 doctest),
35 pruebas de la extensión y 18 comprobaciones de smoke HTTP. Con 10 000 marcadores el arranque en
caliente tarda 202-236 ms y la búsqueda tiene un p95 de 63 ms.

| Parte             | Estado                                                              |
| ----------------- | ------------------------------------------------------------------- |
| Biblioteca        | ✅ ficheros portables, colecciones anidadas, índice persistente      |
| API local         | ✅ v2 (colecciones, highlights, papelera, búsqueda) y alias v1       |
| App de escritorio | ✅ tres paneles, vistas, detalle, highlights, papelera, importación  |
| Extensión         | ✅ 0.4.0: colección, etiquetas, nota y resaltado; carga real pendiente |
| Navegadores       | 🟡 contrato probado; carga manual pendiente (ver compatibilidad)      |

Matriz detallada: [`docs/compatibility.md`](docs/compatibility.md).

## Inicio rápido

Requisitos: **Rust 1.92+**, y **Node 20+** sólo para compilar la extensión. Git 2.20+ es opcional.

```bash
git clone https://github.com/open-pocket/open-pocket
cd open-pocket

cargo run -p pocket-app          # abre la app y crea la biblioteca
```

La biblioteca se crea en `Documentos/Open Pocket` (configurable con `--library`).

### Importar tus marcadores del navegador

En la app: **Ajustes → Datos → Importar marcadores del navegador**. Aparecen los perfiles de
Chrome, Edge y Brave detectados con su número de marcadores; un clic y listo. Las carpetas se
convierten en etiquetas y los duplicados se omiten.

Desde la terminal:

```bash
pocket import-browser --list                 # perfiles detectados
pocket import-browser --browser chrome       # importa todos los perfiles de Chrome
pocket import-browser --all                  # Chrome + Edge + Brave
pocket import-browser --file "C:\ruta\Bookmarks"
```

Firefox guarda los marcadores en una base de datos SQLite que no podemos leer sin una dependencia
nativa: expórtalos a HTML desde Firefox y usa **Importar marcadores HTML**.

### Organización automática (sin IA)

```bash
pocket organize                    # propuesta: carpetas y duplicados
pocket organize --apply            # consolida carpetas por dominio y tema
pocket organize --apply --dedupe   # además elimina duplicados exactos
```

También en **Salud → Organizar automáticamente**. Reglas y criterios:
[`docs/organizacion.md`](docs/organizacion.md).

### Exportar a Chrome, Edge, Brave o Firefox

**Ajustes → Datos → Exportar para navegadores (HTML)** genera un `bookmarks.html` con carpetas
por etiqueta. En el navegador: *Marcadores → Importar marcadores → Archivo HTML*.

```bash
pocket export bookmarks.html
```

### Carpetas, sitios y asistente IA

- **Carpetas** en la barra lateral, con jerarquía (`Desarrollo/Rust`). Se crean escribiendo el
  nombre en el campo *Carpeta* del detalle y pulsando **Crear carpeta**, o con clic derecho sobre un
  marcador → *Mover a carpeta*. También `pocket folder <id> "Desarrollo/Rust"` y, para convertir las
  etiquetas importadas en carpetas, **Salud → Crear carpetas desde etiquetas** o
  `pocket autofolder --apply`.
- **Sitios**: los dominios con más marcadores aparecen en la barra lateral; el botón **Salud**
  muestra duplicados exactos, dominios repetidos y cuántos marcadores no tienen carpeta ni etiquetas.
- **IA**: botón **IA** → el modelo propone carpetas/etiquetas y duplicados; nada se escribe hasta
  pulsar *Aplicar*. Se configura en **Ajustes → Asistente IA** con tu clave de
  [OpenCode Go](https://opencode.ai/docs/console/go/) o cualquier API compatible con OpenAI.
  Detalles: [`docs/ai.md`](docs/ai.md).

### Extensión (Chrome, Edge, Brave)

```bash
cd extension
pnpm install
pnpm build
```

`chrome://extensions` (Edge: `edge://extensions`, Brave: `brave://extensions`) → modo
desarrollador → **Cargar descomprimida** → `extension/dist`. Copia la dirección y el token de
**Ajustes → Extensión** en las opciones de la extensión.

Guía completa, permisos y Firefox: [`docs/extension-dev-mode.md`](docs/extension-dev-mode.md).

## Cómo funciona

```text
navegador ──(HTTP 127.0.0.1 + token)──▶ app ──▶ <biblioteca>/bookmarks/<id>/{article.json, content.md}
                                            └─ búsqueda en memoria · Git opcional
```

Un proceso de escritorio contiene la ventana, la biblioteca y la API local. La extensión sólo
envía la URL y el título; la app guarda el marcador al instante, sin descargar la página.

## El formato importa

```text
Open Pocket/
  library.json
  articles/
    20261204T120000Z-3f9a2c/
      article.json     ← metadatos legibles
      content.md       ← notas legibles (puede estar vacío en un marcador)
```

No hay base de datos propietaria: el índice se reconstruye desde los ficheros y puedes abrir la
biblioteca con cualquier editor. Especificación: [`docs/data-format.md`](docs/data-format.md).

## Privacidad

Lo que guardas se queda en tu carpeta. Importar marcadores **lee** el fichero de tu navegador en su
sitio (no lo copia ni lo sube). Lo único que sale del ordenador es la sincronización con *tu*
repositorio, si la configuras. Detalles: [`docs/privacy.md`](docs/privacy.md).

## Estructura del repositorio

```text
crates/pocket-core/    biblioteca, importación de navegadores, índice, sync
crates/pocket-server/  API local (axum, loopback, token)
crates/pocket-app/     aplicación de escritorio (eframe/egui)
crates/pocket-cli/     `pocket`: todo lo anterior sin ventana
extension/             WebExtensions MV3 en TypeScript
shared/schemas/        JSON Schema de los formatos
shared/fixtures/       marcadores y páginas de ejemplo
docs/                  arquitectura, formato, API, sync, privacidad, desarrollo
scripts/               smoke test HTTP, semilla de demo, iconos
```

## Desarrollo

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

pwsh -NoProfile -File scripts/smoke-api.ps1     # extremo a extremo por HTTP
pwsh -NoProfile -File scripts/seed-demo.ps1     # biblioteca de demostración
```

Guía completa: [`docs/development.md`](docs/development.md). Cómo contribuir:
[`CONTRIBUTING.md`](CONTRIBUTING.md).

## Limitaciones conocidas

- La extensión se instala en modo desarrollo; no hay publicación en tiendas.
- Firefox no se puede importar directamente (su base de datos es SQLite); usa el HTML.
- La interfaz está en español; el código y los formatos, en inglés.
- macOS sin probar; Linux compila y pasa las pruebas en CI.
- No hay cifrado propio de la biblioteca.

## Licencia

MIT. Ver [`LICENSE`](LICENSE).
