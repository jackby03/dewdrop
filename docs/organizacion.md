# Organización automática

Open Pocket incluye un organizador **determinista**: no usa IA ni red, y sus reglas son
explicables. Sirve para pasar de una montaña de marcadores (o de carpetas heredadas del navegador)
a una taxonomía estable.

## Qué hace

1. **Convierte carpetas heredadas** en una jerarquía común: `hacking` y `hacks` → `Seguridad/Hacking`,
   `programacion` y `dev` → `Desarrollo/Programación`, `qatu` → `Proyectos/Qatu`, etc.
2. **Reclasifica** los marcadores que están en carpetas genéricas (`common`, `hidden`, `Otros`) o sin
   carpeta usando el dominio y, si no hay coincidencia, palabras del título.
3. **Separa los bloques grandes**: dentro de seguridad distingue `Plataformas` (HackTheBox,
   TryHackMe…), `Herramientas` (PortSwigger, HackTricks, GTFOBins…), `Certificaciones`
   (CompTIA, EC-Council…) y `CTF`.
4. **Detecta duplicados exactos** comparando la URL normalizada: sin `www.`, sin esquema, sin
   fragmento, sin parámetros de seguimiento (`utm_*`, `fbclid`, `gclid`, `pli`…), sin barra final y
   con los parámetros restantes ordenados.
5. Deja intactas las carpetas propias que no reconoce: si tienes una carpeta con un nombre que no
   está en las reglas, se conserva.

## Cómo se usa

En la app: **Salud → Organizar automáticamente (N)**. Muestra cuántos cambios propone; al pulsar se
aplican. Los duplicados se eliminan aparte, grupo a grupo, o con `--dedupe` desde la terminal.

```bash
pocket organize                  # propuesta: carpetas y duplicados
pocket organize --json           # plan completo en JSON
pocket organize --apply          # mueve carpetas
pocket organize --apply --dedupe # además borra los duplicados exactos
```

`pocket organize` es idempotente: si ya está todo aplicado, informa de **0 cambios**.

## Antes de aplicar

El organizador **mueve** carpetas y, con `--dedupe`, **borra** marcadores. Haz una copia:

```bash
pocket export antes.json          # copia lógica (JSON)
# o copia la carpeta entera de la biblioteca
```

## Qué no toca

- No borra duplicados “parecidos” (mismo título en distinta URL): sólo los que normalizan a la misma
  URL. Los parecidos se revisan a mano en *Salud*.
- No modifica etiquetas, notas ni favoritos.
- No descarga ni comprueba que el enlace siga vivo.
