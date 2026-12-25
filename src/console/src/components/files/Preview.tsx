// Read-only previews for the file viewer: pretty JSON and a hex dump.

/** Pretty-printed JSON, or `null` when the text does not parse. */
export function prettyJson(text: string): string | null {
  try {
    return JSON.stringify(JSON.parse(text), null, 2);
  } catch {
    return null;
  }
}

/** A classic hex dump (offset, 16 bytes, ASCII) of the first bytes. */
export function HexView({ bytes, total }: { bytes: Uint8Array; total: number }) {
  const rows: string[] = [];
  for (let off = 0; off < bytes.length; off += 16) {
    const chunk = bytes.subarray(off, off + 16);
    const hex = Array.from(chunk, (b) => b.toString(16).padStart(2, "0")).join(" ");
    const ascii = Array.from(chunk, (b) => (b >= 0x20 && b < 0x7f ? String.fromCharCode(b) : ".")).join("");
    rows.push(`${off.toString(16).padStart(8, "0")}  ${hex.padEnd(47)}  ${ascii}`);
  }
  return (
    <div>
      <pre className="max-h-[65vh] overflow-auto p-3 font-mono text-xs leading-5">{rows.join("\n")}</pre>
      {total > bytes.length && <p className="border-t border-line px-3 py-2 text-xs text-faint">Showing the first {bytes.length.toLocaleString()} of {total.toLocaleString()} bytes.</p>}
    </div>
  );
}
