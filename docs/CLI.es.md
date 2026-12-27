# Memphia en la terminal

[Inicio](../README.es.md) · [Orca](ORCA.es.md)

Sigue la [guía de instalación con npm](../README.es.md#instalar) y abre una terminal nueva. Ejecuta estos comandos dentro del repositorio.

## Instalación

| Comando | Resultado |
| --- | --- |
| `memphia setup` | Conecta los clientes que encuentre con este programa, sin copiarlo. Pregunta por la conexión y, aparte, por los permisos de las herramientas. |
| `memphia setup --install` | Igual, con una copia en `~/.memphia/bin`. También actualiza la copia. Es necesario al usar `npx`. |
| `memphia setup --yes` | Conecta sin preguntar y deja los permisos como están. |
| `memphia setup --allow-tools` | Permite a los agentes usar las herramientas de memoria sin preguntar. |
| `memphia setup --no-path` | No enlaza el comando ni explica cómo añadirlo al PATH. |
| `memphia setup --remove` | Retira solo lo que añadió Memphia. |
| `memphia --version` | Muestra la versión que ejecuta esta terminal. |
| `memphia doctor` | Comprueba cada punto e indica cómo arreglarlo. No cambia nada. |

`--install` y `--allow-tools` existen desde la 1.2.0.

Si lo aceptas en `setup`, los agentes pueden usar `remember`, `checkpoint`, `recall`, `search`, `resume` y `explain` sin preguntarte. Las instrucciones directas respaldadas por el turno pueden activarse sin confirmación. Las propuestas manuales y las importadas siguen pendientes hasta su revisión.

**Otra carpeta de datos.** Define `MEMPHIA_HOME` con una ruta absoluta antes de ejecutar `setup`. Los dos clientes usarán esa carpeta y las actualizaciones la conservarán. Define la variable también en las terminales donde uses `memphia`.

**Actualización de la base.** Al migrar al esquema 12, `setup` o `init` guarda una copia verificada junto a la base, por ejemplo `memphia-v8-*.bak` si se parte del esquema 8. Las consultas y los hooks no hacen la migración. Si necesitas consultar la copia, duplica el archivo como `memphia.db` en una carpeta nueva y vacía, fuera de los repositorios. En una terminal aparte define `MEMPHIA_HOME` con esa ruta y usa el ejecutable anterior desde el mismo repositorio. La copia refleja el momento anterior a la migración. Conserva la base actual para mantener los cambios posteriores.

**Carpeta movida.** Memphia recupera la memoria en el primer uso. Si hay varias copias y no está claro, muestra las opciones. Elige con `memphia init --project ID`, o con `memphia init --new` para empezar sin memoria.

## Control y recuperación

| Comando | Resultado |
| --- | --- |
| `memphia status` | Resume si está activo y cuántas reglas, pistas, tareas y propuestas hay. Con `--json` añade proyecto, rama y vías de entrega. Comprueba el cliente instalado con `memphia doctor`. |
| `memphia rules` | Lista las reglas activas con revisión, ámbito, origen y motivo. Avisa si hay que revisar la evidencia. Con `--json` muestra todos los datos. |
| `memphia tasks` | Lista las tareas vigentes del árbol de trabajo, primero las de la rama actual. |
| `memphia pending` | Muestra propuestas y pistas importadas aisladas. |
| `memphia history --id 3` | Permite localizar la revisión activa y su versión de partida. |
| `memphia explain --id 3 --path src/main.rs` | Indica por qué se entrega o se omite una regla. |
| `memphia undo --id 3 --expected-version 2` | Recupera la revisión de partida en una nueva revisión del mismo ID. Falla si la activa ya cambió o carece de antecesora. |
| `memphia forget --id 3` | Tras confirmar, elimina la unidad y su historial de la base actual. |

**Compartir conocimiento.** Usa `memphia export ARCHIVO` y `memphia import ARCHIVO` en los proyectos de origen y destino. El JSON v2 contiene reglas activas y pistas en hasta 64 bloques de 200 unidades, ocho ámbitos y ocho fragmentos por unidad y 16 MiB en total. También se lee v1 hasta 200 unidades y 1 MiB. Las reglas importadas quedan como propuestas. Las pistas quedan aisladas, incluso si el formato antiguo les asignaba fuerza. Revisa el archivo antes de compartirlo porque puede incluir fragmentos de código.

**Recuperar el perfil.** Ejecuta `memphia backup RUTA` con un archivo nuevo fuera del repositorio. La copia contiene todos los proyectos de esa base, incluidas tareas e historial. Guárdala en privado. Para restaurarla, abre otra terminal, define `MEMPHIA_HOME` con una carpeta nueva fuera de los repositorios y ejecuta `memphia restore RUTA` desde el mismo proyecto, antes de inicializarlo. Usa una copia propia del mismo esquema. Se verifica la estructura y la integridad, sin autenticar el origen. Comprueba `status`, `rules` y `tasks`. La restauración conserva las vinculaciones locales y descarta autorizaciones de turnos anteriores. No restaura archivos Git ni la configuración de los clientes. Borrar en la base actual no elimina copias, exportaciones ni contenido ya entregado a un cliente.

## Validación

**Paquete npm.** La validación de 1.1.0-rc.6 incluye la instalación con el archivo local mediante npm exec, el comando que usa npx, y comprueba los ejemplos del README en español e inglés con eventos simulados. En 1.1.0-rc.3 se verificó el mismo archivo en Windows x64, GNU/Linux con glibc (x64 y ARM64) y macOS (Intel y Apple Silicon). En cada sistema se probó la instalación limpia sin conexión y la actualización desde 1.0.0 con perfiles temporales. Se comprobaron la conservación de datos, la captura con un evento simulado, la recuperación de una tarea, el aislamiento entre repositorios, la pausa y la retirada. Para comprobar tu instalación sigue el [ejemplo del README](../README.es.md#comprobar-que-funciona).

**Sesiones reales.** Prueba del 19 de diciembre de 2026 con 1.1.0-rc.2 en Windows x64, perfiles temporales, hooks activos y dos sesiones iniciales por cliente y una sesión adicional de Codex tras el ajuste. Las peticiones no mencionaban Memphia ni pedían guardar nada.

| Cliente | Escritura | Lectura |
| --- | --- | --- |
| Claude Code 2.1.351 con MCP y hooks, modelo claude-fable-5-2 | Regla directa sobre `selNube47`, sin confirmación adicional | En una segunda sesión identificó los dos campos después de la repetición local |
| Codex 0.178.0-alpha.5 con MCP y hooks aceptados, modelo gpt-6.3-astra en la instalación completa | Llamó a `remember` para `selRio83`. Memphia detectó un falso conflicto. La repetición local pasó tras el ajuste. En una nueva sesión real guardó la regla para `selLago62` | Respondió `selNube47` sin recibir el nombre en la pregunta |
| Orca 1.4.312, chats nativos del servidor local | Codex guardó una regla directa. Claude emitió el hook pero falló la autenticación | Otro chat de Codex recuperó el campo. [Detalle del ensayo](ORCA.es.md#carpetas-de-datos-propias-y-pruebas) |

**Configuración de Codex.** Vuelve a ejecutar `setup` con el binario actualizado. Comprueba `/hooks` y `/mcp`. En el perfil temporal se verificaron los cuatro hooks y siete herramientas en el repositorio activo, ninguna en el excluido. Desde 1.1.0-rc.7 el bloque MCP de Memphia no define `cwd`, y Codex inicia el servidor en la carpeta de cada chat. Las versiones rc.2 a rc.6 usaban `cwd = '.'`, que Codex resuelve desde su propio proceso. Con `codex -C` o con chats de varios proyectos en un mismo proceso, el servidor podía trabajar en otro repositorio y rechazar la regla con `invalid_or_expired_capture`. `memphia doctor` detecta el bloque anterior y `memphia setup` lo corrige. No hace falta volver a aceptar los hooks. Evita fijar la ruta de un repositorio en la configuración global.

**Aceptación de los hooks de Codex.** Codex omite en silencio los hooks que no has aceptado en `/hooks`, y entonces tus reglas solo se guardan como pistas. `memphia setup` y `memphia doctor` leen el estado que Codex guarda en `config.toml` y avisan si falta la aceptación, si un hook está desactivado o si su definición ha cambiado desde que lo aceptaste. Memphia nunca los acepta por ti. La comparación sigue el formato de Codex 0.178 y 0.179. Si una versión posterior lo cambia, el aviso puede aparecer aunque los hooks estén aceptados. Confírmalo en `/hooks`.

**Si el modelo no puede invocar herramientas**, revisa el error del cliente además de `memphia doctor`. En la primera sesión, el ejecutable auxiliar de Codex de `.sandbox-bin` procesó los hooks pero no encontró `codex-code-mode-host.exe`. Se usó la instalación completa de la misma versión en la segunda sesión.

**Qué se corrigió.** Dos reglas afirmativas independientes como «Siempre conserva el campo A» y «Siempre conserva el campo B» pueden coexistir. La excepción solo se aplica a identificadores simples. Una prohibición sobre el mismo campo sigue activando la protección contra conflictos. En la sesión adicional, la petición fue «Siempre conserva el campo selLago62». Codex llamó a `recall` y `remember` sin solicitar confirmación. Se verificó que la activación directa coincidía con el turno real, que las dos reglas previas seguían intactas y que no se registró otro conflicto. Una conexión MCP nueva recuperó los tres campos en el proyecto correcto y ninguno en el de control. La lectura de esta última regla se comprobó sin otra sesión de Claude. El traspaso en Orca se volvió a probar con RC6.

**Comparación reproducible.** Ejecuta `cargo test --locked --release --test comparison -- --nocapture` y `cargo test --locked --release --test hooks -- --nocapture --include-ignored --test-threads=1`. En la medición del 18 de diciembre con la referencia 1.0.0 y 1.1.0-rc.1, la referencia omitió las tres entregas anticipadas y la candidata ninguna. No hubo entregas fuera de ámbito en esos casos. Ambas retiraron una pista al cambiar la evidencia. Se mide el texto entregado al cliente, sin comprobar su uso por el modelo.

En un i7-10875H con 1.000 unidades y 30 sesiones sintéticas en serie, las medianas fueron 66,27 y 64,17 ms y los p95 fueron 77,03 y 70,08 ms respectivamente. Otra ejecución de la candidata durante la compilación alcanzó 138,17 ms de p95. Son muestras locales y no permiten afirmar una mejora general ni un ahorro de tokens.

## Guardado durante una conversación

En un repositorio abierto directamente, prueba a escribir lo siguiente en un solo turno.

> Nunca uses any en este proyecto. Preferimos SQLite para evitar un servidor.

Con un evento de entrada compatible, el agente recibe una referencia de cinco minutos. Llama a `remember` por cada frase, sin editar archivos ni pedirte confirmación. Si faltan frases al terminar y el cliente admite el evento de cierre, Memphia envía como máximo un recordatorio al agente. Si este omite la llamada, la frase queda sin guardar. Las demás decisiones siguen el [aviso general](GUIDE.es.md#cómo-se-guardan-las-decisiones) y quedan como pistas. En otra sesión puedes comprobarlo con `memphia search SQLite` y consultar el historial del ID obtenido. `memphia memories` enumera las pistas.

- Memphia reconoce frases independientes de proyecto en español o inglés que empiezan, por ejemplo, por «Nunca», «Siempre», «Preferimos», «Hemos decidido» o «Los componentes nuevos deben». El reconocimiento es conservador. Las citas, condiciones, ámbitos dudosos y peticiones temporales pueden impedir la captura de todo el turno. Si una posible sustitución es ambigua, se conserva la versión vigente y se excluye la candidata. Esto puede descartar instrucciones independientes.
- El hook necesita `session_id` y uno de `prompt_id` o `turn_id`. En Orca depende del cliente subyacente. Sin identificación fiable del turno, el agente solo puede guardar automáticamente pistas sin verificar. Estas nunca adquieren fuerza de regla.
- Para omitir un turno, di «no guardes esto». Para excluir el repositorio usa `memphia off`. Evita incluir secretos. La detección de lenguaje natural es limitada.
- En la CLI, `memphia remember --session SESIÓN --turn TURNO --capture REFERENCIA -- "FRASE"` usa la misma validación que MCP con `session`, `turn`, `capture` y `text`. Solo se acepta la frase observada en ese turno, repositorio y worktree. El siguiente turno cierra la referencia. Repetir la llamada válida devuelve el mismo ID. El agente no puede elegir la prioridad ni ampliar el ámbito.
- Desde el esquema 11 se conservan huellas de las frases pendientes. Al procesar nuevas peticiones se purgan las huellas caducadas y, pasado un día adicional, las referencias antiguas para evitar reactivaciones. El bloqueo de un turno excluido se levanta con la siguiente petición de esa sesión. La revisión guarda la frase aceptada y su origen. El hook no archiva la conversación completa.

## Correcciones y discrepancias

Después del ejemplo anterior, escribe en otro turno «Cambiamos de SQLite a PostgreSQL porque necesitamos escrituras concurrentes». Con la misma verificación de turno, Memphia busca una única decisión directa de proyecto que eligiera SQLite. Si sigue vigente al guardar, crea una revisión del mismo ID, enlaza la anterior mediante `base` y registra el motivo expresado. No copia el motivo de la elección anterior.

- `memphia search PostgreSQL` encuentra la decisión actual. La anterior queda en `memphia history --id 2` (sustituye el ID). Al repetir una frase vigente en otro turno se actualizan el contador y la fecha de reiteración. Reintentar una misma llamada no incrementa el contador.
- `memphia conflicts` muestra las 50 discrepancias más recientes del proyecto, con fecha, motivo y revisión de referencia si existe. Omite el texto descartado. Si la revisión cambia entre la petición y la escritura, se conserva la que ya quedó activa. Las aprobaciones manuales siguen su propio flujo de revisión.
- La sustitución automática reconoce expresiones concretas como «Cambiamos de X a Y», «Sustituimos X por Y» y «We switched from X to Y», con nombres de una palabra y un motivo opcional. Los nombres se contrastan con decisiones como «Preferimos X». Sin coincidencia única, con ámbito distinto o con otra autoridad, no sustituye. La comparación de términos puede descartar cambios independientes.

## Tareas por rama y excepciones

Sin `--task`, `checkpoint` y `resume` usan la referencia completa de la rama del worktree. El ID generado permite recuperar la tarea explícitamente. `feature/forms` y `feature-forms` son distintas. Con HEAD separado indica siempre `--task ID`. Las tareas anteriores al esquema 11 siguen disponibles por su ID original hasta su vencimiento. No se deduce su rama a partir del nombre antiguo.

Si existe la regla directa «Siempre ejecuta las pruebas» y hay una tarea automática activa en la rama, «Esta vez omite las pruebas» suspende esa revisión en esa tarea. La regla sigue vigente en las demás ramas y worktrees. `memphia rules` la muestra en pausa en esa rama, y `memphia explain --id 1 --path src/main.rs` indica `task_exception` para la regla afectada. La excepción termina al cerrar o caducar la tarea. Requiere que el objeto coincida literalmente y que la versión de la tarea siga siendo la observada. Sin una tarea de rama identificable se omite la captura de la excepción.

## Uso manual de las reglas

Estos comandos escriben en la base local del usuario. En la confirmación revisa el texto y el ámbito y escribe `APROBAR` (en inglés, `APPROVE`). Intro deja una propuesta sin activar.

```powershell
memphia record --kind constraint --force must --dir src/forms/ "Solo modificar selected."
memphia resolve --path src/forms/product.ts --json
memphia resolve --path src/payments/index.ts --json
```

Para explicar la primera consulta, usa `memphia explain --path src/forms/product.ts --id 1 --json` sustituyendo 1 por el ID que devolvió `record`. Usa el mismo formato que en la consulta para que se calcule el mismo presupuesto.

## Actualizar y revisar una regla

Sustituye el ID de ejemplo por el de tu regla. La propuesta conserva el ámbito actual y queda pendiente hasta que escribas `APROBAR` en la revisión. También puedes escribir `RECHAZAR` o `EDITAR`.

```powershell
memphia record --revise 1 "Solo modificar selected y conservar el resto del formulario."
memphia review --id 1
memphia history --id 1
```

Para cambiar el ámbito usa `bind --id 1 --project`, `--dir RUTA` o `--file RUTA`. Para retirar la unidad completa usa `forget --id 1` y confirma el ID. Las copias anteriores conservarán los datos. Evita introducir secretos. Los textos pueden quedar en el historial de la terminal.

En `memphia history --id 1 --json`, el campo `activation` indica cómo se activó cada revisión. Una propuesta pendiente tiene el valor `null`. Las aprobaciones existentes conservan su autor y fecha con `cause` igual a `manual`. Las instrucciones verificadas por el hook se identifican con la causa `direct`, el cliente y la referencia de turno.

## Evidencia y procedimientos

Desde la raíz del proyecto, adapta el ejemplo al archivo y al fragmento que justifican el procedimiento. Confirma la revisión completa con `APROBAR`.

```powershell
memphia record --kind procedure --force must --command "pnpm test" --fragment docs/pruebas.md "Preparar datos locales" "Revisar los datos antes de las pruebas."
memphia check --json
memphia resolve --json --command -- pnpm test --filter web
```

El comando consultado se trata como datos. Coloca `--json` antes de `--` para que no forme parte de la consulta.

## Guardar y reanudar una tarea

El progreso es temporal y queda pendiente de verificación. Desde el worktree elegido, en PowerShell, adapta el ejemplo a tu tarea. Las rutas parten de la raíz de ese worktree.

```powershell
$OutputEncoding = [System.Text.UTF8Encoding]::new($false)
$estado = @{
    objective = 'Conservar los demás campos al cambiar selected.'
    progress = @('Localizado el manejador del formulario.')
    pending = @('Probar el formulario sin selección.')
    checks = @('Prueba con un producto de una variante.')
    paths = @('src/forms/product.ts')
}
$estado | ConvertTo-Json -Compress | memphia checkpoint --task forms-21 --stdin
memphia resume --task forms-21 --json
```

Ejecuta `resume` desde el mismo worktree. Para actualizar, envía el estado completo con `--expected-version` y la versión que has revisado.

## Entrega de reglas

Al iniciar la sesión, Memphia prioriza las reglas de proyecto y el resumen de la tarea de la rama actual. Si hay varias tareas, el agente puede recuperar otra con `resume` y su ID. Después de una compactación, el agente debe recuperar el contexto vigente y volver a consultar las rutas que vaya a tocar. El contexto puede incorporarse al modelo sin verse en el chat.

| Señal disponible | Momento respecto a la primera modificación | Cobertura |
|---|---|---|
| Inicio de sesión en un repositorio | Previo | Proyecto y tarea de la rama. Las reglas específicas de archivo necesitan una ruta. |
| Petición con `src/forms/product.ts` o `@src/forms/product.ts` | Previo si el cliente envía la petición antes de editar | Hasta 16 rutas sin espacios, aunque todavía no existan. |
| Petición con un comando simple entre acentos graves o al inicio de una línea tras «Ejecuta» o «Run» | Previo al uso de herramientas | En un repositorio abierto directamente. Se comparan hasta ocho menciones sin ejecutar el texto. |
| MCP `recall` con `path` | Previo si el agente consulta antes de escribir | Claude Code, Codex y sus sesiones en Orca. Permite crear sin lectura previa. |
| MCP `recall` con `shell` | Previo si el agente consulta antes de ejecutar | Procedimientos por prefijo de argumentos simples. Memphia nunca ejecuta el texto. |
| Claude Code, respuesta de texto de `Read` | Posterior a la lectura, previo a la edición si se lee primero | El evento previo de lectura por sí solo no acredita una entrega. |
| Claude Code, `Write` o `Edit`, y Codex, `apply_patch` | Posterior a la escritura | Puede retirar pistas o aportar reglas para el siguiente cambio. |
| Sin evento compatible ni consulta MCP, o con el repositorio excluido | Sin cobertura automática | La operación continúa. No hay garantía de que el modelo lea o siga una regla. |

En una carpeta con varios repositorios, indica `repository` en cada llamada MCP y usa rutas relativas a la raíz elegida. Si una petición abarca varios repositorios, el hook solo entrega contexto del primero identificado. Consulta cada uno por separado antes de editarlo.

La coincidencia de una ruta o comando en la petición solo selecciona reglas ya vigentes. No crea instrucciones a partir de citas. Si el ámbito se decide después, el agente debe consultar `recall` antes de actuar. El [hook de Claude Code](https://code.claude.com/docs/en/hooks) devuelve el contexto de herramienta junto al resultado. Para anticiparse, Memphia utiliza la petición inicial y la consulta MCP. [Codex también permite añadir contexto a la petición](https://developers.openai.com/codex/hooks/).

Ejemplos de terminal para consultar el contexto sin modificar archivos ni ejecutar el comando indicado

```sh
memphia recall --path src/forms/new.ts
memphia recall --shell "pnpm test --filter forms"
memphia explain --id 3 --shell "pnpm test --filter forms"
memphia explain --id 1 --path src/forms/product.ts --session SESION --json
```

En MCP, usa `path` o `shell` de forma excluyente y añade `id` para `explain`. El motivo de inclusión o exclusión se calcula con el mismo criterio que en terminal. El campo opcional `session` permite consultar la última entrega del hook al agente principal de ese worktree. `already_emitted` indica la misma revisión, `outdated` una anterior o suspendida, `withdrawn` una retirada comunicada y `not_emitted` la ausencia de entrega registrada en el contexto actual. Las consultas explícitas se pueden repetir y no alteran ese registro.

Los eventos ordinarios y el bloque de reglas tienen un máximo de 2.400 bytes y 600 tokens estimados a razón de tres bytes por token. El inicio de sesión y `recall` admiten hasta 4.200 bytes en total, con hasta 2.400 para pistas. Si no cabe una regla obligatoria, se indica cuántas faltan y se omiten recomendaciones y pistas. Cuando cambia la evidencia, la retirada se comunica en ese worktree. Los demás comprueban sus propios archivos.

**Prueba de RC6 en Windows x64.** Claude Code guardó una regla directa y otro chat de Codex la recuperó con `recall`. La prueba se repitió en [Orca 1.4.314](ORCA.es.md#carpetas-de-datos-propias-y-pruebas). Al escribir desde Codex sin un turno verificado se guardó una pista. Claude identificó en su respuesta la diferencia entre la regla y la pista. El repositorio de control no recibió los campos.

**Prueba de RC7 en Windows x64.** Con los hooks aceptados en el perfil habitual y una base aislada, Codex 0.179.0-alpha.5.1 guardó una regla directa. Otro chat de Codex y uno de Claude Code la recuperaron sin que la pregunta nombrara el campo, y ninguno de los dos la encontró en el repositorio de control. Los chats nativos de Codex en Orca 1.4.314 también guardaron una regla y la recuperaron. El servidor MCP era RC7 y los hooks seguían siendo los de RC6, cuyo código no ha cambiado.

**Prueba de 1.1.1 en Orca 1.4.314, Windows x64.** Con la cuenta habitual y una base aislada, un chat nativo de Claude guardó una regla directa. Otro chat de Claude en Orca y Codex en la terminal la recuperaron. «No guardes esto» no guardó nada y el repositorio de control no recibió la regla. Siguen pendientes las sesiones reales fuera de Windows y el piloto de dos semanas.
