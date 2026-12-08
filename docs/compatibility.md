# Compatibilidad

Matriz de un gestor de marcadores local-first. Este documento dice **qué se ha probado de verdad**. «No probado» no significa «no funciona»:
significa que nadie lo ha verificado en este repositorio y que no debe anunciarse como soportado.

Última actualización: 2026-12-05 (extensión 0.4.0).

## Sistemas operativos

| Sistema                     | Aplicación de escritorio | API local | Notas |
| --------------------------- | ------------------------ | --------- | ----- |
| Windows 11 (build 26300)    | ✅ probado                | ✅        | Compilación, 200 pruebas de `dewdrop-core`, 25 de API (incluida la prueba HTTP real), capturas de la interfaz y **importación real de perfiles de Chrome (126 marcadores) y Brave (121)**. |
| Windows 10 (21H2 o superior)| ⏳ esperado               | ⏳        | Mismo código y WebView no interviene (egui dibuja con glow/OpenGL). Sin verificar. |
| Linux (Ubuntu 24.04)        | ⏳ esperado               | ✅        | La CI compila y ejecuta las pruebas en `ubuntu-latest`; la ventana no se ha probado a mano. Requiere OpenSSL del sistema. |
| macOS (13+)                 | ⏳ esperado               | ⏳        | Sin probar. La CI no incluye macOS. |

Requisitos: Rust 1.92 o superior para compilar, Git 2.20 o superior para sincronizar (opcional),
OpenGL 3.3 o superior para la ventana (cualquier equipo de la última década).

## Navegadores

| Navegador        | Versión mínima | Estado                                                        |
| ---------------- | -------------- | ------------------------------------------------------------- |
| Chrome           | 114            | 🟡 cargado en Chrome 146 headless (popup y API simulada); falta prueba manual con la app |
| Microsoft Edge   | 114            | 🟡 mismo motor que Chrome; carga real pendiente                |
| Brave / Vivaldi  | basados en Chromium 114+ | 🟡 mismo manifiesto, sin probar                     |
| Firefox          | 121            | 🟡 manifiesto alternativo incluido (`manifest.firefox.json`), sin probar |
| Safari           | —              | ⛔ no soportado en el MVP (requiere otro empaquetado y permisos) |

Leyenda: ✅ probado · 🟡 parcialmente verificado o pendiente de prueba manual · ⏳ esperado · ⛔ no soportado.

Qué significa «contrato verificado»: las peticiones exactas que hace la extensión (incluido el
`Origin: chrome-extension://…` y el preflight de red privada) se prueban contra una API real en
`crates/dewdrop-server/tests/http_smoke.rs`. Lo que falta es completar la lista de comprobación de
[`extension-dev-mode.md`](extension-dev-mode.md#lista-de-comprobación-manual) en cada navegador con
la app real.

En la revisión de la extensión 0.4.0 (5 dic 2026) se añadieron 35 pruebas automáticas de contrato,
modelo y empaquetado, y se ejecutó una prueba end-to-end del popup en Chrome 146 headless mediante
CDP: la extensión se cargó sin excepciones, leyó colecciones, etiquetas y la selección de una página
local, guardó con colección/etiquetas/nota, creó un highlight y reutilizó `PATCH` al guardar de nuevo
contra una API simulada. La app real y la lista manual en Chrome, Edge, Brave y Firefox siguen
pendientes.

## Cómo actualizar esta tabla

1. Completa la lista de comprobación manual en el navegador y sistema que corresponda.
2. Cambia el estado y añade la fecha y la versión probada.
3. Si algo falla, ábrelo como incidencia en lugar de marcar el navegador como compatible.
