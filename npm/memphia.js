#!/usr/bin/env node
"use strict";
const { spawnSync } = require("node:child_process");
const { chmodSync, existsSync } = require("node:fs");
const { join } = require("node:path");

const platform = `${process.platform}-${process.arch}`;
const windows = process.platform === "win32";
const program = join(__dirname, "bin", platform, windows ? "memphia.exe" : "memphia");
if (!existsSync(program)) {
  console.error(`memphia: this package has no program for ${platform}`);
  process.exit(1);
}
if (!windows) {
  // A package published from Windows loses the permission to run.
  try {
    chmodSync(program, 0o755);
  } catch {}
}
const given = process.argv.slice(2);
const { status, error } = spawnSync(program, given.length ? given : ["setup"], {
  stdio: "inherit",
});
if (error) console.error(`memphia: ${error.message}`);
process.exitCode = status ?? 1;
