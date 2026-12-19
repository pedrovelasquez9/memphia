// Builds the program and leaves the npm package in npm/build.
//   node npm/pack.mjs                    for this computer
//   node npm/pack.mjs --target <triple>  for another target of this system
//   node npm/pack.mjs --with <folder>    also adds programs built elsewhere: <folder>/<platform>-<arch>/memphia
import { execFileSync } from "node:child_process";
import {
  chmodSync,
  cpSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { homedir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { readme } from "./audit.mjs";

// Folder names follow process.platform and process.arch, which the launcher uses.
const PLATFORMS = {
  "x86_64-pc-windows-msvc": "win32-x64",
  "x86_64-unknown-linux-gnu": "linux-x64",
  "aarch64-unknown-linux-gnu": "linux-arm64",
  "x86_64-apple-darwin": "darwin-x64",
  "aarch64-apple-darwin": "darwin-arm64",
};

const here = dirname(fileURLToPath(import.meta.url));
const root = dirname(here);
const build = join(here, "build");
const run = (program, args, options) =>
  execFileSync(program, args, { cwd: root, encoding: "utf8", maxBuffer: 1 << 26, ...options });
const option = (name) => {
  const index = process.argv.indexOf(name);
  return index < 0 ? undefined : process.argv[index + 1];
};

const target = option("--target") ?? run("rustc", ["-vV"]).match(/^host: (.+)$/m)[1];
const platform = PLATFORMS[target];
if (!platform) throw new Error(`No package folder is defined for ${target}`);
const others = option("--with") && resolve(option("--with"));
const windows = platform.startsWith("win32");
// Without these flags the program needs the Visual C++ runtime and contains local folder names.
const flags = [`--remap-path-prefix=${homedir()}=home`, `--remap-path-prefix=${root}=memphia`];
if (windows) flags.push("-Ctarget-feature=+crt-static", "-Clink-arg=/PDBALTPATH:%_PDB%");
run(
  "cargo",
  ["build", "--release", "--locked", "--target", target, "--target-dir", "target/package"],
  { stdio: "inherit", env: { ...process.env, CARGO_ENCODED_RUSTFLAGS: flags.join("\x1f") } },
);

rmSync(build, { recursive: true, force: true });
const programs = join(build, "bin");
if (others) cpSync(others, programs, { recursive: true });
const program = windows ? "memphia.exe" : "memphia";
mkdirSync(join(programs, platform), { recursive: true });
cpSync(join(root, "target/package", target, "release", program), join(programs, platform, program));
const platforms = readdirSync(programs);
for (const name of platforms) {
  // Programs that come from another computer may have lost the permission to run.
  if (!name.startsWith("win32")) chmodSync(join(programs, name, "memphia"), 0o755);
}
cpSync(join(here, "memphia.js"), join(build, "memphia.js"));
writeFileSync(join(build, "README.md"), readme());
cpSync(join(root, "LICENSE"), join(build, "LICENSE"));

// A package for several systems carries the notices of the dependencies of all of them.
const scope = others ? [] : ["--filter-platform", target];
const metadata = JSON.parse(
  run("cargo", ["metadata", "--locked", "--format-version", "1", ...scope]),
);
const notices = metadata.packages
  .filter(({ source }) => source)
  .map(({ name, version, license, manifest_path }) => {
    const source = dirname(manifest_path);
    const texts = readdirSync(source, { withFileTypes: true })
      .filter((entry) => entry.isFile() && /^(licen[cs]e|copying|notice|unlicense)/i.test(entry.name))
      .map((entry) => readFileSync(join(source, entry.name), "utf8").trim());
    return `${name} ${version} · ${license}\n\n${texts.join("\n\n")}`;
  });
writeFileSync(join(build, "THIRD-PARTY.txt"), notices.join(`\n\n${"=".repeat(72)}\n\n`) + "\n");

const manifest = JSON.parse(readFileSync(join(here, "package.json"), "utf8"));
manifest.version = metadata.packages.find(({ name }) => name === "memphia").version;
const unique = (part) => [...new Set(platforms.map((name) => name.split("-")[part]))].sort();
manifest.os = unique(0);
manifest.cpu = unique(1);
writeFileSync(join(build, "package.json"), JSON.stringify(manifest, null, 2) + "\n");
console.log(`npm/build · memphia ${manifest.version} · ${platforms.sort().join(", ")}`);
