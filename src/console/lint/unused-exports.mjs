// Fails on an export that no other console module imports (U1), part of
// `npm run lint`. It reads imports with the TypeScript parser; a dynamic
// `import("./x")` counts as using every export of `./x`.
//
// `unused-exports.baseline` lists the ones that existed when the check came
// in. The list may only shrink: remove an entry when its export goes (or is
// used); `--update` rewrites it.
import { readdirSync, readFileSync, writeFileSync, existsSync, statSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import ts from "typescript";

const root = join(dirname(dirname(fileURLToPath(import.meta.url))), "src");
const files = [];
const walk = (d) => {
  for (const n of readdirSync(d)) {
    const p = join(d, n);
    if (statSync(p).isDirectory()) walk(p);
    else if (/\.tsx?$/.test(n) && !/\.d\.ts$/.test(n)) files.push(p);
  }
};
walk(root);

const resolveFrom = (from, spec) => {
  if (!spec.startsWith(".")) return null;
  const base = resolve(dirname(from), spec);
  for (const c of [base, `${base}.ts`, `${base}.tsx`, join(base, "index.ts"), join(base, "index.tsx")]) {
    if (existsSync(c) && statSync(c).isFile()) return c;
  }
  return null;
};

const exported = new Map(); // file -> Map(name -> line)
const used = new Map(); // file -> Set(name) | "*"
const use = (file, name) => {
  if (!file) return;
  const s = used.get(file) ?? new Set();
  if (s !== "*") s.add(name);
  used.set(file, name === "*" ? "*" : s);
};
const hasExport = (node) => ts.getModifiers?.(node)?.some((m) => m.kind === ts.SyntaxKind.ExportKeyword);

for (const f of files) {
  const src = ts.createSourceFile(f, readFileSync(f, "utf8"), ts.ScriptTarget.Latest, true, f.endsWith("x") ? ts.ScriptKind.TSX : ts.ScriptKind.TS);
  const mine = new Map();
  const line = (n) => src.getLineAndCharacterOfPosition(n.getStart()).line + 1;
  const visit = (n) => {
    if (ts.isImportDeclaration(n) && ts.isStringLiteral(n.moduleSpecifier)) {
      const target = resolveFrom(f, n.moduleSpecifier.text);
      const c = n.importClause;
      if (c?.name) use(target, "default");
      const b = c?.namedBindings;
      if (b && ts.isNamespaceImport(b)) use(target, "*");
      if (b && ts.isNamedImports(b)) for (const e of b.elements) use(target, (e.propertyName ?? e.name).text);
      if (!c) use(target, "*");
    } else if (ts.isExportDeclaration(n)) {
      const target = n.moduleSpecifier && ts.isStringLiteral(n.moduleSpecifier) ? resolveFrom(f, n.moduleSpecifier.text) : null;
      if (target && !n.exportClause) use(target, "*");
      if (n.exportClause && ts.isNamedExports(n.exportClause)) {
        for (const e of n.exportClause.elements) {
          if (target) use(target, (e.propertyName ?? e.name).text);
          mine.set(e.name.text, line(e));
        }
      }
    } else if (ts.isExportAssignment(n)) {
      mine.set("default", line(n));
    } else if (hasExport(n)) {
      if (ts.isVariableStatement(n)) for (const d of n.declarationList.declarations) ts.isIdentifier(d.name) && mine.set(d.name.text, line(d));
      else if (n.name && ts.isIdentifier(n.name)) mine.set(n.getText().match(/\bexport\s+default\b/) ? "default" : n.name.text, line(n));
    }
    if (ts.isCallExpression(n) && n.expression.kind === ts.SyntaxKind.ImportKeyword) {
      const a = n.arguments[0];
      if (a && ts.isStringLiteralLike(a)) use(resolveFrom(f, a.text), "*");
    }
    ts.forEachChild(n, visit);
  };
  visit(src);
  exported.set(f, mine);
}

const entry = join(root, "main.tsx");
const unused = [];
for (const [f, names] of exported) {
  if (f === entry) continue;
  const u = used.get(f);
  if (u === "*") continue;
  for (const [name] of names) if (!u?.has(name)) unused.push(`${relative(dirname(root), f).split("\\").join("/")} ${name}`);
}
unused.sort();

const baselinePath = join(dirname(fileURLToPath(import.meta.url)), "unused-exports.baseline");
if (process.argv.includes("--update")) {
  writeFileSync(baselinePath, unused.join("\n") + "\n");
  process.exit(0);
}
const baseline = new Set(readFileSync(baselinePath, "utf8").split("\n").filter(Boolean));
const fresh = unused.filter((u) => !baseline.has(u));
const now = new Set(unused);
const gone = [...baseline].filter((b) => !now.has(b));
if (fresh.length) console.error(`Exports no other module imports. Remove the export, or the code if it is dead:\n  ${fresh.join("\n  ")}`);
if (gone.length) console.error(`No longer unused; remove from lint/unused-exports.baseline (or run node lint/unused-exports.mjs --update):\n  ${gone.join("\n  ")}`);
if (fresh.length || gone.length) process.exit(1);
