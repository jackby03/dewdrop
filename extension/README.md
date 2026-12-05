# Extensión de Open Pocket

WebExtensions (Manifest V3) en TypeScript sin bundler: `tsc` compila los módulos y
`build.mjs` copia el manifiesto, el HTML, los estilos y los iconos.

```bash
pnpm install
pnpm run typecheck
pnpm build            # Chromium
pnpm build:firefox    # Firefox
pnpm build && pnpm test  # contrato, modelo y empaquetado
```

Salida en `dist/`, lista para **Cargar descomprimida** (Chrome/Edge) o
**Cargar complemento temporal** (Firefox).

Guía completa, permisos y lista de comprobación manual:
[`../docs/extension-dev-mode.md`](../docs/extension-dev-mode.md).

## Qué hace

- Popup de 380 px con **colección** (recientes y búsqueda), **etiquetas** con
  sugerencias, **nota** corta y dos acciones: guardar, o guardar y resaltar la
  selección.
- **Menú contextual** con «Guardar esta página» y «Guardar y resaltar selección».
- Atajos **Alt+Shift+S** (guardar) y **Alt+Shift+H** (guardar y resaltar).
- Estado de conexión con la API local, aviso claro si la app está cerrada y botón
  **Reintentar**.
- Compatibilidad v1: si la app no tiene `/v1/bookmarks`, el guardado cae en
  `/v1/articles`; las colecciones y los resaltados se explican como no disponibles.

## Mapa del código

| Fichero            | Responsabilidad                                                        |
| ------------------ | ---------------------------------------------------------------------- |
| `src/config.ts`    | Ajustes (`chrome.storage.local`), etiquetas, colores y normalización.   |
| `src/api.ts`       | Cliente de la API local v2, errores tipados y caída a `/v1/articles`.   |
| `src/capture.ts`   | Función inyectada en la página (se serializa, sin imports).             |
| `src/background.ts`| Service worker: captura, guardado, menú contextual, atajos y estado.    |
| `src/messages.ts`  | Contrato de mensajes entre popup y service worker.                      |
| `src/model.ts`     | Lógica pura: árbol de colecciones, sugerencias y deduplicación.         |
| `src/storage.ts`   | Colecciones recientes y última colección usada.                         |
| `src/popup.ts`     | Interfaz de guardado (380 px).                                          |
| `src/options.ts`   | Conexión, token, HTML opcional, etiquetas y color por defecto.          |

La extensión sólo habla con `http://127.0.0.1` y `http://localhost`; no hay servidor del proyecto
al que conectarse. Tampoco hay scripts de contenido permanentes: la captura se inyecta en el
momento en que el usuario guarda.
