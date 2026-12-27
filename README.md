<p align="center"><img src="assets/memphia.svg" alt="" width="96" height="96"></p>
<h1 align="center">Memphia</h1>
<p align="center"><strong>Shared project memory for Claude Code, Codex and Orca</strong><br>Local · Free and open source · Windows, macOS and Linux</p>

[Español](README.es.md) · [Guide](docs/GUIDE.md) · [Orca](docs/ORCA.md) · [Security](SECURITY.md)

Every new chat starts without knowing what you already decided. Memphia remembers your project's rules, decisions and unfinished work, and hands them to the next chat, even if you switch from Claude Code to Codex.

> **Monday, in Claude Code:** “Always preserve the field selDelta68.”
>
> **Tuesday, in Codex:** “Which field should I preserve?” → `selDelta68`

## Why use it

- **Stop repeating yourself.** State a rule once and later chats receive it.
- **Switch agents freely.** Claude Code, Codex and Orca share the same memory.
- **Pick up where you left off.** The goal, pending steps and checks of each Git branch are kept.
- **Stay in control.** See what was saved and where it came from, undo it, or turn Memphia off in a project.
- **Keep it on your computer.** Memory lives in a local database, with no Memphia account and no telemetry.

## Install

**Install [1.3.1 from GitHub](https://github.com/pedrovelasquez9/memphia/releases/tag/v1.3.1).** The registry command `npx memphia setup` still installs 1.1.1. Publication to npm is paused pending review of the [advisory for 1.1.0-rc.6 and 1.1.0](https://github.com/advisories/GHSA-xrw5-49f6-cpqq).

You need [Git](https://git-scm.com), [Node.js](https://nodejs.org) 18 or later, and Claude Code or Codex. Run this once per computer to install or update.

```sh
npx --package=https://github.com/pedrovelasquez9/memphia/releases/download/v1.3.1/memphia-1.3.1.tgz memphia setup --install
```

`setup` shows what it found and what it will add. It asks whether to connect your agents and, separately, whether they can use the memory tools without asking. `--install` keeps a copy of the program in `~/.memphia/bin`. On Windows, add that folder to your PATH if `setup` tells you to.

## Check that it works

**1. Open a new terminal** in any Git repository and run:

```sh
memphia doctor
```

Every line should start with ✓. Lines with ✗ include the fix. Lines with · are notes.

**2. Check your agent.** Close it and open a new chat in the repository:

| Agent | What to do |
| --- | --- |
| **Claude Code** | Type `/mcp`. `memphia` should appear as connected. |
| **Codex** | Type `/hooks` and **accept the Memphia hooks**. Without this step Codex does not save your rules automatically. Then type `/mcp` and look for `memphia`. |
| **Orca** | Do the step above for the agent you use in Orca. With several Codex accounts, follow the [Orca guide](docs/ORCA.md). |

**3. Try it with two chats.**

1. Tell the agent only this: “Always preserve the field selDelta68”.
2. In the terminal, run `memphia rules`. The rule should be listed.
3. Open **another chat** in the same repository, with the same agent or another one, and ask “Which field should I preserve?”. It should answer `selDelta68`.

Something missing? See [troubleshooting](docs/GUIDE.md#troubleshooting).

## Use it every day

Work as usual. There is nothing to ask for: with each of your messages and answers, the agent saves what you decide, correct or approve for the future, even if you only say “yes” to its proposal. If you did not allow the memory tools in `setup`, it asks before using them.

To keep something as a rule and not as a hint, say it in a short, direct sentence:

- “**Always** validate forms before saving”
- “**Never** edit the generated files”
- “**We decided** to use PostgreSQL”
- “**We prefer** small components”

Say “do not save this” and Memphia skips that message. Anything it cannot confirm as your instruction is kept as an unverified hint, never as a rule.

| I want to… | Command |
| --- | --- |
| See a summary of this project | `memphia status` |
| See the active rules | `memphia rules` |
| Search the memory | `memphia search forms` |
| See unfinished work | `memphia tasks` |
| Delete a rule | `memphia forget --id 2` |
| Turn Memphia off or on in this project | `memphia off` · `memphia on` |
| Disconnect it from your agents and keep the memory | `memphia setup --remove` |

## Before you use it with private code

Memphia stores everything on your computer, but your agent sends the text it retrieves to its model provider, like the rest of the chat. Do not save secrets, and run `memphia off` in projects that must stay out.

Memphia gives the agent the context. It cannot guarantee that the model follows it.

## Learn more

- [Guide](docs/GUIDE.md): updating, offline installation, data, limits, what has been tested and building from source
- [Orca](docs/ORCA.md): several accounts and switching between agents
- [Report a bug](https://github.com/pedrovelasquez9/memphia/issues/new) with your system, the Memphia version and an example with invented data, or a [security issue](SECURITY.md) privately

[MIT License](LICENSE)
