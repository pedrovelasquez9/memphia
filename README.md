<p align="center"><img src="assets/memphia.svg" alt="" width="96" height="96"></p>
<h1 align="center">Memphia</h1>
<p align="center"><strong>Local memory for coding agents</strong><br>1.1.0-rc.6 · Rust · Windows, macOS and Linux</p>

[Español](README.es.md) · [Orca setup](docs/ORCA.md) · [Security](SECURITY.md) · [Logo source](assets/README.md)

Memphia helps Claude Code and Codex pick up work in a Git repository without asking you to repeat project decisions in every chat. It also works in Orca sessions that load the client's settings.

- **Repeat yourself less.** A rule like “Always preserve the field selDelta68” can reach your next chat even if you switch clients.
- **Resume unfinished work.** Recover the objective, remaining steps and checks saved for the current branch.
- **Stay in control.** Inspect the source of a rule, correct a decision or pause the integration in a sensitive repository. Memphia stores memory locally in SQLite, with no Memphia account or telemetry.

## Install with npm

You need Git, Node.js 18 or later with npm, and at least one installed client, either Claude Code (with the `claude` command) or Codex. Supported systems are Windows x64, macOS Intel and Apple Silicon, and GNU/Linux with glibc on x64 and ARM64.

Install or update the [Memphia release candidate on npm](https://www.npmjs.com/package/memphia) with the `next` tag.

```sh
npx memphia@next setup
```

For offline installation, download `memphia-1.1.0-rc.6.tgz` and `SHA256SUMS` from [GitHub](https://github.com/pedrovelasquez9/memphia/releases/tag/v1.1.0-rc.6). Verify the SHA-256 checksum and run this command in the download folder.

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

See the [Orca guide](docs/ORCA.md) for multiple profiles. In Codex, start the full client from the repository so the MCP server uses the correct working directory.

## What has been tested

The 1.1.0-rc.6 workflow tests one npm archive on all five platforms, including fresh installation, reuse of an existing local profile and the English and Spanish rule examples. The tests use temporary profiles and simulated prompt events to verify persistence, repository isolation and removal.

On Windows x64 with Memphia 1.1.0-rc.6, Claude Code saved a direct rule and Codex retrieved the field in another chat without the question naming it. This also worked in Orca. In the reverse direction, Codex saved an unverified hint and Claude distinguished it from the mandatory rule. Check activation with `memphia rules`.

## Data and limits

If the project changes, say “We switched from SQLite to PostgreSQL because we need concurrent writes.” A verified correction to a unique direct decision keeps the same ID. Search returns the current decision. Use `memphia history --id 2` for earlier revisions and `memphia conflicts` for withheld changes. Use the actual ID.

Automatic tasks follow the full Git branch reference in each worktree. On detached HEAD or for tasks saved without a branch association, use `memphia resume --task ID`.

The agent can ask for context before creating a file or running a simple command with `recall` and either `path` or `shell`. A prompt that names `src/forms/product.ts` or `@src/forms/product.ts` can also bring the rule in advance. If the first signal is an edit hook, the rule arrives after that change. Memphia never runs the queried command.

After checking the history, use `memphia undo --id 3 --expected-version 2` with the actual ID and active revision to append a correction. For a private copy of all projects, use `memphia backup PATH` outside the repository. Restore a trusted copy of the same schema with `memphia restore PATH` in a fresh `MEMPHIA_HOME`. Imported hints remain isolated. Deleting a record leaves existing copies intact.

- Memphia is active in every Git repository except those you exclude with `memphia off`. A new repository is registered when something is saved or when an agent edits a file. Reading creates nothing.
- You can open the agents in a repository or in a folder that contains several. In that case Memphia delivers the memory of each one when the agent works on its first file there, and the agent names the repository when it saves. For reliable path selection, open one repository and name the relative path in the prompt. Memphia does nothing in any other folder.
- If you move or rename the folder, Memphia finds its memory again. If there are copies and the right one is unclear, it asks you to choose. It also asks when you delete a repository and clone it again in the same folder, so its memory is not lost.
- Worktrees share project memories and keep separate tasks. Other clones and computers have separate histories.
- Unverified hints do not expire. Each repository keeps up to 200 hints, and when it is full the one saved longest ago gives way. A memory that cites code stops being delivered when that code changes. Unfinished work is kept for 90 days after its last save.
- A session starts with the most recent memories that fit and a short list of others, which the agent can search. Memories are unverified hints. Only a person can approve a proposal. Pending proposals stay inactive. The agent must call `remember` and `checkpoint` to save decisions and progress.
- Data lives in `~/.memphia/memphia.db`. Set `MEMPHIA_HOME` to an absolute directory outside the repository to change it, and define it too in the terminals where you run `memphia`. If the name of your user folder has `$` or `%`, set `MEMPHIA_HOME` before installing and the program is kept there too. If your home folder is itself a Git repository, Memphia does nothing in it. Retrieved text can reach the model provider. Keep secrets out.
- `setup` adds its entries to the user-level files of Claude Code and Codex and leaves the rest alone. It first keeps a copy in `client-backups`, inside the data folder.

## Build

You need rustup and a C compiler: the Visual Studio C++ Build Tools with the Windows SDK on Windows, the Xcode command line tools on macOS, or gcc on Linux. Run these commands from the Memphia source directory. The archive built locally contains the executable for your platform.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
node npm/pack.mjs
npm pack ./npm/build --ignore-scripts
node npm/audit.mjs memphia-1.1.0-rc.6.tgz --local
```

The workflow in `.github/workflows/package.yml` runs the tests on Windows, Linux and macOS and builds one package with a program for each.

The [npm registry check](.github/workflows/registry.yml) downloads `memphia@next` into a fresh cache for each test profile. It checks the release checksum and tests setup, recovery of an existing profile, project isolation, pause and removal. Two separate MCP processes simulate a client switch using synthetic hook events. To verify that your client accepts the hooks and your model uses the rule, run the two-chat test above.

The `memphia-core` crate in `engine-core/` resolves context without I/O. The `memphia` crate in `engine-cli/` handles Git, SQLite, the terminal and client integrations.

## Support

For a reproducible bug, [open an issue](https://github.com/pedrovelasquez9/memphia/issues/new) with your OS, architecture, Memphia version and a minimal example using invented data. Report security issues [privately](SECURITY.md).

## License

[MIT](LICENSE)
