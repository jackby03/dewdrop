# Contribuir a Open Pocket

Gracias por querer ayudar. Este proyecto es pequeño y prefiere cambios claros y revisables a
parches enormes.

## Antes de empezar

- Lee [`docs/architecture.md`](docs/architecture.md) y [`docs/data-format.md`](docs/data-format.md):
  explican las dos reglas que no se negocian — los ficheros son la fuente de verdad y los datos
  deben poder exportarse.
- Para cambios grandes (nuevo formato, sincronización, publicación de la extensión), abre antes una
  incidencia para acordar el enfoque.
- Para errores, incluye sistema operativo, versión de Open Pocket, pasos para reproducirlo y qué
  esperabas que pasara.

## Entorno

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cd extension && pnpm install && pnpm run typecheck && pnpm test && pnpm run build
pwsh -NoProfile -File scripts/smoke-api.ps1
```

Las instrucciones detalladas están en [`docs/development.md`](docs/development.md).

## Lista de comprobación de un pull request

- [ ] `cargo fmt --all` aplicado.
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` limpio.
- [ ] `cargo test --workspace` en verde (y pruebas nuevas para lo que cambie).
- [ ] Si toca el formato de datos: esquema en `shared/schemas/` y `docs/data-format.md` actualizados.
- [ ] Si toca la API: `docs/api.md` y una prueba de integración.
- [ ] Si toca la extensión: `pnpm run typecheck`, `pnpm test` y `pnpm run build` en verde.
- [ ] Si cambia la compatibilidad: actualiza `docs/compatibility.md` con lo que hayas probado de
  verdad.

## Estilo

- Código, tipos y comentarios técnicos en inglés; interfaz, mensajes de usuario, documentación y
  mensajes de commit en español.
- Sin `unwrap()` en código de producción (fuera de selectores CSS constantes). Los errores llevan
  contexto y un `code()` estable.
- Toda escritura de ficheros pasa por `fsutil::write_atomic`.
- Los artículos no dependen de la base de datos ni del índice: si añades algo derivado, debe poder
  reconstruirse.

## Commits

Mensajes en imperativo y con alcance, por ejemplo:

```text
core: conservar campos desconocidos al reescribir article.json
app: arreglar el foco del buscador al abrir la ventana
ext: enviar el HTML sólo cuando el usuario lo activa
docs: documentar el conflicto de library.json
```

## Licencia de las contribuciones

Al enviar un pull request aceptas que tu contribución se distribuya bajo la licencia MIT del
proyecto, y confirmas que tienes derecho a hacerlo.
