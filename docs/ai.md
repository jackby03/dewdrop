# Asistente de IA

Open Pocket no incluye un modelo ni envía nada a ningún servicio propio. El asistente es opcional:
tú eliges el proveedor, pegas tu clave y decides qué propuesta aplicar.

El caso de uso es concreto: **ordenar marcadores en carpetas y etiquetas**, y detectar enlaces
repetidos. No es un chat ni un lector.

## Proveedores

| Proveedor | Dirección base | Clave |
| --------- | -------------- | ----- |
| **OpenCode Go** (por defecto) | `https://opencode.ai/inference/go/v1` | Clave de OpenCode con suscripción Go ([docs](https://opencode.ai/docs/console/go/)) |
| OpenAI compatible | la que uses | Cualquier servidor con `/chat/completions` y `/models` (OpenRouter, un llama.cpp local…) |

Con OpenCode Go, el catálogo de modelos se consulta en
`https://opencode.ai/inference/go/v1/models` y la conversación en
`/chat/completions` ([referencia](https://dev.opencode.ai/docs/console/api/models)). Los modelos
de texto funcionan con el protocolo de OpenAI aunque el servicio traduzca a otros.

## Configurarlo

En la app: **Ajustes → Asistente IA**.

1. Activa el asistente.
2. Elige el proveedor (OpenCode Go o compatible).
3. Pega la clave de API.
4. Pulsa **Listar modelos** y elige uno (o escribe su identificador).
5. **Guardar ajustes** y después **Probar el modelo**.

Desde la terminal:

```bash
pocket ai config --enable --key "oc_..." --model deepseek-v4-flash
pocket ai models                     # catálogo del proveedor
pocket ai config                     # estado (la clave se muestra enmascarada)
```

La clave se guarda en el fichero de configuración del sistema (fuera de la biblioteca, con permisos
de usuario). No se escribe en los artículos, no se sincroniza con Git y no aparece en los logs.

## Organizar

En la app: botón **IA** de la barra superior.

1. Elige el alcance: **toda la biblioteca** o **solo los marcadores sin carpeta**.
2. Ajusta cuántos marcadores enviar por petición (5–200).
3. Pulsa **Analizar**: el modelo devuelve una propuesta con carpetas, etiquetas y posibles
   duplicados.
4. Revisa la lista y pulsa **Aplicar N cambios**, o descarta.

Nada se escribe hasta que pulsas Aplicar, y los duplicados **nunca** se borran solos: se listan
para que los revises en **Salud**.

```bash
pocket ai organize                        # propuesta, sin tocar nada
pocket ai organize --unorganised          # sólo los que no tienen carpeta
pocket ai organize --limit 80
pocket ai organize --apply                # aplica la propuesta (para scripts)
pocket ai organize --json                 # plan completo en JSON
```

## Qué se envía

Sólo lo mínimo para agrupar: `id`, `título`, `URL`, `dominio`, `carpeta` y `etiquetas` de cada
marcador seleccionado. **No** se envían notas, ni el texto de las páginas, ni la clave de la API va
a ningún otro sitio que el proveedor que elijas.

El prompt pide un JSON estricto:

```json
{
  "summary": "una frase",
  "changes": [{ "id": "20261204T120000Z-abcdef", "folder": "Desarrollo/Rust", "tags": ["rust"] }],
  "duplicates": [{ "ids": ["id1", "id2"], "reason": "misma página" }]
}
```

Open Pocket valida la respuesta: ignora ids desconocidos, normaliza rutas (sin `..`, máximo tres
niveles) y etiquetas, y descarta grupos de duplicados con menos de dos enlaces. Una respuesta rota
se muestra como error y no modifica nada.

## Coste y límites

- Cada análisis consume tokens en **tu** cuenta del proveedor.
- Se envía como máximo `ai.maxItems` marcadores por petición (40 por defecto).
- Los modelos pequeños pueden proponer carpetas poco consistentes: revisa antes de aplicar.
- Sin conexión no funciona; el resto de la app sí.

## Alternativas sin clave

Las carpetas también se pueden crear a mano (campo **Carpeta** en el detalle o
`pocket folder <id> "Trabajo/Clientes"`), y los marcadores importados de un navegador ya llegan con
la jerarquía de carpetas del navegador convertida en etiquetas.
