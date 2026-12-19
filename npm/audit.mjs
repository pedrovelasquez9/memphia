// Inspect the actual npm tarball before installing it or starting its launcher.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { basename, dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const read = (file) => readFileSync(resolve(here, file), "utf8");
const platforms = ["darwin-arm64", "darwin-x64", "linux-arm64", "linux-x64", "win32-x64"];
const binary = (id) => `bin/${id}/memphia${id.startsWith("win32") ? ".exe" : ""}`;

// The npm page joins both READMEs. Its links must be absolute and it shows no local images.
export function readme() {
  return ["../README.md", "../README.es.md"].map((file) => read(file).replaceAll("\r\n", "\n")
    .replace(/<img [^>]+>/, "")
    .replace(/\]\((?!https?:)([^)]+)\)/g, "](https://github.com/pedrovelasquez9/memphia/blob/master/$1)"))
    .join("\n---\n\n");
}

export function checkBinary(id, bytes) {
  const [os, arch] = id.split("-");
  assert(platforms.includes(id), id);
  if (os === "win32") {
    assert.equal(bytes.toString("ascii", 0, 2), "MZ");
    const header = bytes.readUInt32LE(60);
    assert.equal(bytes.readUInt32LE(header), 0x4550);
    assert.equal(bytes.readUInt16LE(header + 4), 0x8664);
  } else if (os === "linux") {
    assert.equal(bytes.subarray(0, 6).toString("hex"), "7f454c460201");
    assert.equal(bytes.readUInt16LE(18), arch === "x64" ? 62 : 183);
  } else {
    assert.equal(bytes.readUInt32LE(0), 0xfeedfacf);
    assert.equal(bytes.readUInt32LE(4), arch === "x64" ? 0x1000007 : 0x100000c);
  }
  assert(!/[A-Za-z]:[\\/]Users[\\/][^\\/\0\n]+[\\/]|\/(?:home|Users)\/[\w.-]+\//i.test(bytes.toString("latin1")), `Local user path in ${id}`);
}

export function checkFiles(files, targets) {
  const expected = ["package.json", "README.md", "LICENSE", "THIRD-PARTY.txt", "memphia.js", ...targets.map(binary)];
  assert.deepEqual([...files].sort(), expected.map((p) => "package/" + p).sort());
}

export function audit(file, local = false) {
  const targets = local ? [process.platform + "-" + process.arch] : platforms;
  const tar = (flags, ...args) => execFileSync("tar", [flags, basename(file), ...args],
    { cwd: dirname(resolve(file)), maxBuffer: 64 * 1024 * 1024 });
  const lines = (flags) => tar(flags).toString().trimEnd().split(/\r?\n/);
  checkFiles(lines("-tzf"), targets);
  assert(lines("-tvzf").every((line) => line.startsWith("-")), "Expected regular files");
  const content = (name) => tar("-xOzf", "package/" + name);
  const manifest = JSON.parse(content("package.json"));
  const expected = JSON.parse(read("package.json"));
  const version = read("../Cargo.toml").match(/^version = "([^"]+)"\s*$/m)[1];
  const parts = (i) => [...new Set(targets.map((t) => t.split("-")[i]))].sort();
  assert.deepEqual(manifest, { ...expected, version, os: parts(0), cpu: parts(1) });
  assert.equal(manifest.name, "memphia");
  assert.equal(manifest.license, "MIT");
  assert.deepEqual(manifest.bin, { memphia: "memphia.js" });
  for (const key of ["scripts", "dependencies", "optionalDependencies", "bundledDependencies", "peerDependencies", "private"]) {
    assert(!(key in manifest), key);
  }
  for (const [name, source] of [["LICENSE", read("../LICENSE")], ["memphia.js", read("memphia.js")], ["README.md", readme()]]) {
    assert.equal(content(name).toString().replaceAll("\r\n", "\n"), source.replaceAll("\r\n", "\n"));
  }
  const notices = content("THIRD-PARTY.txt").toString();
  for (const name of ["rusqlite", "libsqlite3-sys", "clap", "serde"]) {
    assert(notices.includes(name + " "), "Missing notice for " + name);
  }
  for (const id of targets) checkBinary(id, content(binary(id)));
  const sha256 = createHash("sha256").update(readFileSync(file)).digest("hex");
  return { version, targets, sha256 };
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const [, , file, mode, ...rest] = process.argv;
  assert(file && (!mode || mode === "--local") && !rest.length, "node npm/audit.mjs <archive.tgz> [--local]");
  console.log(JSON.stringify(audit(file, mode === "--local")));
}
