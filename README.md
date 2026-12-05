# Open Pocket

**Lectura posterior, local-first.** Guarda páginas, límpialas para leerlas y consérvalas en tu
disco como ficheros que puedes abrir sin esta aplicación.

![Lector de Open Pocket](docs/images/app-light.png)

Sin cuentas. Sin servidores. Sin telemetría. La biblioteca es una carpeta; la sincronización con
GitHub o GitLab es opcional y usa *tu* repositorio.

---

## Qué hace

- **Guarda** una URL desde la app o desde la extensión del navegador.
- **Extrae** el artículo: metadatos, texto principal en Markdown y, si falla, al menos el enlace.
- **Lee** sin conexión, con tipografía del sistema y modo claro u oscuro.
- **Organiza** con etiquetas, favoritos, notas y estados (pendiente, leído, archivado).
- **Busca** en título, texto, URL, notas y etiquetas.
- **Exporta** en el mismo formato que usa la biblioteca, en JSON o como marcadores HTML.
- **Sincroniza** (opcional) con un repositorio Git privado, detectando conflictos en lugar de
  pisarlos.

Y lo que no hace, a propósito: no crea cuentas, no aloja tus lecturas, no captura páginas en
segundo plano y no promete capturar perfectamente todos los sitios.

## Estado

Versión **0.1.0** (MVP). Probado en Windows 11 con 112 pruebas de núcleo, 15 de integración de la
API y un smoke test HTTP que reproduce las peticiones de la extensión.

| Parte                | Estado                                                                 |
| -------------------- | ---------------------------------------------------------------------- |
| `pocket-core`        | ✅ biblioteca, extracción, búsqueda, import/export, sync Git            |
| API local            | ✅ axum en loopback, token, CORS de extensiones                        |
| App de escritorio    | ✅ Rust + egui, lector, ajustes, trabajos en segundo plano              |
| Extensión            | ✅ compila y el contrato HTTP está verificado; carga real pendiente      |
| Documentación        | ✅ formato, arquitectura, API, sync, privacidad, instalación            |

La matriz detallada (navegadores y sistemas realmente probados) está en
[`docs/compatibility.md`](docs/compatibility.md).

## Inicio rápido

Requisitos: **Rust 1.92+**, y **Node 20+** sólo si quieres compilar la extensión. Git 2.20+ es
opcional (sincronización).

```bash
git clone https://github.com/open-pocket/open-pocket
cd open-pocket

# Aplicación de escritorio (levanta también la API local y crea la biblioteca)
cargo run -p pocket-app

# O la CLI, sin ventana
cargo run -p pocket-cli -- add https://es.wikipedia.org/wiki/Lectura --tag lectura
cargo run -p pocket-cli -- list
```

La biblioteca se crea en `Documentos/Open Pocket` (configurable con `--library`).

### Extensión

```bash
cd extension
pnpm install
pnpm build
```

Luego, en Chrome o Edge: `chrome://extensions` → modo desarrollador → **Cargar descomprimida** →
`extension/dist`. Copia la dirección y el token de **Ajustes → API local** en las opciones de la
extensión y prueba la conexión.

Instrucciones completas (Firefox incluido): [`docs/extension-dev-mode.md`](docs/extension-dev-mode.md).

## Cómo funciona

```text
navegador ──(HTTP 127.0.0.1 + token)──▶ app de escritorio ──▶ articles/<id>/{article.json, content.md}
                                              │
                                              └─ búsqueda en memoria, sincronización Git opcional
```

Un solo proceso de escritorio contiene la ventana, la biblioteca y la API local. La extensión sólo
envía la URL (y, opcionalmente, el HTML ya cargado); la app descarga, extrae y guarda.

## El formato importa

```text
Open Pocket/
  library.json
  articles/
    20261204T120000Z-3f9a2c/
      article.json     ← metadatos legibles, versionados
      content.md       ← el artículo en Markdown
      original.html    ← opcional
```

No hay base de datos propietaria: el índice de búsqueda se reconstruye desde los ficheros. Puedes
abrir la biblioteca con cualquier editor, copiarla, versionarla o pasarla a otra herramienta.
Especificación completa: [`docs/data-format.md`](docs/data-format.md).

## Sincronización opcional

Ajustes → Sincronización, o `pocket remote git@github.com:tu-usuario/open-pocket-library.git`.
Usa el Git del sistema y tus credenciales habituales (SSH o gestor de credenciales); Open Pocket
nunca guarda contraseñas. Ante conflictos aborta el merge y te dice qué ficheros chocan. Un
repositorio privado limita el acceso pero **no cifra** los ficheros: [`docs/sync.md`](docs/sync.md).

## Privacidad

Lo que guardas se queda en tu carpeta. Lo único que sale del ordenador es la descarga del artículo
que pides y, si lo configuras, el `git push` a tu repositorio. Detalles:
[`docs/privacy.md`](docs/privacy.md).

## Estructura del repositorio

```text
crates/pocket-core/    biblioteca, extracción, índice, sync, import/export
crates/pocket-server/  API local (axum, loopback, token)
crates/pocket-app/     aplicación de escritorio (eframe/egui)
crates/pocket-cli/     `pocket`: todo lo anterior sin ventana
extension/             WebExtensions MV3 en TypeScript
shared/schemas/        JSON Schema de los formatos
shared/fixtures/       páginas HTML de ejemplo
docs/                  arquitectura, formato, API, sync, privacidad, desarrollo
scripts/               smoke test HTTP, semilla de demo, iconos
```

La especificación original hablaba de `desktop/` y `shared/`; el escritorio son cuatro crates Rust
porque el mismo código sirve a la ventana, a la API y a la CLI
([`docs/architecture.md`](docs/architecture.md)).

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

- La extracción es heurística: algunos sitios (muros de pago, contenido generado por JavaScript,
  aplicaciones web) guardan sólo el enlace. Está declarado en el alcance.
- La extensión se instala en modo desarrollo; no hay publicación en tiendas.
- La interfaz está en español; el código y los formatos, en inglés.
- La ventana no se ha probado a mano en macOS y sólo se compila en CI en Linux y Windows.
- No hay cifrado propio de la biblioteca.

## Licencia

MIT. Ver [`LICENSE`](LICENSE).
