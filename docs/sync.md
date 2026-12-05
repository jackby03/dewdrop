# Sincronización con GitHub y GitLab

Sincroniza tu biblioteca de **marcadores** con un repositorio Git. La sincronización es **opcional** y usa un repositorio Git que elige el usuario. Open Pocket no
aloja nada ni guarda credenciales: se apoya en el Git del sistema, con el gestor de credenciales o
la clave SSH que ya uses.

> Un repositorio **privado** limita quién puede acceder, pero **no cifra** los ficheros. Si el
> contenido es sensible, usa un repositorio privado y cifra la carpeta tú mismo (por ejemplo con
> `git-crypt` o un volumen cifrado); Open Pocket no lo hace por ti.

## Requisitos

- Git 2.20 o superior en el `PATH`.
- Un repositorio vacío o existente, propio, con permiso de escritura.
- Credenciales configuradas **fuera** de Open Pocket:
  - HTTPS: Git Credential Manager (Windows/macOS) o `git config credential.helper`.
  - SSH: `ssh-agent` con la clave añadida y el remoto en formato `git@github.com:usuario/repo.git`.

Open Pocket rechaza las URL con usuario o contraseña embebidos (`https://user:token@…`) para que
el secreto no acabe en `config.json` ni en la biblioteca.

## Configurar

Desde la aplicación: **Ajustes → Sincronización** (proveedor, remoto, rama, automatismo) o desde
la terminal:

```bash
pocket remote git@github.com:tu-usuario/open-pocket-library.git
pocket sync --status
pocket sync
```

También puedes sincronizar con un repositorio local o de red (`D:\respaldo\biblioteca.git`): las
rutas relativas se convierten a absolutas al guardarlas.

## Qué se sincroniza

| Ruta                                  | ¿Se sincroniza?                                   |
| ------------------------------------- | ------------------------------------------------- |
| `articles/<id>/article.json`          | Sí                                                |
| `articles/<id>/content.md`            | Sí                                                |
| `articles/<id>/original.html`         | Sólo si `sync.includeOriginalHtml` está activo    |
| `library.json`, `.gitignore`          | Sí                                                |
| `.open-pocket/`                       | No (estado local)                                 |
| Artículos con `syncExcluded: true`    | No                                                |

`.gitignore` contiene un bloque delimitado por `# open-pocket-sync` que Open Pocket reescribe en
cada sincronización; tus propias líneas se conservan. Los ficheros que dejan de estar incluidos se
desmarcan con `git rm --cached` (siguen en disco).

## Qué hace una sincronización

1. **Prepara el repositorio** si no existe: `git init`, rama configurada, `core.autocrlf=false` y
   `commit.gpgsign=false` (para que un sistema con firma obligatoria no rompa el flujo).
2. **Escribe las reglas de exclusión** y desmarca lo excluido.
3. **Confirma** los cambios locales con un mensaje como
   `Open Pocket: 3 archivo(s) actualizados (2026-12-04T12:00:00Z)`.
4. **Descarga** (`git fetch --prune origin`). Si falla, se considera que no hay conexión: el
   commit local queda pendiente y se reintenta más tarde. No se pierde nada.
5. **Integra** los cambios remotos con `git merge --allow-unrelated-histories` (necesario la
   primera vez que un repositorio y una biblioteca no comparten historia).
6. **Sube** con `git push --set-upstream origin HEAD:<rama>`. **Nunca** usa `--force`.

## Conflictos

Si el merge produce conflictos:

- se ejecuta `git merge --abort`, así que la copia local **no** se modifica;
- la operación devuelve la lista de ficheros en conflicto y un mensaje explícito;
- la interfaz lo muestra en Ajustes → Sincronización y en la barra inferior;
- la CLI sale con error y lista los ficheros.

Resolución manual:

```bash
cd "mi biblioteca"
git status                 # ficheros en conflicto
# resuelve a mano, normalmente elige una versión de article.json
git add .
git commit -m "Resolver conflicto de notas"
pocket sync
```

La causa habitual es que dos dispositivos editen el **mismo** `article.json` (notas, etiquetas o
estado). Editar artículos distintos no genera conflictos: cada artículo es una carpeta con nombre
único.

## Excluir artículos

- **Por artículo**: en el lector, menú **Más → Excluir de la sincronización** (campo
  `syncExcluded`). Desaparece del repositorio en la siguiente sincronización y sigue en tu disco.
- **HTML original**: Ajustes → Sincronización → *Incluir el HTML original*. Desactivado por
  defecto.
- **Todo**: Ajustes → Sincronización → borra el remoto (`pocket remote --clear`). La biblioteca
  local no se toca.

## Sincronización automática

Desactivada por defecto. Si la activas, la aplicación intenta sincronizar cada
`intervalMinutes` (30 por defecto) mientras está abierta y hay un remoto configurado. Nunca se
activa sola y nunca se ejecuta sin remoto.

## Primera sincronización con un repositorio que ya tiene contenido

Dos opciones:

1. **Recomendada:** clona el repositorio como biblioteca y apunta Open Pocket ahí.
   ```bash
   git clone git@github.com:tu-usuario/open-pocket-library.git "Documentos/Open Pocket"
   ```
2. **Unir**: si ya tienes artículos locales, la primera sincronización hace un merge con
   historias no relacionadas. Si `library.json` o `.gitignore` chocan, se aborta y tendrás que
   resolverlo a mano (los artículos, con nombres únicos, no chocan salvo que sean el mismo).

## Comprobar que funciona

```bash
# Estado sin tocar la red
pocket sync --status

# Ver qué hay en el remoto tras una sincronización
git --git-dir=D:\respaldo\biblioteca.git ls-tree -r --name-only main
```

Las pruebas de `pocket-core` levantan repositorios bare locales y verifican: primera subida,
sincronización entre dos dispositivos, detección de conflictos sin sobrescribir, funcionamiento
sin conexión y exclusiones.

## Limitaciones conocidas

- No hay resolución automática de conflictos: es deliberado.
- No se usa Git LFS ni cifrado propio.
- La sincronización es de ficheros completos: dos ediciones simultáneas de las notas del mismo
  artículo necesitan intervención manual.
- Los cambios de nombre de artículo no existen (el `id` es inmutable), lo que evita renombrados
  conflictivos al precio de no reorganizar carpetas.
