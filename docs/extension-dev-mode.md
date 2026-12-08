# Instalar la extensión en modo desarrollo

La extensión guarda el enlace de la pestaña actual en tu biblioteca de marcadores, con colección,
etiquetas y nota, y permite resaltar la selección. Se distribuye **con el código fuente**: no se
publica en tiendas y se carga desde `extension/dist` en el modo de desarrollo del navegador.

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
  messages.js  model.js  storage.js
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

1. Abre Dewdrop (`cargo run -p dewdrop-app` o el binario compilado).
2. Ve a **Ajustes → API local** y comprueba que está activada.
3. Copia la **dirección** (`http://127.0.0.1:47821`) y el **token**.
4. En la extensión: clic derecho → **Opciones** (o el enlace *Ajustes de la extensión* del popup).
5. Pega la dirección y el token y pulsa **Probar conexión**. Debe responder
   «Conectado con Dewdrop X.Y.Z: N artículos» y, en versiones con API v2, el número de
   colecciones.

Si el puerto está ocupado, la aplicación lo avisa en la barra inferior y en Ajustes; cambia el
puerto y reinicia la API desde Ajustes → API local.

## 4. Usar

### Guardar con colección, etiquetas y nota

1. Abre la página que quieras guardar.
2. Pulsa el icono de Dewdrop (o **Alt+Shift+S**).
3. Elige la **colección** en el desplegable (las recientes aparecen primero y hay búsqueda). Si no
   eliges ninguna, un marcador nuevo se guarda en **Sin clasificar** y uno que ya existía conserva
   la colección que tenía; el popup muestra esa colección al abrirse.
4. Escribe etiquetas separadas por comas; debajo aparecen sugerencias de las que ya usas. Añade una
   **nota** corta si quieres.
5. Pulsa **Guardar en mi biblioteca**. El marcador aparece en la ventana de Dewdrop en unos
   segundos (la app refresca sola).

Si la página ya estaba guardada, la extensión actualiza título, etiquetas, nota y colección con
`PATCH`: no reescribe el contenido ni crea un duplicado.

### Resaltar una selección

1. Selecciona texto en la página.
2. Abre el popup: verás la selección y una fila de colores. Elige el color y pulsa
   **Guardar y resaltar selección** (o usa **Alt+Shift+H**).
3. Si el marcador no existía, se crea; el resaltado queda asociado a él. Repetir la misma selección
   no crea un highlight duplicado.

### Menú contextual

Clic derecho en la página → **Dewdrop**:

- **Guardar esta página**: los marcadores nuevos van a **Sin clasificar** y los que ya existían
  conservan su colección. Se aplican las etiquetas por defecto.
- **Guardar y resaltar selección**: sólo aparece al seleccionar texto.
- **Abrir ajustes**.

El servicio en segundo plano muestra un aviso en la propia página y un check en el icono; si la
página no admite inyección (por ejemplo `chrome://`), queda el check o el signo de error en el
icono.

## Permisos y por qué

| Permiso         | Uso                                                                    |
| --------------- | ---------------------------------------------------------------------- |
| `activeTab`     | Leer la pestaña actual **sólo** cuando pulsas el icono, un atajo o el menú contextual. |
| `scripting`     | Inyectar la función que lee título, selección y (opcional) el HTML, y el aviso de guardado. |
| `storage`       | Guardar la dirección, el token, tus preferencias y las colecciones recientes. |
| `contextMenus` / `menus` | Añadir las acciones «Guardar esta página» y «Guardar y resaltar selección» al menú contextual (Chromium usa `contextMenus`; Firefox, `menus`). |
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

`pnpm build && pnpm test` ejecuta las pruebas de contrato con un `fetch` simulado: rutas,
cabeceras, cuerpo de guardado, caída a `/v1/articles`, resaltados y error 401. También comprueba el
manifiesto y la estructura del popup.

La prueba `crates/dewdrop-server/tests/http_smoke.rs` reproduce las peticiones de la extensión (con
`Origin: chrome-extension://…`, preflight incluido) contra una API real. Es la forma rápida de
comprobar que el backend sigue aceptando lo que envía la extensión.

## Lista de comprobación manual

Antes de dar por buena una versión, en cada navegador que quieras declarar compatible:

- [ ] La extensión se carga sin errores en la página de extensiones.
- [ ] «Probar conexión» responde con la versión, el número de artículos y el de colecciones.
- [ ] El popup muestra las colecciones y las recientes después de guardar.
- [ ] La búsqueda de colecciones filtra por ruta anidada.
- [ ] Las etiquetas sugeridas se añaden al pulsarlas y no se duplican.
- [ ] Guardar con colección, etiquetas y nota termina en «Guardado en tu biblioteca».
- [ ] Guardar de nuevo sin tocar la colección no mueve un marcador existente de su colección.
- [ ] El marcador aparece en la ventana de la app sin reiniciarla, en la colección elegida.
- [ ] Guardar y resaltar crea un highlight visible en el detalle del marcador.
- [ ] Repetir el mismo resaltado no crea un duplicado.
- [ ] El menú contextual guarda la página y resalta la selección.
- [ ] Alt+Shift+S guarda y Alt+Shift+H resalta la selección.
- [ ] Guardar la misma página dos veces no duplica el marcador.
- [ ] Guardar con la aplicación cerrada muestra un error comprensible («No se pudo conectar»).
- [ ] Con un token incorrecto el error dice que el token no es válido.
- [ ] Una página `chrome://settings` muestra un error y no rompe la extensión.
- [ ] Con «Enviar también el HTML» activo, una página que requiere sesión se guarda con contenido.
- [ ] Contra una app v1 (sin `/v1/bookmarks`), guardar sigue funcionando y el popup avisa de que no
      hay colecciones ni resaltados.

Los resultados de estas pruebas se anotan en [`compatibility.md`](compatibility.md).
