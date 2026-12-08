# ADR 0002: índice persistente para arranque y búsqueda a 10 000 marcadores

- **Estado:** aceptado
- **Fecha:** 5 de diciembre de 2026
- **Decisores:** Tech Lead, a partir de la medición de QA
- **Ámbito:** `dewdrop-core` (índice), presupuesto de rendimiento de F7

## Contexto

QA midió el arranque con 10 000 marcadores: **7,39 s** frente al presupuesto de **1,5 s**. El
desglose es un escaneo de metadatos de 2,8 s y una lectura completa de `content.md` de 5,3 s. La
búsqueda cumple por poco (p95 82 ms, peor caso 110 ms), pero el margen es mínimo.

El índice actual es una caché en memoria que se reconstruye al arrancar. `fingerprint()` recorre
todos los `article.json` y después `read_all()` vuelve a recorrerlos y lee todo el contenido: el
trabajo se duplica y ningún arranque se ahorra la lectura completa. A 275 marcadores es
imperceptible; a 10 000 no cumple el objetivo de F7.

## Decisión

Añadir un **índice persistente en `.dewdrop/index.redb`** (redb es Rust puro, sin C), tratado
siempre como caché derivada:

1. **Carga en caliente primero.** Al abrir la biblioteca se carga el snapshot de `index.redb` y la
   interfaz puede listar y buscar de inmediato. No se espera a ningún escaneo para mostrar la
   ventana.
2. **Reconciliación en segundo plano.** Un único recorrido de `articles/*/article.json` compara
   `(mtime, tamaño)` con lo guardado; sólo lee `content.md` de los artículos nuevos o cambiados y
   elimina del índice los ids que ya no existen. No hay segundo escaneo ni lectura masiva.
3. **Construcción en frío sin bloquear.** Si no hay caché, versión distinta o corrupción, se
   reconstruye con progreso y la búsqueda va devolviendo lo indexado; la ventana nunca se congela.
4. **Clave y contenido.** Tabla `docs`: `id` → documento indexado (texto aplanado, cuerpo,
   etiquetas, notas, descripción, colección, flags y fechas) más `articleMtime`, `articleSize`,
   `contentMtime`, `contentSize` y `contentHash`. Tabla `meta`: versión del formato de caché y
   huella de la biblioteca. La ruta de la biblioteca no se guarda como identidad: cada biblioteca
   tiene su propio `.dewdrop/`.
5. **Invalidación.** Cualquier escritura del `Service` actualiza o elimina la entrada; un cambio
   externo se detecta por `(mtime, tamaño)` en la reconciliación. Un `content.md` cambiado sin
   cambiar `article.json` se detecta por su propio `(mtime, tamaño)`.
6. **Recuperación.** Si `index.redb` no abre, está corrupto o su versión no coincide, se borra y se
   reconstruye. Ajustes → Reconstruir índice fuerza el borrado. La caché nunca se sincroniza ni se
   exporta.

## Presupuesto

| Escenario | Objetivo |
| --- | --- |
| Arranque en caliente con 10 000 marcadores | < 1,5 s hasta ventana usable |
| Arranque en frío | Sin bloquear; progreso visible; puede superar 1,5 s |
| Búsqueda con 10 000 marcadores | p95 < 100 ms; peor caso < 150 ms |
| Memoria del índice | < 150 MB con 10 000 marcadores y contenido medio |

La puerta de QA (`cargo test -p dewdrop-core --release --test performance -- --ignored`) debe medir
caliente y frío por separado; el presupuesto de 1,5 s aplica al caliente.

## Consecuencias

- Nueva dependencia `redb` (Rust puro) en `dewdrop-core`; no rompe la restricción de no-C.
- El formato de `index.redb` se versiona aparte del formato de biblioteca; no afecta a
  `article.json` ni a `collections.json`.
- El arranque deja de ser “reconstruir todo” y pasa a “cargar y reconciliar”; hay que probar
  caché ausente, obsoleta, corrupta, biblioteca movida y artículos borrados a mano.
- La primera apertura tras una actualización puede tardar más (construcción en frío); se avisa en
  la interfaz y no se bloquea.
- F7 no se cierra hasta que la puerta de rendimiento esté en verde en caliente.

## Alternativas descartadas

- **Sólo paralelizar el escaneo:** reduce el muro de 7,4 s, pero sigue leyendo todo el contenido en
  cada arranque; no hay margen para 50 000.
- **Carga perezosa del contenido:** la búsqueda por cuerpo quedaría incompleta hasta abrir cada
  marcador; contradice la búsqueda instantánea.
- **Ficheros de caché por artículo:** decenas de miles de ficheros y escrituras; redb da una sola
  base con transacciones.
- **SQLite/FTS5:** dependencia en C, prohibida por el proyecto.
- **Guardar el índice en `library.json`:** mezcla datos derivados con la fuente de verdad y crece
  sin límite.

## Referencias

- Medición de QA: 7,39 s de arranque, scan 2,8 s + lectura 5,3 s; p95 82 ms, peor caso 110 ms.
- [`docs/architecture.md`](../architecture.md) — índice y caché.
- [`docs/plan-raindrop-local.md`](../plan-raindrop-local.md) — F7 y presupuesto.
