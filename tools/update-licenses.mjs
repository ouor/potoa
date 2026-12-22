// Writes crates/engine/src/licenses.json: the license texts of all Rust crates and npm
// packages inside the app, and of the programs and models in .local (tools/dev-assets.ps1).
import { execFileSync, execSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

const VENDOR = "target/license-sources";
const OWN_COPIES = "crates/assets/licenses";
const ASSETS = process.env.POTOA_DEV_ASSETS ?? ".local";
const LIST = JSON.parse(readFileSync("crates/assets/assets.json", "utf8"));
/** Where the license text of a program or model is. The others only name their web page. */
const ASSET_TEXTS = {
  // Its own and those of the libraries inside, as the program itself lists them.
  llamaServer: (path) =>
    execFileSync(join(dirname(path), "llama.exe"), ["licenses"], { encoding: "utf8" }),
  exifTool: (path) => readFileSync(join(dirname(path), "exiftool_files/LICENSE"), "utf8"),
  onnxRuntime: (path) =>
    ["LICENSE", "ThirdPartyNotices.txt"]
      .map((file) => readFileSync(join(dirname(path), file), "utf8").trim())
      .join("\n\n---\n\n"),
  faceDetector: () => ownCopy("yunet"),
};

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

/** For those that must come with their text but whose package lacks it. */
function ownCopy(name) {
  const file = join(OWN_COPIES, `${name}.txt`);
  return existsSync(file) ? readFileSync(file, "utf8") : "";
}

function addPackage(name, version, license, folder) {
  const text = licenseText(folder) || ownCopy(name);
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
  const apache = texts.find(
    (text) => /^Apache License\s+Version 2\.0/.test(text) && !text.includes("\n---\n"),
  );
  for (const { id, name, license, path } of LIST) {
    const file = join(ASSETS, path);
    if (ASSET_TEXTS[id]) {
      if (!existsSync(file)) throw new Error(`${name} is not installed: tools/dev-assets.ps1`);
      add(name, "", "", ASSET_TEXTS[id](file));
    } else if (license === "Apache-2.0") {
      add(name, "", "", apache);
    }
  }
}

addCrates();
addNpmPackages();
addAssets();
writeFileSync("crates/engine/src/licenses.json", `${JSON.stringify({ texts, packages })}\n`);
console.log(`${packages.length} packages, ${texts.length} texts`);
if (withoutText.length)
  console.log(`Without a license file, so only the name is shown:\n${withoutText.join("\n")}`);
