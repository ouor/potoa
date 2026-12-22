// Writes crates/engine/src/licenses.json: the license texts of all Rust crates and npm
// packages inside the app, and of the programs and models in .local (tools/dev-assets.ps1).
import { execSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const VENDOR = "target/license-sources";
const ASSETS = process.env.POTOA_DEV_ASSETS ?? ".local";
/** Asset names as in crates/assets/assets.json. The others only name their web page. */
const ASSET_FILES = {
  ExifTool: "bin/exiftool/exiftool-13.70_64/exiftool_files/LICENSE",
  "ONNX Runtime": "bin/onnxruntime/LICENSE",
};
const APACHE_ASSETS = ["SFace", "Qwen3.5-2B Q4_K_M"];

const texts = [];
const packages = [];
const withoutText = [];

function add(name, version, license, text) {
  const normal = text.replaceAll("\r\n", "\n").trim();
  if (!texts.includes(normal)) texts.push(normal);
  packages.push({ name, version, license, text: texts.indexOf(normal) });
}

/** All license files of a package in one text. */
function licenseText(folder) {
  const files = readdirSync(folder, { withFileTypes: true })
    .filter((entry) => entry.isFile() && /^(licen[cs]e|copying|notice|unlicense)/i.test(entry.name))
    .map((entry) => readFileSync(join(folder, entry.name), "utf8").trim());
  return files.join("\n\n---\n\n");
}

function addPackage(name, version, license, folder) {
  const text = licenseText(folder);
  if (!text) withoutText.push(`${name} ${version} (${license})`);
  add(name, version, license, text || license);
}

function run(command) {
  return execSync(command, {
    encoding: "utf8",
    maxBuffer: 1 << 28,
    stdio: ["ignore", "pipe", "ignore"],
  });
}

function addCrates() {
  const metadata = JSON.parse(
    run("cargo metadata --format-version 1 --filter-platform x86_64-pc-windows-msvc"),
  );
  const byId = new Map(metadata.packages.map((item) => [item.id, item]));
  const nodes = new Map(metadata.resolve.nodes.map((node) => [node.id, node]));
  const seen = new Set();
  const visit = (id) => {
    if (seen.has(id)) return;
    seen.add(id);
    for (const dependency of nodes.get(id).deps) {
      // Build and test tools do not end up in the app.
      if (dependency.dep_kinds.some((kind) => kind.kind === null)) visit(dependency.pkg);
    }
  };
  visit(metadata.packages.find((item) => item.name === "potoa-app").id);

  run(`cargo vendor --versioned-dirs ${VENDOR}`);
  const crates = [...seen].map((id) => byId.get(id)).filter((item) => item.source);
  crates.sort((a, b) => a.name.localeCompare(b.name));
  for (const { name, version, license } of crates) {
    addPackage(name, version, license ?? "", join(VENDOR, `${name}-${version}`));
  }
  rmSync(VENDOR, { recursive: true });
}

function addNpmPackages() {
  const byLicense = JSON.parse(run("pnpm licenses list --prod --json"));
  const items = Object.values(byLicense).flat();
  items.sort((a, b) => a.name.localeCompare(b.name));
  for (const { name, versions, license, paths } of items) {
    paths.forEach((path, index) => addPackage(name, versions[index], license, path));
  }
}

function addAssets() {
  for (const [name, file] of Object.entries(ASSET_FILES)) {
    const path = join(ASSETS, file);
    if (!existsSync(path)) throw new Error(`${name} is not installed`);
    add(name, "", "", readFileSync(path, "utf8"));
  }
  const apache = texts.find(
    (text) => /^Apache License\s+Version 2\.0/.test(text) && !text.includes("\n---\n"),
  );
  for (const name of APACHE_ASSETS) add(name, "", "", apache);
}

addCrates();
addNpmPackages();
addAssets();
writeFileSync("crates/engine/src/licenses.json", `${JSON.stringify({ texts, packages })}\n`);
console.log(`${packages.length} packages, ${texts.length} texts`);
if (withoutText.length)
  console.log(`Without a license file, so only the name is shown:\n${withoutText.join("\n")}`);
