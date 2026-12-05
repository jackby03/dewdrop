# Extensión de Open Pocket

WebExtensions (Manifest V3) en TypeScript sin bundler: `tsc` compila los módulos y
`build.mjs` copia el manifiesto, el HTML, los estilos y los iconos.

```bash
pnpm install
pnpm run typecheck
pnpm build            # Chromium
pnpm build:firefox    # Firefox
```

Salida en `dist/`, lista para **Cargar descomprimida** (Chrome/Edge) o
**Cargar complemento temporal** (Firefox).

Guía completa, permisos y lista de comprobación manual:
[`../docs/extension-dev-mode.md`](../docs/extension-dev-mode.md).

## Mapa del código

| Fichero         | Responsabilidad                                                        |
| --------------- | ---------------------------------------------------------------------- |
| `src/config.ts` | Ajustes (`chrome.storage.local`), normalización y etiquetas.            |
| `src/api.ts`    | Cliente de la API local, errores tipados y tiempos de espera.           |
| `src/capture.ts`| Función inyectada en la página (se serializa, sin imports).             |
| `src/background.ts` | Service worker: captura, guardado y salud de la API.               |
| `src/popup.ts`  | Interfaz de guardado (360 px).                                          |
| `src/options.ts`| Conexión, token, HTML opcional y etiquetas por defecto.                 |

La extensión sólo habla con `http://127.0.0.1` y `http://localhost`; no hay servidor del proyecto
al que conectarse.
