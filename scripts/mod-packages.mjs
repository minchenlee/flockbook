// Builds the gallery mods in packages/ from the Flockbook mod (herdr-app/mods/flockbook/).
// A Herdr mod cannot import another mod's files, so each package holds copies: the files its views need
// (their imports, followed), the icons, and modname.js with the package's own name. main.js and mod.json are
// the package's own and are not touched.
//   node scripts/mod-packages.mjs           write the copies
//   node scripts/mod-packages.mjs --check   exit 1 when a copy is missing, stale or left over (CI)
import { readFileSync, writeFileSync, readdirSync, mkdirSync, existsSync, rmSync, statSync } from "node:fs";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const SRC = join(ROOT, "herdr-app", "mods", "flockbook");

// name: the folder in packages/ and the mod's name. views: the Flockbook files whose views it shows.
export const PACKAGES = [
  { name: "flockbook-resources", views: ["resources.js"] },
  { name: "flockbook-needs", views: ["needs.js"] },
  { name: "flockbook-usage", views: ["quota.js"] },
  { name: "flockbook-chat", views: ["chat.js"] },
];
const OWN = new Set(["main.js", "mod.json"]);

const importsOf = (file) => [...readFileSync(join(SRC, file), "utf8").matchAll(/from "\.\/([a-z0-9_-]+\.js)"/g)].map((m) => m[1]);

export function closure(views) {
  const seen = new Set();
  const go = (f) => { if (seen.has(f)) return; seen.add(f); importsOf(f).forEach(go); };
  views.forEach(go);
  seen.add("modname.js");
  return [...seen].sort();
}

const modname = (name) => readFileSync(join(SRC, "modname.js"), "utf8").replace('export const MOD = "flockbook";', `export const MOD = "${name}";`);

// [path in the package's mod folder, content] for every generated file.
export function wanted(pkg) {
  const out = closure(pkg.views).map((f) => [f, f === "modname.js" ? modname(pkg.name) : readFileSync(join(SRC, f), "utf8")]);
  for (const f of readdirSync(join(SRC, "icons")).sort()) out.push([`icons/${f}`, readFileSync(join(SRC, "icons", f), "utf8")]);
  return out;
}

const listFiles = (dir, pre = "") => existsSync(dir)
  ? readdirSync(dir).flatMap((f) => (statSync(join(dir, f)).isDirectory() ? listFiles(join(dir, f), `${pre}${f}/`) : [`${pre}${f}`]))
  : [];

export function problems(pkg) {
  const dir = join(ROOT, "packages", pkg.name, "mods", pkg.name);
  const want = new Map(wanted(pkg));
  const out = [];
  for (const [f, body] of want) {
    const p = join(dir, f);
    if (!existsSync(p)) out.push(`${pkg.name}: ${f} is missing`);
    else if (readFileSync(p, "utf8") !== body) out.push(`${pkg.name}: ${f} differs from herdr-app/mods/flockbook`);
  }
  for (const f of listFiles(dir)) if (!want.has(f) && !OWN.has(f)) out.push(`${pkg.name}: ${f} is not one of its copies`);
  for (const f of OWN) if (!existsSync(join(dir, f))) out.push(`${pkg.name}: its own ${f} is missing`);
  return out;
}

function write(pkg) {
  const dir = join(ROOT, "packages", pkg.name, "mods", pkg.name);
  const want = new Map(wanted(pkg));
  for (const f of listFiles(dir)) if (!want.has(f) && !OWN.has(f)) rmSync(join(dir, f));
  for (const [f, body] of want) { mkdirSync(dirname(join(dir, f)), { recursive: true }); writeFileSync(join(dir, f), body); }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const check = process.argv.includes("--check");
  if (check) {
    const all = PACKAGES.flatMap(problems);
    if (all.length) { console.error(all.join("\n") + "\nRun: node scripts/mod-packages.mjs"); process.exit(1); }
    console.log(`mod packages: ${PACKAGES.length} up to date`);
  } else {
    PACKAGES.forEach(write);
    console.log(`mod packages: wrote ${PACKAGES.map((p) => p.name).join(", ")}`);
  }
}
