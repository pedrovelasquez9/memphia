# Memphia en Orca

[Inicio](../README.es.md) · [English](ORCA.md) · [Terminal](CLI.es.md)

Orca puede usar la configuración de usuario de Claude Code y Codex. Ejecuta `memphia setup` y comprueba la conexión antes de añadir otro servidor.

## Conectar

En Windows x64 se probaron los chats nativos de Orca 1.4.312 con un perfil temporal de su servidor local y la versión 1.1.0-rc.2. Codex guardó una regla directa sin pedir confirmación y un chat nuevo recuperó el campo sin que la pregunta lo nombrara. El proyecto de control quedó vacío. En Claude llegó el evento de petición, pero la sesión OAuth había caducado. Sigue pendiente verificar la respuesta de Claude y el traspaso entre ambos clientes dentro de Orca.

Comprueba el proyecto con `memphia status` y la regla con `memphia rules`. La activación automática requiere un evento de petición compatible y una llamada correspondiente del agente. Si Orca indica que la sesión ha caducado, renueva el acceso de la cuenta afectada antes de repetir la prueba.

1. Instala Memphia según el [inicio](../README.es.md) y acepta los hooks de Codex con `/hooks`.
2. Abre una sesión nueva en Orca. Comprueba con `/mcp` que aparece un único servidor `memphia`.

**Carpetas con varios repositorios.** El agente elige el repositorio en cada llamada MCP. Antes del primer cambio puede consultar `recall` con `repository` y una ruta relativa en `path` o un comando simple en `shell`. Citar un archivo con `@` también permite recibir contexto por adelantado. Los hooks de edición llegan después de escribir.

**Varias cuentas de Codex.** Orca guarda cada cuenta adicional en su propia carpeta. Repite la instalación para cada una, con la ruta de esa carpeta:

```powershell
$env:CODEX_HOME = "RUTA_DE_LA_CUENTA"
memphia setup
Remove-Item Env:CODEX_HOME
```

En macOS y Linux:

```sh
CODEX_HOME="RUTA_DE_LA_CUENTA" memphia setup
```

**Si ya importaste el JSON de `memphia orca config`**, quita ese servidor en **Settings → MCP servers** para no tenerlo dos veces.

Orca guarda sus propios hooks en el mismo archivo que Memphia usa en Codex. Si una actualización de Orca los borrara, `memphia doctor` lo avisa y `memphia setup` los repone.

## Probar el cambio de agente

1. En la primera sesión di «Siempre conserva el formato del formulario». A continuación empieza la tarea del formulario y deja algún paso pendiente.
2. Consulta la regla con `memphia recall --path src/forms/product.ts` y el progreso de la rama con `memphia resume`.
3. Abre el otro agente o cuenta en el mismo worktree y pídele que continúe. El agente debe volver a consultar el contexto tras una compactación.

Los worktrees comparten los recuerdos y cada uno tiene sus tareas.

## Privacidad

Usa solo cuentas que puedan recibir la misma información, porque el agente envía a su proveedor lo que recupera. Para excluir un repositorio, ejecuta `memphia off` dentro de él. La base es local por usuario. No la sincronices por red.
