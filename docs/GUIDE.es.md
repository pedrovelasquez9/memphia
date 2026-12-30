# Guía de Memphia

[Inicio](../README.es.md) · [English](GUIDE.md) · [Orca](ORCA.es.md) · [Comandos](CLI.es.md)

Detalles que no necesitas para empezar.

## Solución de problemas

| Qué ves | Qué hacer |
| --- | --- |
| La terminal no encuentra `memphia` | Abre una terminal nueva. Si sigue fallando, repite la [instalación desde GitHub](../README.es.md#instalar) y sigue sus indicaciones sobre el PATH. Desde la 1.2.0, `setup` ya no edita el PATH en Windows: muestra la carpeta que hay que añadir. |
| Los mensajes salen en inglés en un Windows en español | Desde la 1.2.0 Memphia solo lee las variables `LC_ALL`, `LC_MESSAGES` y `LANG`. Ejecuta `setx LANG es` y abre una terminal nueva. |
| `memphia --version` muestra otra versión | Localiza otras copias con `where.exe memphia` en Windows o `command -v memphia` en macOS y Linux. |
| `doctor` muestra ✗ | Aplica la corrección de la línea siguiente y repítelo. |
| `doctor` pide aceptar los hooks de Codex | Escribe `/hooks` en Codex y acéptalos. Codex omite en silencio los hooks sin aceptar, desactivados o modificados desde que los aceptaste. |
| La regla no aparece en `memphia rules` | Mira en `memphia memories`, donde quedan las pistas sin verificar, y en `memphia conflicts`. Repite la regla en un mensaje corto y aparte. |
| `memphia status` dice que está desactivado | Ejecuta `memphia on`. |
| La regla existe pero el chat no la usa | `memphia recall` muestra el contexto que puede recibir el agente. Abre un chat nuevo y vuelve a preguntar. El modelo decide si lo usa. |

## Qué se guarda como regla

Memphia reconoce determinadas instrucciones de proyecto en español e inglés. Para activar una regla sin otra confirmación, el hook debe identificar el turno y el agente debe llamar a `remember` en ese turno antes de cinco minutos. Sin esa señal, los recuerdos automáticos quedan como pistas sin verificar. El agente usa `checkpoint` para guardar el progreso. Di «no guardes esto» para excluir el turno.

Se reconocen las frases que empiezan por «Siempre», «Nunca», «Hemos decidido», «Preferimos» o «Los componentes nuevos deben», en español e inglés. Un mensaje con comillas, preguntas, rutas o un alcance limitado, como «en este archivo», «por ahora» o «solo», no se activa como regla del proyecto. Escribe la regla en un mensaje aparte.

## Cómo se guardan las decisiones

El agente decide qué merece guardarse y Memphia se lo pide en el momento adecuado:

- **Con cada mensaje tuyo**, en un repositorio o en una carpeta con varios. Cuenta también aprobar una propuesta del agente.
- **Cuando respondes a una pregunta del agente o apruebas su plan**, en Claude Code.
- **Antes de cerrar el turno**, si tu mensaje parecía una decisión y no se guardó nada. El agente da un paso más para revisarlo. Los avisos automáticos del cliente no cuentan como mensajes tuyos.
- **Después de compactar el chat**, para rescatar del resumen lo que falte.

Estas decisiones quedan como pistas sin verificar. Para saber cuándo avisar, Memphia guarda en tu equipo una marca por chat, sin el texto de tus mensajes. En una carpeta con varios repositorios no se activan reglas directas, porque no está claro a cuál se aplican: abre el repositorio para fijar una.

## Instalar sin conexión

Descarga `memphia-VERSION.tgz` y `SHA256SUMS` desde las [versiones de GitHub](https://github.com/pedrovelasquez9/memphia/releases). Comprueba la suma SHA-256 y ejecuta este comando en la carpeta de descarga, con la versión real.

```sh
npx --offline --package=./memphia-VERSION.tgz memphia setup --install
```

Se admiten Windows x64, macOS Intel y Apple Silicon, y GNU/Linux con glibc en x64 y ARM64. `--install` copia un ejecutable nativo a `~/.memphia/bin`, que ya no necesita Node. Sin esa opción los clientes ejecutan el programa desde la carpeta donde lo instaló npm, por ejemplo tras `npm install -g`. Usa `setup --no-path` si prefieres gestionar el PATH tú mismo.

`setup` pregunta primero si conecta los clientes y después si los agentes pueden usar las herramientas de memoria sin preguntar. Pulsar solo Intro no acepta nada. `--yes` responde únicamente a la primera pregunta. Añade `--allow-tools` para aceptar la segunda. Para retirar el permiso más adelante, repite `memphia setup` y responde que no a la segunda pregunta.

## Actualizar y perfiles existentes

**Actualizar.** Cierra las sesiones de los agentes. Si el instalador detecta una integración anterior, ejecuta el programa anterior con `setup --remove` y conserva la carpeta de datos. Si elegiste una carpeta personalizada, define `MEMPHIA_HOME` con esa ruta. Sigue las [instrucciones de instalación desde GitHub](../README.es.md#instalar) y vuelve a comprobar `memphia --version` y `memphia doctor`. Desde la 1.2.0 hace falta `--install` para sustituir la copia de `~/.memphia/bin`. Antes de migrar la base, Memphia guarda una copia verificada en la carpeta de datos. Si queda una sesión abierta, las versiones posteriores a la 1.3.0 pasan sus llamadas al programa recién instalado, así que sigue guardando. Reinicia las sesiones abiertas con la 1.3.0 o una versión anterior.

**Perfiles existentes.** Si la base ya se llama `memphia.db`, conserva su ubicación. Si usa otro prefijo, haz una copia de seguridad y crea `~/.memphia/previous-profile` antes de instalar. Escribe solo el prefijo anterior, por ejemplo `sample` para `~/.sample/sample.db`. Usa minúsculas, dígitos o guiones y empieza por una letra. Conserva este archivo privado para reconocer los identificadores de Git, las exclusiones y las exportaciones del perfil. Comprueba la ruta con `memphia doctor` antes de abrir un chat.

**Desconectar.** Para retirar Memphia de los clientes ejecuta `memphia setup --remove`. Se conservan el ejecutable, la memoria y las copias. En Windows, `setup` avisa si `~/.memphia/bin` sigue en tu PATH.

La [referencia de terminal](CLI.es.md#control-y-recuperación) explica cómo deshacer revisiones, exportar conocimiento y restaurar copias privadas.

## Datos y límites

Si cambia el proyecto, di «Cambiamos de SQLite a PostgreSQL porque necesitamos escrituras concurrentes». Una corrección verificada de una decisión directa inequívoca conserva el ID. La búsqueda devuelve la decisión vigente. Usa `memphia history --id 2` con el ID real para ver las revisiones y `memphia conflicts` para consultar las discrepancias.

Las tareas automáticas siguen la referencia Git completa de cada rama en su worktree. Con HEAD separado o para recuperar tareas guardadas sin rama asociada, usa `memphia resume --task ID`.

El agente puede consultar `recall` con `path` o `shell` antes de crear un archivo o lanzar un comando simple. Mencionar `src/forms/product.ts` o `@src/forms/product.ts` en la petición también permite recibir la regla por adelantado. Si la primera señal es el hook de edición, la regla llega después del cambio. Memphia nunca ejecuta el comando consultado. Consulta la [matriz de cobertura](CLI.es.md#entrega-de-reglas).

- Memphia se activa en todos los repositorios Git salvo los que excluyas con `memphia off`. Un repositorio nuevo se registra al guardar algo o cuando un agente edita un archivo. Consultar no crea nada.
- Puedes abrir los agentes en un repositorio o en una carpeta que contenga varios. En ese caso el chat empieza con la memoria del último repositorio en el que trabajaste, Memphia entrega la de cada uno de los demás cuando el agente trabaja en el primero de sus archivos, y el agente indica el repositorio al guardar. Para identificar las rutas con más precisión, abre un único repositorio y menciona la ruta relativa en la petición. En cualquier otra carpeta Memphia no actúa.
- Si mueves o renombras la carpeta, Memphia recupera su memoria. Si hay copias y no está claro cuál es, te pide elegir. También pregunta cuando borras un repositorio y lo clonas de nuevo en la misma carpeta, para que no se pierda su memoria.
- Los worktrees de un mismo Git comparten recuerdos. Cada uno mantiene sus tareas. Otros clones y otras máquinas quedan separados.
- Las pistas sin verificar no caducan. Cada repositorio conserva hasta 200 pistas y, cuando se llena, cede el que se guardó hace más tiempo. Un recuerdo que cita código deja de entregarse cuando ese código cambia. Al empezar, Memphia nombra los que retiene para que el agente los compruebe y los renueve o corrija. El trabajo a medias se conserva 90 días desde su último guardado. Tras 7 días sin cambios, el agente te pregunta si está terminado.
- Al empezar se entregan los recuerdos más recientes que caben y una lista breve con otros, que el agente puede buscar. Los recuerdos son pistas sin verificar. Solo una persona puede aprobar una propuesta. Las propuestas pendientes no se aplican. El agente debe llamar a `remember` y `checkpoint` para conservar decisiones y progreso.
- La base predeterminada es `~/.memphia/memphia.db`. Usa `MEMPHIA_HOME` para elegir otra carpeta absoluta fuera del repositorio y defínela también en las terminales donde uses `memphia`. Si el nombre de tu carpeta de usuario tiene `$` o `%`, define `MEMPHIA_HOME` y usa `setup --install`, que guarda también ahí el programa. Si tu carpeta personal es un repositorio Git, Memphia no actúa en él. Los datos recuperados pueden llegar al proveedor del modelo. Evita información confidencial.
- `setup` añade sus entradas a los archivos de usuario de Claude Code y Codex sin tocar el resto. Antes guarda una copia en `client-backups`, dentro de la carpeta de datos.

## Qué se ha probado

Se prueba un único archivo npm en las cinco plataformas, con instalación limpia, reutilización de un perfil local existente y ejemplos de reglas en español e inglés. Las pruebas usan perfiles temporales y eventos simulados para verificar la persistencia, el aislamiento entre repositorios y la retirada.

En Windows x64 con Memphia 1.1.0-rc.6, Claude Code guardó una regla directa y Codex recuperó el campo en otro chat sin que la pregunta lo nombrara. También funcionó en Orca. Con 1.1.0-rc.7 y los hooks de Codex aceptados también funciona en sentido inverso: Codex guardó la regla y Claude Code la recuperó. En Orca, un chat de Codex la guardó y otro la recuperó. Con 1.1.1, un chat de Claude en Orca guardó una regla, y otro chat de Claude en Orca y Codex en la terminal la recuperaron. Comprueba la activación con `memphia rules`.

Consulta las [pruebas y el diagnóstico de los clientes](CLI.es.md#validación).

Sin los hooks aceptados, Codex solo guarda pistas. `setup` y `doctor` lo avisan.

## Compilar

Necesitas rustup y un compilador de C: las herramientas de C++ de Visual Studio con el SDK de Windows en Windows, las herramientas de línea de comandos de Xcode en macOS o gcc en Linux. Desde la raíz del código fuente de Memphia, ejecuta estos comandos. El archivo generado en local incluye el ejecutable de tu plataforma.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
node npm/pack.mjs
npm pack ./npm/build --ignore-scripts
node npm/audit.mjs memphia-VERSION.tgz --local
```

El flujo de `.github/workflows/package.yml` pasa las pruebas en Windows, Linux y macOS y genera un único paquete con un programa para cada uno.

La [prueba del registro npm](../.github/workflows/registry.yml) descarga `memphia@latest` en una caché nueva por perfil. Comprueba la suma del paquete y prueba la instalación, la recuperación de un perfil previo, el aislamiento entre proyectos, la pausa y la retirada. Dos procesos MCP independientes simulan un cambio de cliente con eventos de prueba. Para comprobar que tu cliente acepta los hooks y que el modelo usa la regla, sigue el ejemplo de dos chats de esta guía.

El paquete `memphia-core` de `engine-core/` calcula qué contexto es aplicable sin acceder al disco. El paquete `memphia` de `engine-cli/` gestiona Git, SQLite, la terminal y los adaptadores.
