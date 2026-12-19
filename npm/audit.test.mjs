import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { checkBinary, checkFiles, readme } from "./audit.mjs";

test("published documentation and package metadata use the current name", () => {
  const root = new URL("../", import.meta.url);
  const { name, bin } = JSON.parse(readFileSync(new URL("npm/package.json", root), "utf8"));
  assert.equal(name, "memphia");
  assert.deepEqual(bin, { memphia: "memphia.js" });
  assert.doesNotMatch(readme(), /\]\((?!https:)|<img/);
  for (const file of ["README.md", "README.es.md", "npm"]) {
    const text = file === "npm" ? readme() : readFileSync(new URL(file, root), "utf8");
    assert.match(text, /Memphia/, file);
    assert(text.includes("npx memphia@next setup"), file);
    for (const [, command] of text.matchAll(/^npx (?:--offline --package=\.\/[^ ]+ )?([^ @\n]+)(?:@[^ ]+)? setup$/gm)) {
      assert.equal(command, name, file);
    }
  }
});

test("the archive cannot contain local data, duplicate or missing programs", () => {
  const ids = ["linux-x64", "win32-x64"];
  const files = ["package.json", "README.md", "LICENSE", "THIRD-PARTY.txt", "memphia.js",
    "bin/linux-x64/memphia", "bin/win32-x64/memphia.exe"].map((p) => "package/" + p);
  checkFiles(files, ids);
  for (const extra of [files[0], "package/memphia.db", "package/.env", "package/bin/linux-x64/log"]) {
    assert.throws(() => checkFiles([...files, extra], ids));
  }
  assert.throws(() => checkFiles(files.slice(1), ids));
  assert.throws(() => checkFiles(files.slice(0, -1), ids));
});

test("reject mislabeled binaries and identifying build paths", () => {
  const elf = Buffer.alloc(64);
  elf.write("7f454c460201", "hex");
  elf.writeUInt16LE(183, 18);
  checkBinary("linux-arm64", elf);
  assert.throws(() => checkBinary("linux-x64", elf));
  assert.throws(() => checkBinary("darwin-arm64", elf));
  assert.throws(() => checkBinary("win32-x64", elf));
  for (const value of ["/home/builder/code", "/Users/builder/src", "C:\\Users\\builder\\src"]) {
    assert.throws(() => checkBinary("linux-arm64", Buffer.concat([elf, Buffer.from(value)])));
  }
});
