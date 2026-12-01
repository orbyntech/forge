// Content links are written with the default /docs/ prefix (see docs/CLAUDE.md).
// When the site is built under another base (DOCS_BASE, e.g. /docs/forge for the
// container image), this hast plugin rewrites those links to the real base, so
// the Markdown sources never change.
export function baseLinks(base) {
  const target = base.replace(/\/$/, "");
  return {
    name: "base-links",
    element: {
      filter: ["a"],
      visit(node, ctx) {
        const href = node.properties?.href;
        if (typeof href !== "string") return;
        if (href === "/docs" || href.startsWith("/docs/") || href.startsWith("/docs#")) {
          ctx.setProperty(node, "href", target + href.slice("/docs".length));
        }
      },
    },
  };
}
