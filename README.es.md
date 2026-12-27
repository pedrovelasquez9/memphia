<p align="center"><img src="assets/memphia.svg" alt="" width="96" height="96"></p>
<h1 align="center">Memphia</h1>
<p align="center"><strong>Memoria de proyecto compartida para Claude Code, Codex y Orca</strong><br>Local · Gratuita y de código abierto · Windows, macOS y Linux</p>

[English](README.md) · [Guía](docs/GUIDE.es.md) · [Orca](docs/ORCA.es.md) · [Comandos](docs/CLI.es.md) · [Seguridad](SECURITY.md#español)

Cada chat nuevo empieza sin saber lo que ya decidiste. Memphia recuerda las reglas, las decisiones y el trabajo a medias de tu proyecto y se los entrega al siguiente chat, aunque cambies de Claude Code a Codex.

> **Lunes, en Claude Code:** «Siempre conserva el campo selDelta68».
>
> **Martes, en Codex:** «¿Qué campo debo conservar?» → `selDelta68`

## Por qué usarla

- **Deja de repetirte.** Di una regla una vez y los chats siguientes la reciben.
- **Cambia de agente sin empezar de cero.** Claude Code, Codex y Orca comparten la misma memoria.
- **Sigue donde lo dejaste.** Se conservan el objetivo, los pasos pendientes y las comprobaciones de cada rama de Git.
- **Tú mandas.** Consulta qué se guardó y de dónde salió, deshazlo o desactiva Memphia en un proyecto.
- **Todo en tu equipo.** La memoria vive en una base de datos local, sin cuenta de Memphia ni telemetría.

## Instalar

**Instala la [1.3.1 desde GitHub](https://github.com/pedrovelasquez9/memphia/releases/tag/v1.3.1).** El comando `npx memphia setup` todavía instala la 1.1.1. La publicación en npm está en pausa mientras se revisa el [aviso sobre la 1.1.0-rc.6 y la 1.1.0](https://github.com/advisories/GHSA-xrw5-49f6-cpqq).

Necesitas [Git](https://git-scm.com), [Node.js](https://nodejs.org) 18 o posterior y Claude Code o Codex. Ejecuta este comando una vez por equipo para instalar o actualizar.

```sh
npx --package=https://github.com/pedrovelasquez9/memphia/releases/download/v1.3.1/memphia-1.3.1.tgz memphia setup --install
```

`setup` muestra lo que ha encontrado y lo que va a añadir. Pregunta si conecta tus agentes y, aparte, si pueden usar las herramientas de memoria sin preguntar. `--install` guarda una copia del programa en `~/.memphia/bin`. En Windows, añade esa carpeta al PATH si `setup` te lo indica.

## Comprobar que funciona

**1. Abre una terminal nueva** en cualquier repositorio Git y ejecuta:

```sh
memphia doctor
```

Todas las líneas deberían empezar por ✓. Las que llevan ✗ indican cómo arreglarlo. Las que llevan · son notas.

**2. Comprueba tu agente.** Ciérralo y abre un chat nuevo en el repositorio:

| Agente | Qué hacer |
| --- | --- |
| **Claude Code** | Escribe `/mcp`. `memphia` debe aparecer conectado. |
| **Codex** | Escribe `/hooks` y **acepta los hooks de Memphia**. Sin este paso Codex no guarda tus reglas automáticamente. Después escribe `/mcp` y busca `memphia`. |
| **Orca** | Haz el paso anterior con el agente que uses en Orca. Si tienes varias cuentas de Codex, sigue la [guía de Orca](docs/ORCA.es.md). |

**3. Pruébalo con dos chats.**

1. Dile al agente solo esto: «Siempre conserva el campo selDelta68».
2. En la terminal, ejecuta `memphia rules`. La regla debe aparecer en la lista.
3. Abre **otro chat** en el mismo repositorio, con el mismo agente o con otro, y pregunta «¿Qué campo debo conservar?». Debe responder `selDelta68`.

¿Falta algo? Consulta la [solución de problemas](docs/GUIDE.es.md#solución-de-problemas).

## Usarla cada día

Trabaja como siempre. No hay que pedirle nada: con cada mensaje y cada respuesta tuya, el agente guarda lo que decides, corriges o apruebas para el futuro, aunque solo digas «sí» a su propuesta. Si no permitiste las herramientas de memoria en `setup`, pregunta antes de usarlas.

Para que algo quede como regla y no como pista, dilo en una frase corta y directa:

- «**Siempre** valida los formularios antes de guardar»
- «**Nunca** edites los archivos generados»
- «**Hemos decidido** usar PostgreSQL»
- «**Preferimos** componentes pequeños»

Di «no guardes esto» y Memphia ignora ese mensaje. Lo que no puede confirmar como instrucción tuya queda como pista sin verificar, nunca como regla.

| Quiero… | Comando |
| --- | --- |
| Ver un resumen de este proyecto | `memphia status` |
| Ver las reglas activas | `memphia rules` |
| Buscar en la memoria | `memphia search formularios` |
| Ver el trabajo a medias | `memphia tasks` |
| Borrar una regla | `memphia forget --id 2` |
| Desactivar o activar Memphia en este proyecto | `memphia off` · `memphia on` |
| Desconectarla de tus agentes y conservar la memoria | `memphia setup --remove` |

## Antes de usarla con código privado

Memphia lo guarda todo en tu equipo, pero tu agente envía el texto que recupera al proveedor del modelo, igual que el resto del chat. No guardes secretos y ejecuta `memphia off` en los proyectos que deban quedar fuera.

Memphia entrega el contexto al agente. No puede garantizar que el modelo lo siga.

## Más información

- [Guía](docs/GUIDE.es.md): actualizar, instalar sin conexión, datos, límites, qué se ha probado y cómo compilar
- [Orca](docs/ORCA.es.md): varias cuentas y cambio de agente
- [Comandos](docs/CLI.es.md): referencia completa de la terminal
- [Informa de un fallo](https://github.com/pedrovelasquez9/memphia/issues/new) con tu sistema, la versión de Memphia y un ejemplo con datos inventados, o de un [problema de seguridad](SECURITY.md#español) en privado

[Licencia MIT](LICENSE)
