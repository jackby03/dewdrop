# Instalar la extensión en modo desarrollo

La extensión guarda el enlace de la pestaña actual en tu biblioteca de marcadores. Se distribuye **con el código fuente**: no se publica en tiendas y se carga desde
`extension/dist` en el modo de desarrollo del navegador.

## 1. Compilar la extensión

Requisitos: Node.js 20 o superior y pnpm (o npm).

```bash
cd extension
pnpm install
pnpm build            # Chromium: Chrome, Edge, Brave, Vivaldi, Opera
# pnpm build:firefox  # manifest para Firefox
```

El resultado queda en `extension/dist/`:

```text
dist/
  manifest.json
  background.js
  popup.html  popup.js
  options.html  options.js
  api.js  capture.js  config.js
  styles.css
  icons/icon16.png … icon128.png
```

## 2. Cargarla en el navegador

### Chrome, Edge, Brave, Vivaldi

1. Abre `chrome://extensions` (o `edge://extensions`).
2. Activa **Modo de desarrollador**.
3. **Cargar descomprimida** → selecciona `extension/dist`.
4. Fija el icono en la barra si quieres tenerlo a mano.

### Firefox

1. `pnpm build:firefox` (usa `manifest.firefox.json`).
2. Abre `about:debugging#/runtime/this-firefox`.
3. **Cargar complemento temporal** → elige `extension/dist/manifest.json`.

Las extensiones temporales de Firefox desaparecen al cerrar el navegador: hay que volver a
cargarlas. Es lo esperado en modo desarrollo y no requiere firma.

## 3. Conectar con la aplicación

1. Abre Open Pocket (`cargo run -p pocket-app` o el binario compilado).
2. Ve a **Ajustes → API local** y comprueba que está activada.
3. Copia la **dirección** (`http://127.0.0.1:47821`) y el **token**.
4. En la extensión: clic derecho → **Opciones** (o el enlace *Ajustes de la extensión* del popup).
5. Pega la dirección y el token y pulsa **Probar conexión**. Debe responder
   «Conectado con Open Pocket 0.1.0: N artículos».

Si el puerto está ocupado, la aplicación lo avisa en la barra inferior y en Ajustes; cambia el
puerto y reinicia la API desde Ajustes → API local.

## 4. Usar

1. Abre la página que quieras guardar.
2. Pulsa el icono de Open Pocket.
3. Escribe etiquetas (o déjalo vacío) y pulsa **Guardar en mi biblioteca**.
4. El marcador aparece en la ventana de Open Pocket en unos segundos (la app refresca sola). Doble
   clic en la lista lo abre en el navegador.

## Permisos y por qué

| Permiso         | Uso                                                                    |
| --------------- | ---------------------------------------------------------------------- |
| `activeTab`     | Leer la pestaña actual **sólo** cuando pulsas el icono y Guardar.       |
| `scripting`     | Inyectar la función que lee título, selección y (opcional) el HTML.     |
| `storage`       | Guardar la dirección, el token y tus preferencias en este navegador.    |
| `host_permissions` `http://127.0.0.1/*`, `http://localhost/*` | Hablar con la aplicación local. |

No hay scripts de contenido permanentes, ni permisos sobre sitios web, ni analítica, ni
peticiones a servidores del proyecto.

## Qué no puede hacer

- Guardar páginas internas del navegador (`chrome://`, `about:`, `edge://`, la tienda de
  extensiones): el navegador prohíbe inyectar código ahí. El popup mostrará un error claro.
- Guardar PDFs o vídeos: el HTML no es legible; se guarda el enlace si la página lo permite.
- Saltarse muros de pago, inicios de sesión o restricciones del sitio. Está fuera del alcance del
  proyecto.
- Extraer el artículo por sí misma: eso lo hace la aplicación de escritorio, que es la que
  descarga y convierte. La extensión sólo envía la URL (y opcionalmente el HTML ya cargado).

## Actualizar tras un cambio

```bash
cd extension
pnpm build
```

Y en `chrome://extensions`, pulsa el botón de recargar de la tarjeta de la extensión. En Firefox,
vuelve a cargar el complemento temporal.

## Probar el contrato sin navegador

El script `scripts/smoke-api.ps1` reproduce exactamente las peticiones de la extensión (con
`Origin: chrome-extension://…`, preflight incluido) contra una API real. Es la forma rápida de
comprobar que el backend sigue aceptando lo que envía la extensión.

## Lista de comprobación manual

Antes de dar por buena una versión, en cada navegador que quieras declarar compatible:

- [ ] La extensión se carga sin errores en la página de extensiones.
- [ ] «Probar conexión» responde con la versión y el número de artículos.
- [ ] Guardar una página termina en «Guardado en tu biblioteca».
- [ ] El marcador aparece en la ventana de la app sin reiniciarla.
- [ ] Doble clic en la lista abre la página en el navegador.
- [ ] Guardar la misma página dos veces no duplica el marcador.
- [ ] Guardar con la aplicación cerrada muestra un error comprensible («No se pudo conectar»).
- [ ] Con un token incorrecto el error dice que el token no es válido.
- [ ] Una página `chrome://settings` muestra un error y no rompe la extensión.
- [ ] Con «Enviar también el HTML» activo, una página que requiere sesión se guarda con contenido.

Los resultados de estas pruebas se anotan en [`compatibility.md`](compatibility.md).
