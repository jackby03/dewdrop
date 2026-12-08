# Equipo open-raindrop

## Objetivo

Convertir este fork de Open Pocket en una copia local open source de Raindrop.io.
La fuente de verdad es [`plan-raindrop-local.md`](plan-raindrop-local.md); cualquier
cambio de alcance se acuerda con el usuario y se refleja allí.

## Roles

| Agente | Dueño de | Escribe en | No hace |
|---|---|---|---|
| Tech Lead raindrop | Arquitectura, modelo v2, roadmap y revisión | `docs/`, ADRs, revisión de diffs | Implementar sin pedido |
| Core y datos raindrop | Modelo, colecciones, highlights, búsqueda, migración, import/export | `crates/dewdrop-core`, `shared/fixtures` | API, UI |
| API y servidor raindrop | API local v2, compatibilidad v1, CLI | `crates/dewdrop-server`, `crates/pocket-cli` | Core, UI |
| UI escritorio raindrop | Layout, vistas, detalle, atajos, drag and drop | `crates/dewdrop-app` | Core, API |
| Extensión raindrop | Popup, content scripts, menú contextual, atajo | `extension/` | Core, API |
| QA raindrop | Pruebas, CI, fixtures y rendimiento | Tests, scripts y workflows de CI | Arreglar producción |

## Flujo por fase

1. El usuario elige el objetivo; el Orquestador lo convierte en un paquete y lo envía al Tech Lead.
2. El Tech Lead define alcance, archivos, dependencias y criterios de aceptación.
3. El Orquestador reparte el trabajo entre los dueños. Cada uno usa su rama o worktree y no
   toca archivos de otro sin acuerdo.
4. Cada entrega incluye rama, archivos, pruebas y riesgos. QA corre la puerta completa y
   reproduce los fallos.
5. El Tech Lead revisa el diff; el usuario aprueba el merge.
6. Se actualizan plan y CHANGELOG, y se cierra la fase.

## Reglas

- Una fase activa a la vez; no se abre la siguiente sin cerrar la anterior.
- Un dueño por archivo. Los cambios compartidos (`Cargo.toml`, `shared/schemas`) los coordina
  el Tech Lead.
- Nada de commits directos a `main`; ramas `fase-N/descripcion`.
- `/v1/articles` y la biblioteca v1 siguen funcionando durante 1.x.
- Las migraciones llevan copia de seguridad y un test sobre una biblioteca v1 real.
- Sin dependencias C, sin telemetría y sin red salvo acción explícita.
- UI en español; código, formatos y esquemas en inglés.
- La biblioteca real del usuario no se toca sin backup.
- Secretos y tokens fuera del repositorio.
- Cada entrega dice cómo se probó y qué no se pudo probar.

## Puertas de calidad

`cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace`, typecheck y build de la extensión, smoke HTTP y fixtures de ida y
vuelta. Rendimiento objetivo: 10 000 marcadores, búsqueda en menos de 100 ms.

## Estado

- Equipo creado el 5 de diciembre de 2026; línea base cerrada.
- Alcance aprobado: **1.0 completo (F0–F8)**.
- **F0 cerrada:** modelo v2, [ADR 0001](adr/0001-formato-v2.md), esquemas de artículo y
  colecciones, y migración documentados.
- **F1 cerrada:** núcleo v2 completo, API v2 y CLI, migración real de 275 marcadores sin pérdidas.
- **F2/F4/F5/F6 entregadas:** UI de escritorio completa, highlights, import/export Raindrop y
  extensión 0.4.0.
- **F7 cerrada en rendimiento:** índice `redb`; 10 000 marcadores en caliente en 202-236 ms y
  búsqueda p95 de 63 ms. Arranque en frío 7,1 s, sin bloquear.
- **Versión:** workspace `0.4.0`; `1.0.0` en F8.
- **Pendiente de F8:** onboarding, docs finales, capturas, backups y release.
- **Pendiente de QA:** prueba manual de la UI y de la extensión en navegadores reales.
- Checkpoint del trabajo v2 en la rama `fase-2/raindrop-v2`; no hay remoto configurado.
