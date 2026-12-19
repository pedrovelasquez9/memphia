# Procedencia y entrega de contexto

[Ejemplos sintéticos](capture-events.json) para un repositorio abierto directamente.
Cada par contiene eventos consecutivos de una sesión. El ensayo añade el directorio
temporal y envía únicamente los eventos al binario. Los metadatos de cliente, versión
y anfitrión quedan fuera del mensaje. Las versiones identifican referencias de prueba,
sin garantizar el comportamiento de otras instalaciones.

| Cliente y referencia | Señal de autor | Correlación posible | Entrega ejercitada |
|---|---|---|---|
| Claude Code 2.1.198 | UserPromptSubmit distingue la petición de la respuesta de Read. Autor de cada fragmento desconocido. | session_id y prompt_id aparecen en la [muestra de referencia](claude-2.1.198.json). El adaptador usa prompt_id para vincular la frase con remember. | Tras Read con respuesta de texto. |
| Codex 0.178.0-alpha.5 | UserPromptSubmit distingue la petición de los datos de apply_patch. Autor de cada fragmento desconocido. | session_id y turn_id simulados. Presencia estable en ambos eventos sin verificar. | El parche registra la edición y entrega la regla después de escribir. |
| Claude Code en Orca, versiones desconocidas | Una petición puede contener una cita ajena. | Solo session_id en el ejemplo. Turno desconocido. | Al mencionar @ruta en la segunda petición. |
| Codex en Orca, versiones desconocidas | Una petición puede incluir una hipótesis. | Solo session_id en el ejemplo. Turno desconocido. | Al mencionar @ruta en la segunda petición. |

El hook genera una referencia breve para frases reconocidas con sesión y turno.
Los ensayos de `server.rs` pasan esa referencia a MCP junto con el texto exacto. El nombre del cliente y los identificadores por sí
solos no acreditan una instrucción directa. Los ejemplos de Orca simulan ausencia
de datos y no implican que Orca elimine campos. El ensayo comprueba la salida del
hook y que las tablas de conocimiento y tareas no crecen. La lectura efectiva por
el modelo y la atribución de órdenes requieren validación con clientes reales.

Para repetir la prueba en un perfil temporal generado por el propio ensayo, ejecutar
`cargo test --locked -p memphia --test hooks capture_examples_only_deliver_existing_context`.

## Momento de entrega observado en las pruebas

| Escenario | Qué se comprobó |
|---|---|
| Claude Code → Codex y Codex → Claude Code | En `server.rs`, el segundo proceso recuperó el paso pendiente y la regla de formularios antes de la primera escritura en una ruta nueva. |
| Dos cuentas en Orca, en ambos sentidos | En `orca.rs`, el servidor vinculado devolvió la regla y su explicación antes de crear el archivo. |
| Petición con ruta y compactación | En `server.rs`, la regla ya se había emitido al crear el archivo. Tras compactar se recuperó la revisión nueva y se comunicó la retirada al cambiar su ámbito. |
| Edición sin contexto anterior | En `hooks.rs`, la primera regla del parche llegó en el evento posterior. No se contabiliza como entrega previa. |
| Cambio de evidencia | En `memories.rs`, el primer evento posterior retiró la pista una sola vez. El otro worktree la mantuvo. |

Se usaron procesos reales del binario con eventos e identidades de prueba. Se observó la salida del adaptador, sin medir la lectura efectiva por un modelo. Véase la [matriz de cobertura](../../../docs/CLI.es.md#entrega-de-reglas).
