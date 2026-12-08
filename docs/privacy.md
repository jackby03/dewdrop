# Privacidad

Dewdrop es un gestor de marcadores sin cuentas, ni telemetría, ni servidores propios. Esta página describe
exactamente qué se guarda, dónde y qué sale del ordenador.

## Qué se guarda y dónde

| Dato                                                   | Ubicación                                                      |
| ------------------------------------------------------ | -------------------------------------------------------------- |
| Artículos (metadatos + Markdown + HTML opcional)       | La carpeta de la biblioteca que elijas (`Documentos/Dewdrop` por defecto; si existe `Documentos/Open Pocket` de una versión anterior se sigue usando). |
| Notas, etiquetas, estados, favoritos                   | En el `article.json` de cada artículo (dentro de la biblioteca). |
| Dirección de la biblioteca, puerto, token, ajustes de sync y estado de los paneles | Fichero de configuración del sistema (`%APPDATA%\dewdrop\config.json` en Windows, `~/.config/dewdrop/config.json` en Linux). |
| Estado de la última sincronización                     | `.dewdrop/sync-state.json`, dentro de la biblioteca.        |
| Dirección, token y preferencias de la extensión        | `chrome.storage.local` del navegador.                           |
| Marcadores importados                                  | Sólo se **leen** del fichero del navegador; el original no se modifica. |

La configuración **no** se sincroniza y **no** vive en la biblioteca: si compartes tu biblioteca,
no compartes el token.

## Qué sale del ordenador

- **La descarga del artículo**: cuando guardas una URL, la aplicación hace una petición HTTP al
  sitio original con un `User-Agent` identificable
  (`Mozilla/5.0 (compatible; Dewdrop/<versión>; +https://github.com/jackby03/dewdrop)`). El
  sitio ve tu IP, como en cualquier visita.
- **La sincronización Git**: si la configuras, los ficheros de la biblioteca van al repositorio
  que tú elijas (GitHub, GitLab, tu servidor). Ahí se aplican las políticas de ese proveedor.
- **Nada más.** No hay analítica, ni comprobación de actualizaciones, ni «pings» al proyecto.

La extensión **sólo** habla con `http://127.0.0.1` y `http://localhost` (declarado en
`host_permissions`). No puede contactar con ningún otro servidor, ni siquiera con el del
proyecto: no existe tal servidor.

## El token de la API local

- Se genera al primer arranque con 24 bytes aleatorios (48 caracteres hexadecimales).
- Se muestra en **Ajustes → API local**, donde puedes copiarlo o renovarlo.
- Sirve para que una página web abierta en el navegador no pueda leer ni escribir tu biblioteca.
- Se puede rotar en cualquier momento; tendrás que actualizarlo también en la extensión.

La API escucha únicamente en loopback. Dewdrop rechaza cualquier otra dirección al arrancar
(`0.0.0.0`, una IP de red local o un nombre de dominio).

## Qué envía la extensión

| Dato                        | ¿Se envía?                                              |
| --------------------------- | ------------------------------------------------------- |
| URL de la pestaña           | Sí, siempre.                                            |
| Título de la pestaña        | Sí.                                                     |
| Texto seleccionado          | Sí, si hay selección.                                   |
| HTML completo de la página  | Sólo si activas «Enviar también el HTML» en Opciones.   |
| Historial, cookies, pestañas abiertas | No.                                            |

La extensión no funciona en segundo plano: no observa tu navegación. Sólo actúa cuando pulsas el
icono y el botón de guardar.

## Repositorio privado no es cifrado

Si sincronizas con GitHub o GitLab, un repositorio privado limita quién puede leerlo, pero el
proveedor y cualquiera con acceso a la cuenta pueden ver su contenido en claro. Dewdrop no
cifra la biblioteca. Si necesitas cifrado, usa `git-crypt`, una unidad cifrada o tu propio
servidor.

## Borrar todo

1. **Un artículo**: menú **Más → Eliminar artículo** (borra su carpeta).
2. **La biblioteca**: borra la carpeta completa. Los ficheros son autocontenidos; no hay nada más
   que borrar.
3. **La configuración y el token**: borra `config.json` (ver tabla anterior). Se generará uno
   nuevo al volver a abrir.
4. **La extensión**: quítala desde el navegador; con ella desaparecen sus ajustes.
5. **El repositorio remoto**: bórralo (o el historial) desde tu proveedor.

## Datos que no se recogen

- No hay identificadores de usuario ni de dispositivo.
- No hay «learn more» ni enlaces con seguimiento en la interfaz.
- No se envían errores a ningún servicio; los errores se escriben en el log local
  (`RUST_LOG=info`, por defecto en la consola) y en la propia interfaz.

## Menores y contenido sensible

El programa no requiere cuenta y no captura nada por sí solo, pero guarda lo que le pides. Si
guardas contenido sensible, ten en cuenta que la copia queda en claro en tu disco y, si activas
la sincronización, en tu repositorio.
