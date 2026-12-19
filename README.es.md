<p align="center"><img src="assets/memphia.svg" alt="" width="96" height="96"></p>
<h1 align="center">Memphia</h1>
<p align="center"><strong>Memoria local para agentes de desarrollo</strong><br>1.1.0-rc.6 · Rust · Windows, macOS y Linux</p>

[English](README.md) · [Guía de Orca](docs/ORCA.es.md) · [Referencia de terminal](docs/CLI.es.md) · [Seguridad](SECURITY.md#español)

Memphia permite que Claude Code y Codex retomen el trabajo en un repositorio Git sin que tengas que repetir las decisiones del proyecto en cada chat. También funciona en sesiones de Orca que cargan la configuración del cliente.

- **Menos explicaciones repetidas.** Una regla como «Siempre conserva el campo selDelta68» puede llegar al siguiente chat aunque cambies de cliente.
- **Continuidad entre sesiones.** Recupera el objetivo, los pasos pendientes y las comprobaciones guardadas para la rama actual.
- **Control por proyecto.** Consulta el origen de una regla, corrige decisiones y pausa la integración en repositorios sensibles. La memoria se guarda en SQLite local, sin cuenta de Memphia ni telemetría.

## Instalar con npm

Necesitas Git, Node.js 18 o posterior con npm y al menos un cliente instalado, Claude Code (con el comando `claude`) o Codex. Se admiten Windows x64, macOS Intel y Apple Silicon, y GNU/Linux con glibc en x64 y ARM64.

Instala o actualiza la [versión candidata de Memphia en npm](https://www.npmjs.com/package/memphia) con la etiqueta `next`.

```sh
npx memphia@next setup
```

Para instalar sin conexión, descarga `memphia-1.1.0-rc.6.tgz` y `SHA256SUMS` desde [GitHub](https://github.com/pedrovelasquez9/memphia/releases/tag/v1.1.0-rc.6). Comprueba la suma SHA-256 del archivo y ejecuta este comando en la carpeta de descarga.

```sh
npx --offline --package=./memphia-1.1.0-rc.6.tgz memphia setup
```

1. Revisa los clientes y cambios que muestra `setup` y confirma la instalación una vez. Memphia copia su ejecutable nativo y configura las herramientas MCP y los hooks de usuario. No necesitas instalarlo en cada proyecto ni mantener Node para ejecutar Memphia.
2. Abre otra terminal. Si no encuentra `memphia`, sigue la indicación de `setup` para añadir la carpeta al `PATH`. Usa `setup --no-path` si prefieres gestionar la ruta tú mismo.
3. En Codex, revisa y acepta los hooks de Memphia en `/hooks`. Abre un chat nuevo desde el repositorio y comprueba en `/mcp` que aparece un único servidor `memphia`. En Orca usa el mismo perfil que configuraste.

## Comprobar la instalación

Ejecuta estos comandos en una terminal nueva dentro de un repositorio Git de prueba.

```sh
memphia --version
memphia doctor
```

El primer comando debe mostrar la versión instalada, por ejemplo `memphia 1.1.0-rc.6`. El segundo revisa los clientes y la conexión. Si aparece una ✗, aplica la corrección indicada y repite el diagnóstico. Si la versión no coincide, localiza otras copias con `where.exe memphia` en Windows o `command -v memphia` en macOS y Linux.

## Probar la memoria en dos chats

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

## Uso diario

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

Consulta la [guía de Orca](docs/ORCA.es.md) si usas varios perfiles. La [referencia de terminal](docs/CLI.es.md#control-y-recuperación) explica cómo deshacer revisiones, exportar conocimiento y restaurar copias privadas.

## Qué se ha probado

En 1.1.0-rc.6 se prueba un único archivo npm en las cinco plataformas, con instalación limpia, reutilización de un perfil local existente y ejemplos de reglas en español e inglés. Las pruebas usan perfiles temporales y eventos simulados para verificar la persistencia, el aislamiento entre repositorios y la retirada.

En Windows x64 con Memphia 1.1.0-rc.6, Claude Code guardó una regla directa y Codex recuperó el campo en otro chat sin que la pregunta lo nombrara. También funcionó en Orca. En sentido inverso, Codex guardó una pista sin verificar y Claude la distinguió de la regla obligatoria. Comprueba la activación con `memphia rules`.

Consulta las [pruebas y el diagnóstico de los clientes](docs/CLI.es.md#validación-de-la-candidata).

## Datos y límites

Si cambia el proyecto, di «Cambiamos de SQLite a PostgreSQL porque necesitamos escrituras concurrentes». Una corrección verificada de una decisión directa inequívoca conserva el ID. La búsqueda devuelve la decisión vigente. Usa `memphia history --id 2` con el ID real para ver las revisiones y `memphia conflicts` para consultar las discrepancias.

Las tareas automáticas siguen la referencia Git completa de cada rama en su worktree. Con HEAD separado o para recuperar tareas guardadas sin rama asociada, usa `memphia resume --task ID`.

El agente puede consultar `recall` con `path` o `shell` antes de crear un archivo o lanzar un comando simple. Mencionar `src/forms/product.ts` o `@src/forms/product.ts` en la petición también permite recibir la regla por adelantado. Si la primera señal es el hook de edición, la regla llega después del cambio. Memphia nunca ejecuta el comando consultado. Consulta la [matriz de cobertura](docs/CLI.es.md#entrega-de-reglas).

- Memphia se activa en todos los repositorios Git salvo los que excluyas con `memphia off`. Un repositorio nuevo se registra al guardar algo o cuando un agente edita un archivo. Consultar no crea nada.
- Puedes abrir los agentes en un repositorio o en una carpeta que contenga varios. En ese caso Memphia entrega la memoria de cada uno cuando el agente trabaja en el primero de sus archivos, y el agente indica el repositorio al guardar. Para identificar las rutas con más precisión, abre un único repositorio y menciona la ruta relativa en la petición. En cualquier otra carpeta Memphia no actúa.
- Si mueves o renombras la carpeta, Memphia recupera su memoria. Si hay copias y no está claro cuál es, te pide elegir. También pregunta cuando borras un repositorio y lo clonas de nuevo en la misma carpeta, para que no se pierda su memoria.
- Los worktrees de un mismo Git comparten recuerdos. Cada uno mantiene sus tareas. Otros clones y otras máquinas quedan separados.
- Las pistas sin verificar no caducan. Cada repositorio conserva hasta 200 pistas y, cuando se llena, cede el que se guardó hace más tiempo. Un recuerdo que cita código deja de entregarse cuando ese código cambia. El trabajo a medias se conserva 90 días desde su último guardado.
- Al empezar se entregan los recuerdos más recientes que caben y una lista breve con otros, que el agente puede buscar. Los recuerdos son pistas sin verificar. Solo una persona puede aprobar una propuesta. Las propuestas pendientes no se aplican. El agente debe llamar a `remember` y `checkpoint` para conservar decisiones y progreso.
- La base predeterminada es `~/.memphia/memphia.db`. Usa `MEMPHIA_HOME` para elegir otra carpeta absoluta fuera del repositorio y defínela también en las terminales donde uses `memphia`. Si el nombre de tu carpeta de usuario tiene `$` o `%`, define `MEMPHIA_HOME` antes de instalar y el programa se guarda también ahí. Si tu carpeta personal es un repositorio Git, Memphia no actúa en él. Los datos recuperados pueden llegar al proveedor del modelo. Evita información confidencial.
- `setup` añade sus entradas a los archivos de usuario de Claude Code y Codex sin tocar el resto. Antes guarda una copia en `client-backups`, dentro de la carpeta de datos.

## Compilar

Necesitas rustup y un compilador de C: las herramientas de C++ de Visual Studio con el SDK de Windows en Windows, las herramientas de línea de comandos de Xcode en macOS o gcc en Linux. Desde la raíz del código fuente de Memphia, ejecuta estos comandos. El archivo generado en local incluye el ejecutable de tu plataforma.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
node npm/pack.mjs
npm pack ./npm/build --ignore-scripts
node npm/audit.mjs memphia-1.1.0-rc.6.tgz --local
```

El flujo de `.github/workflows/package.yml` pasa las pruebas en Windows, Linux y macOS y genera un único paquete con un programa para cada uno.

La [prueba del registro npm](.github/workflows/registry.yml) descarga `memphia@next` en una caché nueva por perfil. Comprueba la suma del paquete y prueba la instalación, la recuperación de un perfil previo, el aislamiento entre proyectos, la pausa y la retirada. Dos procesos MCP independientes simulan un cambio de cliente con eventos de prueba. Para comprobar que tu cliente acepta los hooks y que el modelo usa la regla, sigue el ejemplo de dos chats de esta guía.

El paquete `memphia-core` de `engine-core/` calcula qué contexto es aplicable sin acceder al disco. El paquete `memphia` de `engine-cli/` gestiona Git, SQLite, la terminal y los adaptadores.

## Soporte

Para comunicar un fallo reproducible, [abre una incidencia](https://github.com/pedrovelasquez9/memphia/issues/new) con el sistema operativo, la arquitectura, la versión de Memphia y un ejemplo mínimo con datos ficticios. Comunica los problemas de seguridad [en privado](SECURITY.md#español).

## Licencia

[MIT](LICENSE)
