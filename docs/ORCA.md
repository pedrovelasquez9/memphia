# Memphia in Orca

[Home](../README.md) · [Español](ORCA.es.md)

Orca can use the user settings of Claude Code and Codex. Run `memphia setup` and check the connection before adding another server.

## Connect

1. Install Memphia as described in the [README](../README.md) and accept the Codex hooks with `/hooks`.
2. Open a new session in Orca. Use `/mcp` to check that there is a single `memphia` server.

**If the chat started before the repository existed.** Starting in 1.1.2, Memphia notifies the client when it detects `git init` in the open folder. If the client keeps the old tool list, the hooks can tell the agent how to save from the terminal. The agent needs `memphia` on its PATH. If context is still missing, open a new chat in the repository.

The agent chooses what to keep during ordinary work. Phrases such as “we will use” remind it to look for lasting decisions even when you also request an edit. Only instructions verified in the current turn can become rules directly. Claude's private memory does not transfer automatically. Check hints with `memphia memories`, rules with `memphia rules` and unfinished work with `memphia tasks`.

**Folders with several repositories.** The agent selects the repository in each MCP call. Before the first change, it can call `recall` with `repository` and a relative `path` or a simple command in `shell`. Mentioning a file with `@` can also provide context in advance. Edit hooks arrive after the write.

**Several Codex accounts.** Orca keeps each additional account in its own folder. Repeat the installation for each one, with the path of that folder:

```powershell
$env:CODEX_HOME = "ACCOUNT_FOLDER"
memphia setup
Remove-Item Env:CODEX_HOME
```

On macOS and Linux:

```sh
CODEX_HOME="ACCOUNT_FOLDER" memphia setup
```

**If you imported the JSON of `memphia orca config`**, remove that server in **Settings → MCP servers** so it does not run twice.

Orca keeps its own hooks in the same file that Memphia uses for Codex. If an Orca update removed them, `memphia doctor` reports it and `memphia setup` puts them back.

## Try the handoff

1. In the first session say “Always preserve the form layout.” Then start the form task and leave some work pending.
2. Check the rule with `memphia recall --path src/forms/product.ts` and branch progress with `memphia resume`.
3. Open the other agent or account in the same worktree and ask it to continue. The agent should request context again after compaction.

Worktrees share memories and each one has its own tasks.

## Custom data folders and tests

On Windows x64 with Memphia 1.1.0-rc.6, Claude Code saved a direct rule and Codex retrieved the field in another chat without the question naming it. This also worked in Orca. With 1.1.0-rc.7 and the Codex hooks accepted, the reverse direction works too: Codex saved the rule and Claude Code retrieved it. In Orca, one Codex chat saved it and another retrieved it. With 1.1.1, one Claude chat in Orca saved a rule, and another Claude chat in Orca and Codex in the terminal retrieved it. Check activation with `memphia rules`.

We used temporary local server profiles with native chats in Orca 1.4.314. With a custom database, we had to pass **the same absolute path** for `MEMPHIA_HOME` to the Codex MCP server, hooks and terminal. If a rule appears in the terminal but the chat cannot find it, check the repository and data folder for each process. In Codex, check the variable under `[mcp_servers.memphia.env]` in the active profile. Restart the chat after changing it. Leave the variable unset when using the default data folder.

Check the active repository with `memphia status` and the saved rule with `memphia rules`. Automatic activation requires a compatible prompt event and a matching agent call. If Orca reports an expired session, sign back in to the affected account before retrying.

## Privacy

Use only accounts that may receive the same information, because the agent sends what it reads to its provider. To exclude a repository, run `memphia off` inside it. The database is local to each user. Do not sync it over a network.
