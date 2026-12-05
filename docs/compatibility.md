# Compatibilidad

Matriz de un gestor de marcadores local-first. Este documento dice **qué se ha probado de verdad**. «No probado» no significa «no funciona»:
significa que nadie lo ha verificado en este repositorio y que no debe anunciarse como soportado.

Última actualización: 2026-12-04 (versión 0.1.0).

## Sistemas operativos

| Sistema                     | Aplicación de escritorio | CLI | API local | Notas |
| --------------------------- | ------------------------ | --- | --------- | ----- |
| Windows 11 (build 26300)    | ✅ probado                | ✅  | ✅        | Compilación, 118 pruebas de `pocket-core`, 15 de API, smoke HTTP, capturas de la interfaz y **importación real de perfiles de Chrome (126 marcadores) y Brave (121)**. |
| Windows 10 (21H2 o superior)| ⏳ esperado               | ⏳  | ⏳        | Mismo código y WebView no interviene (egui dibuja con glow/OpenGL). Sin verificar. |
| Linux (Ubuntu 24.04)        | ⏳ esperado               | ✅  | ✅        | La CI compila y ejecuta las pruebas en `ubuntu-latest`; la ventana no se ha probado a mano. Requiere OpenSSL del sistema. |
| macOS (13+)                 | ⏳ esperado               | ⏳  | ⏳        | Sin probar. La CI no incluye macOS. |

Requisitos: Rust 1.92 o superior para compilar, Git 2.20 o superior para sincronizar (opcional),
OpenGL 3.3 o superior para la ventana (cualquier equipo de la última década).

## Navegadores

| Navegador        | Versión mínima | Estado                                                        |
| ---------------- | -------------- | ------------------------------------------------------------- |
| Chrome           | 114            | 🟡 contrato verificado, carga real pendiente                   |
| Microsoft Edge   | 114            | 🟡 mismo motor que Chrome; carga real pendiente                |
| Brave / Vivaldi  | basados en Chromium 114+ | 🟡 mismo manifiesto, sin probar                     |
| Firefox          | 121            | 🟡 manifiesto alternativo incluido (`manifest.firefox.json`), sin probar |
| Safari           | —              | ⛔ no soportado en el MVP (requiere otro empaquetado y permisos) |

Leyenda: ✅ probado · 🟡 parcialmente verificado o pendiente de prueba manual · ⏳ esperado · ⛔ no soportado.

Qué significa «contrato verificado»: las peticiones exactas que hace la extensión (incluido el
`Origin: chrome-extension://…` y el preflight de red privada) se prueban contra una API real con
`scripts/smoke-api.ps1`. Lo que falta es cargar la extensión en un navegador y completar la lista
de comprobación de [`extension-dev-mode.md`](extension-dev-mode.md#lista-de-comprobación-manual).

## Cómo actualizar esta tabla

1. Completa la lista de comprobación manual en el navegador y sistema que corresponda.
2. Cambia el estado y añade la fecha y la versión probada.
3. Si algo falla, ábrelo como incidencia en lugar de marcar el navegador como compatible.
