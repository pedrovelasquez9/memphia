# Memphia en Orca

[Inicio](../README.es.md) · [English](ORCA.md) · [Terminal](CLI.es.md)

Orca puede usar la configuración de usuario de Claude Code y Codex. Ejecuta `memphia setup` y comprueba la conexión antes de añadir otro servidor.

## Conectar

1. Instala Memphia según el [inicio](../README.es.md) y acepta los hooks de Codex con `/hooks`.
2. Abre una sesión nueva en Orca. Comprueba con `/mcp` que aparece un único servidor `memphia`.

**Si el chat empezó antes de crear el repositorio.** Desde la versión 1.1.2, Memphia avisa al cliente cuando detecta `git init` en la carpeta abierta. Si el cliente conserva la lista anterior de herramientas, los hooks pueden indicar al agente cómo guardar con la terminal. El comando `memphia` debe estar en el PATH del agente. Si sigue sin aparecer el contexto, abre otro chat en el repositorio.

El agente elige qué conservar durante el trabajo normal. Algunas expresiones como «usaremos» le recuerdan que evalúe las decisiones duraderas aunque también pidas una edición. Solo las instrucciones verificadas en el turno actual pueden convertirse directamente en reglas. La memoria privada de Claude no se transfiere automáticamente. Comprueba las pistas con `memphia memories`, las reglas con `memphia rules` y el trabajo pendiente con `memphia tasks`.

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

## Carpetas de datos propias y pruebas

En Windows x64 con Memphia 1.1.0-rc.6, Claude Code guardó una regla directa y Codex recuperó el campo en otro chat sin que la pregunta lo nombrara. También funcionó en Orca. Con 1.1.0-rc.7 y los hooks de Codex aceptados también funciona en sentido inverso: Codex guardó la regla y Claude Code la recuperó. En Orca, un chat de Codex la guardó y otro la recuperó. Con 1.1.1, un chat de Claude en Orca guardó una regla, y otro chat de Claude en Orca y Codex en la terminal la recuperaron. Comprueba la activación con `memphia rules`.

En los chats nativos de Orca 1.4.314 usamos perfiles temporales del servidor local. Al usar una base personalizada, tuvimos que pasar **la misma ruta absoluta** de `MEMPHIA_HOME` al servidor MCP de Codex que a los hooks y a la terminal. Si ves una regla en la terminal y el chat no la encuentra, comprueba el repositorio y la carpeta de datos de cada proceso. En Codex, revisa la variable en la sección `[mcp_servers.memphia.env]` del perfil activo. Reinicia el chat después de cambiarla. Con la carpeta predeterminada puedes dejar la variable sin definir.

Comprueba el proyecto con `memphia status` y la regla con `memphia rules`. La activación automática requiere un evento de petición compatible y una llamada correspondiente del agente. Si Orca indica que la sesión ha caducado, renueva el acceso de la cuenta afectada antes de repetir la prueba.

## Privacidad

Usa solo cuentas que puedan recibir la misma información, porque el agente envía a su proveedor lo que recupera. Para excluir un repositorio, ejecuta `memphia off` dentro de él. La base es local por usuario. No la sincronices por red.
