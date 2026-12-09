// `npm run lint`: installs this folder's packages on first use, then runs
// ESLint over the console with the config beside this file (D-280), then
// the unused-exports check.
import { spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const console_ = dirname(here);
const npm = process.platform === "win32" ? "npm.cmd" : "npm";
const run = (cmd, args, cwd) => {
  const r = spawnSync(cmd, args, { cwd, stdio: "inherit", shell: process.platform === "win32" });
  if (r.status !== 0) process.exit(r.status ?? 1);
};

if (!existsSync(join(here, "node_modules", "eslint"))) run(npm, ["ci", "--no-audit", "--no-fund"], here);
const eslint = join(here, "node_modules", "eslint", "bin", "eslint.js");
run(process.execPath, [eslint, "-c", join(here, "eslint.config.js"), "--max-warnings", "0", ...process.argv.slice(2), "src", "vite.config.ts"], console_);
run(process.execPath, [join(here, "unused-exports.mjs")], console_);
