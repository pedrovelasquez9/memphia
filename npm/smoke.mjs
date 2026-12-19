// Exercise the distributed launcher and its installed copy without real client accounts.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { chmodSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { delimiter, join } from "node:path";
import { audit } from "./audit.mjs";

const [, , platform, archive, mode] = process.argv;
assert.equal(platform, process.platform + "-" + process.arch);
assert(!mode || mode === "--local");
const files = archive ? [archive] : readdirSync(".").filter(f => /^memphia-.*\.tgz$/.test(f));
assert.equal(files.length, 1);
const result = audit(files[0], mode === "--local");
if (!archive) assert.equal(readFileSync("SHA256SUMS", "utf8").trim(), result.sha256 + "  " + files[0]);
console.log(result);
const windows = process.platform === "win32";
const exe = windows ? "memphia.exe" : "memphia";
const root = mkdtempSync(join(realpathSync(tmpdir()), "memphia npm "));
try {
  for (const upgrade of [false, true]) {
    const home = join(root, upgrade ? "upgrade" : "clean");
    const repo = join(home, "project");
    const other = join(home, "control");
    const codex = join(home, ".codex");
    const bin = join(home, ".memphia", "bin");
    const config = join(codex, "config.toml");
    for (const dir of [repo, other, codex]) mkdirSync(dir, { recursive: true });
    writeFileSync(config, 'model = "fixture"\n');
    writeFileSync(join(home, "package.json"), '{"private":true}');
    copyFileSync(files[0], join(home, "candidate.tgz"));
    const env = Object.fromEntries(Object.entries(process.env).filter(([name]) =>
      !/^(PATH$|GIT_|CLAUDE|CODEX|SAMPLE_HOME|MEMPHIA|NPM_CONFIG_|CARGO_TARGET_DIR)/i.test(name)));
    const paths = process.env.PATH.split(delimiter).filter(dir => dir &&
      !["claude", "claude.exe", "claude.cmd", "claude.bat"].some(f => existsSync(join(dir, f))));
    Object.assign(env, {
      HOME: home, USERPROFILE: home,
      CODEX_HOME: codex, CLAUDE_CONFIG_DIR: join(home, ".claude"),
      PATH: [bin, ...paths].join(delimiter), npm_config_cache: join(home, "cache"),
      npm_config_userconfig: join(home, ".npmrc"), npm_config_offline: "true", npm_config_update_notifier: "false",
    });
    const run = (program, args, cwd = repo, input = "") =>
      execFileSync(program, args, { cwd, env, input, encoding: "utf8", timeout: 60000 }).trim();
    const npm = (...args) => windows
      ? run(process.env.ComSpec, ["/d", "/c", "npm.cmd", ...args], home)
      : run("npm", args, home);
    const installed = join(bin, exe);
    const cli = (...args) => run(installed, args);
    const setup = ["setup", "--yes", "--no-path"];
    const launcher = join(home, "node_modules", "memphia", "memphia.js");
    const install = (...args) => run(process.execPath, [launcher, ...setup, ...args]);
    for (const dir of [repo, other]) {
      run("git", ["init", "-q"], dir);
      run("git", ["-c", "user.name=Fixture", "-c", "user.email=test@example.invalid",
        "commit", "-qm", "start", "--allow-empty"], dir);
    }
    if (upgrade) {
      // Prepare an isolated prior profile without a second repository or an old binary.
      const current = join(home, ".memphia");
      const prior = join(home, ".sample");
      const seed = join(home, "package", "bin", platform, exe);
      run("tar", ["-xzf", "candidate.tgz", "package/bin/" + platform + "/" + exe], home);
      if (!windows) chmodSync(seed, 0o755);
      run(seed, ["init"]);
      run(seed, ["remember", "--decision", "Conservar legacyDelta68 para compatibilidad"]);
      mkdirSync(prior);
      renameSync(join(current, "memphia.db"), join(prior, "sample.db"));
      renameSync(join(repo, ".git", "memphia-id"), join(repo, ".git", "sample-id"));
      writeFileSync(join(current, "previous-profile"), "sample");
    }
    // The README's npx command uses npm exec with a local archive, before any local install.
    npm("exec", "--offline", "--yes", "--package=./candidate.tgz", "--", "memphia", ...setup);
    assert.equal(run("memphia", ["--version"]), "memphia " + result.version);
    run("memphia", ["doctor"]);
    npm("install", "--offline", "--ignore-scripts", "--no-audit", "--no-fund", "./candidate.tgz");
    assert.equal(npm("exec", "--offline", "--", "memphia", "--version"), "memphia " + result.version);
    install();
    assert.equal(cli("--version"), "memphia " + result.version);
    assert.match(readFileSync(config, "utf8"), /mcp_servers\.memphia/);
    cli("doctor", "--json");
    cli("init");
    if (upgrade) {
      assert.match(cli("memories", "--json"), /legacyDelta68/);
      assert(!existsSync(join(home, ".memphia", "memphia.db")));
    } else {
      assert(existsSync(join(home, ".memphia", "memphia.db")));
      assert(!existsSync(join(home, ".sample")));
    }
    const prompt = upgrade ? "Always preserve the field selDelta68" : "Siempre conserva el campo selDelta68";
    const event = { cwd: repo, session_id: "s", prompt_id: "p", hook_event_name: "UserPromptSubmit", prompt };
    const response = run(installed, ["claude-hook"], repo, JSON.stringify(event));
    const capture = response.match(/capture=([\w-]{32})/)?.[1];
    assert(capture, response);
    cli("remember", "--session", "s", "--turn", "p", "--capture", capture, "--", prompt);
    assert.equal(JSON.parse(cli("status")).enabled, true);
    assert.match(cli("rules"), /selDelta68/);
    assert.match(cli("search", "selDelta68"), /selDelta68/);
    assert.match(cli("recall", "--path", "src/forms/product.ts"), /selDelta68/);
    cli("checkpoint", "--task", "demo", "--objective", "testDelta68");
    cli("off");
    assert.equal(run(installed, ["claude-hook"], repo, JSON.stringify({ ...event, prompt_id: "off" })), "");
    cli("on");
    install();
    assert.match(cli("recall", "--json"), /selDelta68/);
    assert.match(cli("resume", "--task", "demo", "--json"), /testDelta68/);
    run(installed, ["init"], other);
    assert.doesNotMatch(run(installed, ["recall", "--json"], other), /selDelta68|legacyDelta68|testDelta68/);
    install("--remove");
    const remaining = readFileSync(config, "utf8");
    assert.match(remaining, /fixture/);
    assert.doesNotMatch(remaining, /memphia/);
    assert.match(run(process.execPath, [launcher, "rules", "--json"]), /selDelta68/);
    console.log(upgrade ? "Upgrade passed" : "Clean install passed");
  }
} finally {
  rmSync(root, { recursive: true, force: true });
}
