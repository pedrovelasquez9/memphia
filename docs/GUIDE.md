# Memphia guide

[Home](../README.md) · [Español](GUIDE.es.md) · [Orca](ORCA.md)

Details that you do not need to get started.

## Troubleshooting

| What you see | What to do |
| --- | --- |
| The terminal does not find `memphia` | Open a new terminal. If it still fails, repeat the [GitHub installation](../README.md#install) and follow its PATH instructions. Since 1.2.0, `setup` no longer edits the PATH on Windows: it shows the folder to add. |
| Messages are in English on a Spanish Windows | Since 1.2.0 Memphia only reads the variables `LC_ALL`, `LC_MESSAGES` and `LANG`. Run `setx LANG es` and open a new terminal. |
| `memphia --version` shows another version | Look for other copies with `where.exe memphia` on Windows or `command -v memphia` on macOS and Linux. |
| `doctor` shows ✗ | Apply the fix on the next line and run it again. |
| `doctor` asks you to accept the Codex hooks | Type `/hooks` in Codex and accept them. Codex silently skips hooks that are not accepted, disabled or changed since you accepted them. |
| The rule is not in `memphia rules` | Check `memphia memories`, where unverified hints are kept, and `memphia conflicts`. Repeat the rule as a short message of its own. |
| `memphia status` says that it is off | Run `memphia on`. |
| The rule exists but the chat does not use it | `memphia recall` shows the context that the agent can receive. Open a new chat and ask again. The model decides whether to use it. |

## What gets saved as a rule

Memphia recognizes a limited set of English and Spanish project instructions. For direct activation without another confirmation, the prompt hook must identify the turn and the agent must call `remember` in that turn within five minutes. Without that signal, automatic memories remain unverified hints. The agent uses `checkpoint` to save progress. Say “do not save this” to skip the turn.

Sentences that start with “Always”, “Never”, “We decided”, “We prefer” or “New components must” are recognized, in English and Spanish. A message with quotes, questions, paths or a limited scope such as “in this file”, “for now” or “only” is not activated as a project rule. Write the rule as a message of its own.

## How decisions are saved

The agent judges what is worth keeping, and Memphia asks at the right time:

- **With each of your messages**, in a repository or in a folder with several. Approving a proposal of the agent counts too.
- **When you answer a question of the agent or approve its plan**, in Claude Code.
- **Before the turn ends**, if your message looked like a decision and nothing was saved. The agent takes one more step to review it. Automatic notices of the client do not count as your messages.
- **After the chat is compacted**, to rescue from the summary what is missing.

These decisions stay as unverified hints. To know when to ask, Memphia keeps a mark for each chat on your computer, without the text of your messages. In a folder with several repositories no direct rule is activated, because it is unclear which one it applies to: open the repository to set one.

## Install offline

Download `memphia-VERSION.tgz` and `SHA256SUMS` from [GitHub releases](https://github.com/pedrovelasquez9/memphia/releases). Verify the SHA-256 checksum and run this command in the download folder, with the actual version.

```sh
npx --offline --package=./memphia-VERSION.tgz memphia setup --install
```

Supported systems are Windows x64, macOS Intel and Apple Silicon, and GNU/Linux with glibc on x64 and ARM64. `--install` copies a native executable to `~/.memphia/bin`, which no longer needs Node. Without it the clients run the program from the folder where npm installed it, for example after `npm install -g`. Use `setup --no-path` to manage the PATH yourself.

`setup` first asks whether to connect the clients and then whether the agents can use the memory tools without asking. Enter alone accepts nothing. `--yes` only answers the first question. Add `--allow-tools` to accept the second one. To withdraw the permission later, run `memphia setup` again and answer no to the second question.

## Update and existing profiles

**Update.** Close your agent sessions. If setup reports an older integration, run its executable with `setup --remove` and keep the data folder. If you chose a custom folder, set `MEMPHIA_HOME` to that path. Follow the [GitHub installation instructions](../README.md#install) and check `memphia --version` and `memphia doctor` again. Since 1.2.0, `--install` is needed to replace the copy in `~/.memphia/bin`. Before migrating the database, Memphia saves a verified copy in the data directory. If a session stays open, versions after 1.3.0 pass its calls to the newly installed program, so it keeps saving. Restart sessions that were opened with 1.3.0 or earlier.

**Existing profiles.** If your database is already named `memphia.db`, keep its location. If it uses a different prefix, back it up and create `~/.memphia/previous-profile` before setup. Write only the old prefix, for example `sample` for `~/.sample/sample.db`. Use lowercase letters, digits or hyphens, starting with a letter. Keep this private file so Git identifiers, exclusions and exports from that profile remain recognizable. Check the data path with `memphia doctor` before opening a chat.

**Disconnect.** Run `memphia setup --remove` to disconnect the clients. The executable, memory and backups remain. On Windows, `setup` tells you if `~/.memphia/bin` is still in your PATH.

## Data and limits

If the project changes, say “We switched from SQLite to PostgreSQL because we need concurrent writes.” A verified correction to a unique direct decision keeps the same ID. Search returns the current decision. Use `memphia history --id 2` for earlier revisions and `memphia conflicts` for withheld changes. Use the actual ID.

Automatic tasks follow the full Git branch reference in each worktree. On detached HEAD or for tasks saved without a branch association, use `memphia resume --task ID`.

The agent can ask for context before creating a file or running a simple command with `recall` and either `path` or `shell`. A prompt that names `src/forms/product.ts` or `@src/forms/product.ts` can also bring the rule in advance. If the first signal is an edit hook, the rule arrives after that change. Memphia never runs the queried command.

After checking the history, use `memphia undo --id 3 --expected-version 2` with the actual ID and active revision to append a correction. For a private copy of all projects, use `memphia backup PATH` outside the repository. Restore a trusted copy of the same schema with `memphia restore PATH` in a fresh `MEMPHIA_HOME`. Imported hints remain isolated. Deleting a record leaves existing copies intact.

- Memphia is active in every Git repository except those you exclude with `memphia off`. A new repository is registered when something is saved or when an agent edits a file. Reading creates nothing.
- You can open the agents in a repository or in a folder that contains several. In that case the chat starts with the memory of the repository where you last worked, Memphia delivers that of each of the others when the agent works on its first file there, and the agent names the repository when it saves. For reliable path selection, open one repository and name the relative path in the prompt. Memphia does nothing in any other folder.
- If you move or rename the folder, Memphia finds its memory again. If there are copies and the right one is unclear, it asks you to choose. It also asks when you delete a repository and clone it again in the same folder, so its memory is not lost.
- Worktrees share project memories and keep separate tasks. Other clones and computers have separate histories.
- Unverified hints do not expire. Each repository keeps up to 200 hints, and when it is full the one saved longest ago gives way. A memory that cites code stops being delivered when that code changes. When a session starts, Memphia names the ones it holds back, so that the agent checks them and renews or corrects them. Unfinished work is kept for 90 days after its last save. After 7 days without changes, the agent asks you whether it is finished.
- A session starts with the most recent memories that fit and a short list of others, which the agent can search. Memories are unverified hints. Only a person can approve a proposal. Pending proposals stay inactive. The agent must call `remember` and `checkpoint` to save decisions and progress.
- Data lives in `~/.memphia/memphia.db`. Set `MEMPHIA_HOME` to an absolute directory outside the repository to change it, and define it too in the terminals where you run `memphia`. If the name of your user folder has `$` or `%`, set `MEMPHIA_HOME` and use `setup --install`, which keeps the program there too. If your home folder is itself a Git repository, Memphia does nothing in it. Retrieved text can reach the model provider. Keep secrets out.
- `setup` adds its entries to the user-level files of Claude Code and Codex and leaves the rest alone. It first keeps a copy in `client-backups`, inside the data folder.

## What has been tested

The package workflow tests one npm archive on all five platforms, including fresh installation, reuse of an existing local profile and the English and Spanish rule examples. The tests use temporary profiles and simulated prompt events to verify persistence, repository isolation and removal.

On Windows x64 with Memphia 1.1.0-rc.6, Claude Code saved a direct rule and Codex retrieved the field in another chat without the question naming it. This also worked in Orca. With 1.1.0-rc.7 and the Codex hooks accepted, the reverse direction works too: Codex saved the rule and Claude Code retrieved it. In Orca, one Codex chat saved it and another retrieved it. With 1.1.1, one Claude chat in Orca saved a rule, and another Claude chat in Orca and Codex in the terminal retrieved it. Check activation with `memphia rules`.

Without accepted hooks Codex only saves hints. `setup` and `doctor` report it.

## Build

You need rustup and a C compiler: the Visual Studio C++ Build Tools with the Windows SDK on Windows, the Xcode command line tools on macOS, or gcc on Linux. Run these commands from the Memphia source directory. The archive built locally contains the executable for your platform.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
node npm/pack.mjs
npm pack ./npm/build --ignore-scripts
node npm/audit.mjs memphia-VERSION.tgz --local
```

The workflow in `.github/workflows/package.yml` runs the tests on Windows, Linux and macOS and builds one package with a program for each.

The [npm registry check](../.github/workflows/registry.yml) downloads `memphia@latest` into a fresh cache for each test profile. It checks the release checksum and tests setup, recovery of an existing profile, project isolation, pause and removal. Two separate MCP processes simulate a client switch using synthetic hook events. To verify that your client accepts the hooks and your model uses the rule, run the two-chat test above.

The `memphia-core` crate in `engine-core/` resolves context without I/O. The `memphia` crate in `engine-cli/` handles Git, SQLite, the terminal and client integrations.
