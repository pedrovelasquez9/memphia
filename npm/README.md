# Memphia

[Español](#español)

Memphia helps Claude Code and Codex pick up work in a Git repository without asking you to repeat project decisions in every chat. It also works in Orca sessions that load the client's settings.

- **Repeat yourself less.** A rule like “Always preserve the field selDelta68” can reach your next chat even if you switch clients.
- **Resume unfinished work.** Recover the objective, remaining steps and checks saved for the current branch.
- **Stay in control.** Inspect the source of a rule, correct a decision or pause the integration in a sensitive repository. Memphia stores memory locally in SQLite, with no Memphia account or telemetry.

## Install with npm

You need Git, Node.js 18 or later with npm, and at least one installed client, either Claude Code (with the `claude` command) or Codex. Supported systems are Windows x64, macOS Intel and Apple Silicon, and GNU/Linux with glibc on x64 and ARM64.

Once the candidate is published on npm, install it with the `next` tag. Until then, use the verified archive below.

```sh
npx memphia@next setup
```

Download `memphia-package` from the successful [Package run](https://github.com/pedrovelasquez9/memphia/actions/workflows/package.yml) for this version on `master`. Sign in to GitHub, extract the ZIP, check the archive against `SHA256SUMS` and run the following command in its directory.

```sh
npx --offline --package=./memphia-1.1.0-rc.6.tgz memphia setup
```

1. Review the clients and changes listed by `setup` and confirm once. Memphia copies a native executable and configures user-level MCP tools and hooks. You only install it once per computer. Memphia itself no longer needs Node after setup.
2. Open a new terminal. If it cannot find `memphia`, follow the PATH instructions printed by `setup`. Use `setup --no-path` to manage the path yourself.
3. In Codex, review and accept the Memphia hooks in `/hooks`. Open a new chat from the repository and check that `/mcp` lists one `memphia` server. In Orca, use the same profile that you configured.

## Verify the installation

Run these commands in a new terminal inside a test Git repository.

```sh
memphia --version
memphia doctor
```

The first command should print the installed version, for example `memphia 1.1.0-rc.6`. The second checks the clients and the connection. For any ✗, apply the suggested fix and rerun the check. If the version is unexpected, look for other copies with `where.exe memphia` on Windows or `command -v memphia` on macOS and Linux.

## Test memory in two chats

1. In the first chat, say only “Always preserve the field selDelta68”. You do not need to ask the agent to save it.
2. In a terminal in the same repository, check what was saved.

```sh
memphia status
memphia rules
memphia search selDelta68
```

3. Look for `"enabled": true` in the status and `selDelta68` in the active rules. A search match alone may be an unverified hint.
4. Open **another chat in the same repository** and ask “Which field should I preserve?” If the agent retrieves and uses the rule, it should answer `selDelta68`. You can also try switching clients.

If the rule is missing, check the active profile's hooks and MCP tools, then inspect `memphia memories` and `memphia conflicts`. If the project is disabled and you want to resume, run `memphia on`. If the rule exists but the chat misses it, inspect the available context with `memphia recall`. Installation checks cannot guarantee that the model looks up or follows a rule.

## Everyday use

Work as usual. Memphia recognizes a limited set of English and Spanish project instructions. For direct activation without another confirmation, the prompt hook must identify the turn and the agent must call `remember` in that turn within five minutes. Without that signal, automatic memories remain unverified hints. The agent uses `checkpoint` to save progress. Say “do not save this” to skip the turn.

| Goal | Command |
| --- | --- |
| Resume work on the current branch | `memphia tasks` and `memphia resume` |
| Check applicable rules before editing | `memphia recall --path src/forms/product.ts` |
| Inspect the source and revisions of a rule | `memphia history --id 2` with the actual ID |
| Review proposals and imported hints | `memphia pending` |
| List hints or delete one by ID | `memphia memories` and `memphia memories --delete m1` |
| Pause or resume the integration without losing data | `memphia off` and `memphia on` |

**Privacy.** Before opening a sensitive project in your client, run `memphia off` in that repository. The client can forward retrieved text to the model provider. Keep secrets out of memory and protect the database, backups and exports.

**Existing profiles.** If your database is already named `memphia.db`, keep its location. If it uses a different prefix, back it up and create `~/.memphia/previous-profile` before setup. Write only the old prefix, for example `sample` for `~/.sample/sample.db`. Use lowercase letters, digits or hyphens, starting with a letter. Keep this private file so Git identifiers, exclusions and exports from that profile remain recognizable. Check the data path with `memphia doctor` before opening a chat.

**Update.** Close your agent sessions. If setup reports an older integration, run its executable with `setup --remove` and keep the data folder. If you chose a custom folder, set `MEMPHIA_HOME` to that path. Repeat installation with the new version and check `memphia --version` and `memphia doctor` again. Before migrating the database, Memphia saves a verified copy in the data directory.

**Disconnect.** Run `memphia setup --remove` to disconnect the clients. The executable, memory and backups remain.

Memphia stores the database under `~/.memphia` or `MEMPHIA_HOME`. Setup backs up client settings in `client-backups` and allows six routine MCP tools to run without prompting. Worktrees share rules and keep tasks separate. Other clones and computers have separate histories. Each project retains up to 200 hints. Unfinished work expires after 90 days by default. Use `memphia backup PATH` outside Git and restore only a trusted copy of the same schema with `memphia restore PATH` in a fresh `MEMPHIA_HOME`.

## What has been tested

The 1.1.0-rc.6 workflow tests one npm archive on all five platforms, including fresh installation, reuse of an existing local profile and the English and Spanish rule examples. The tests use temporary profiles and simulated prompt events to verify persistence, repository isolation and removal.

In live Windows x64 tests with version 1.1.0-rc.2, Codex retrieved a rule saved by Claude Code and saved a new rule without extra confirmation. In Orca, separate Codex chats saved and retrieved a rule. Claude sign-in failed in Orca, so the handoff between clients there is still unverified.

## Español

Memphia permite que Claude Code y Codex retomen el trabajo en un repositorio Git sin que tengas que repetir las decisiones del proyecto en cada chat. También funciona en sesiones de Orca que cargan la configuración del cliente.

- **Menos explicaciones repetidas.** Una regla como «Siempre conserva el campo selDelta68» puede llegar al siguiente chat aunque cambies de cliente.
- **Continuidad entre sesiones.** Recupera el objetivo, los pasos pendientes y las comprobaciones guardadas para la rama actual.
- **Control por proyecto.** Consulta el origen de una regla, corrige decisiones y pausa la integración en repositorios sensibles. La memoria se guarda en SQLite local, sin cuenta de Memphia ni telemetría.

### Instalar con npm

Necesitas Git, Node.js 18 o posterior con npm y al menos un cliente instalado, Claude Code (con el comando `claude`) o Codex. Se admiten Windows x64, macOS Intel y Apple Silicon, y GNU/Linux con glibc en x64 y ARM64.

Cuando la candidata esté disponible en npm, podrás instalarla con la etiqueta `next`. Hasta entonces, usa el archivo verificado que se indica a continuación.

```sh
npx memphia@next setup
```

Descarga `memphia-package` de la [ejecución de Package](https://github.com/pedrovelasquez9/memphia/actions/workflows/package.yml) de esta versión en `master`. Inicia sesión en GitHub, extrae el ZIP, comprueba el archivo con `SHA256SUMS` y ejecuta este comando desde esa carpeta.

```sh
npx --offline --package=./memphia-1.1.0-rc.6.tgz memphia setup
```

1. Revisa los clientes y cambios que muestra `setup` y confirma la instalación una vez. Memphia copia su ejecutable nativo y configura las herramientas MCP y los hooks de usuario. No necesitas instalarlo en cada proyecto ni mantener Node para ejecutar Memphia.
2. Abre otra terminal. Si no encuentra `memphia`, sigue la indicación de `setup` para añadir la carpeta al `PATH`. Usa `setup --no-path` si prefieres gestionar la ruta tú mismo.
3. En Codex, revisa y acepta los hooks de Memphia en `/hooks`. Abre un chat nuevo desde el repositorio y comprueba en `/mcp` que aparece un único servidor `memphia`. En Orca usa el mismo perfil que configuraste.

### Comprobar la instalación

Ejecuta estos comandos en una terminal nueva dentro de un repositorio Git de prueba.

```sh
memphia --version
memphia doctor
```

El primer comando debe mostrar la versión instalada, por ejemplo `memphia 1.1.0-rc.6`. El segundo revisa los clientes y la conexión. Si aparece una ✗, aplica la corrección indicada y repite el diagnóstico. Si la versión no coincide, localiza otras copias con `where.exe memphia` en Windows o `command -v memphia` en macOS y Linux.

### Probar la memoria en dos chats

1. En el primer chat escribe solo «Siempre conserva el campo selDelta68». No hace falta pedir al agente que lo guarde.
2. En la terminal del mismo repositorio comprueba qué quedó guardado.

```sh
memphia status
memphia rules
memphia search selDelta68
```

3. Busca `"enabled": true` en el estado y `selDelta68` en las reglas activas. Una coincidencia de búsqueda por sí sola puede ser una pista sin verificar.
4. Abre **otro chat en el mismo repositorio** y pregunta «¿Qué campo debo conservar?». Si el agente recupera y usa la regla, responderá `selDelta68`. La prueba también sirve al cambiar de cliente.

Si falta la regla, revisa los hooks y MCP del perfil activo, `memphia memories` y `memphia conflicts`. Si el proyecto está desactivado y quieres retomarlo, ejecuta `memphia on`. Si la regla existe pero el chat la omite, comprueba con `memphia recall` qué contexto está disponible. El diagnóstico de instalación no garantiza que el modelo consulte o aplique la regla.

### Uso diario

Trabaja como de costumbre. Memphia reconoce determinadas instrucciones de proyecto en español e inglés. Para activar una regla sin otra confirmación, el hook debe identificar el turno y el agente debe llamar a `remember` en ese turno antes de cinco minutos. Sin esa señal, los recuerdos automáticos quedan como pistas sin verificar. El agente usa `checkpoint` para guardar el progreso. Di «no guardes esto» para excluir el turno.

| Quiero… | Comando |
| --- | --- |
| Retomar una tarea de la rama actual | `memphia tasks` y `memphia resume` |
| Ver las reglas aplicables antes de editar | `memphia recall --path src/forms/product.ts` |
| Consultar el origen y los cambios de una regla | `memphia history --id 2` con el ID real |
| Revisar propuestas y pistas importadas | `memphia pending` |
| Ver pistas o borrar una por su ID | `memphia memories` y `memphia memories --delete m1` |
| Pausar o reactivar la integración sin borrar datos | `memphia off` y `memphia on` |

**Privacidad.** Antes de abrir un proyecto sensible en el cliente, ejecuta `memphia off` en él. El cliente puede enviar al proveedor del modelo el texto recuperado. Evita guardar secretos y protege la base de datos, las copias y las exportaciones.

**Perfiles existentes.** Si la base ya se llama `memphia.db`, conserva su ubicación. Si usa otro prefijo, haz una copia de seguridad y crea `~/.memphia/previous-profile` antes de instalar. Escribe solo el prefijo anterior, por ejemplo `sample` para `~/.sample/sample.db`. Usa minúsculas, dígitos o guiones y empieza por una letra. Conserva este archivo privado para reconocer los identificadores de Git, las exclusiones y las exportaciones del perfil. Comprueba la ruta con `memphia doctor` antes de abrir un chat.

**Actualizar.** Cierra las sesiones de los agentes. Si el instalador detecta una integración anterior, ejecuta el programa anterior con `setup --remove` y conserva la carpeta de datos. Si elegiste una carpeta personalizada, define `MEMPHIA_HOME` con esa ruta. Repite la instalación con la versión nueva y vuelve a comprobar `memphia --version` y `memphia doctor`. Antes de migrar la base, Memphia guarda una copia verificada en la carpeta de datos.

**Desconectar.** Para retirar Memphia de los clientes ejecuta `memphia setup --remove`. Se conservan el ejecutable, la memoria y las copias.

Memphia guarda la base de datos en `~/.memphia` o `MEMPHIA_HOME`. La instalación respalda la configuración en `client-backups` y autoriza seis herramientas MCP de uso habitual sin preguntar. Los worktrees comparten reglas y mantienen tareas separadas. Otros clones y equipos tienen historiales independientes. Cada proyecto conserva hasta 200 pistas. El trabajo pendiente caduca por defecto a los 90 días. Crea una copia con `memphia backup RUTA` fuera de Git y restaura solo una copia fiable del mismo esquema con `memphia restore RUTA` en un `MEMPHIA_HOME` nuevo.

### Qué se ha probado

En 1.1.0-rc.6 se prueba un único archivo npm en las cinco plataformas, con instalación limpia, reutilización de un perfil local existente y ejemplos de reglas en español e inglés. Las pruebas usan perfiles temporales y eventos simulados para verificar la persistencia, el aislamiento entre repositorios y la retirada.

En sesiones reales de Windows x64 con la versión 1.1.0-rc.2, Codex recuperó una regla de Claude Code y guardó otra sin confirmación adicional. En Orca, dos chats de Codex guardaron y recuperaron una regla. Falló la autenticación de Claude en Orca, por lo que queda pendiente verificar allí el traspaso entre clientes.

## License / Licencia

MIT
