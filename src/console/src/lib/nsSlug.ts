/** The server's `ns_slug`: an environment name as used in Compose project names. */
export function nsSlug(name: string): string {
  const s = name
    .toLowerCase()
    .replace(/[^a-z0-9]/g, "-")
    .split("-")
    .filter(Boolean)
    .join("-");
  return /^[0-9]/.test(s) ? `ns-${s}` : s;
}
