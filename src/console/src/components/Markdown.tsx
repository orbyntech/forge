// Read-only Markdown for files on nodes and release notes. Nothing here
// injects HTML: the text is turned into React elements from a small, safe
// subset, and links only allow http(s) and mailto targets, so neither a file
// nor a release feed can run code in the console.
import type { ReactNode } from "react";

/** Longer text stays plain: the search for marks takes time in the square of its length. */
const MAX_INLINE = 5000;

/** Inline Markdown: `code`, **bold**, *italic*, [links](https://…). */
function inline(text: string, key: string): ReactNode[] {
  if (text.length > MAX_INLINE) return [text];
  const out: ReactNode[] = [];
  const re = /(`[^`]+`)|(\*\*[^*]+\*\*)|(\*[^*]+\*|_[^_]+_)|(\[[^\]]+\]\([^)\s]+\))/g;
  let last = 0;
  let i = 0;
  for (let m = re.exec(text); m; m = re.exec(text)) {
    if (m.index > last) out.push(text.slice(last, m.index));
    const t = m[0];
    const k = `${key}-${i++}`;
    if (m[1]) {
      out.push(
        <code key={k} className="rounded bg-panel-2 px-1 font-mono text-[0.9em]">
          {t.slice(1, -1)}
        </code>,
      );
    } else if (m[2]) {
      out.push(<strong key={k}>{t.slice(2, -2)}</strong>);
    } else if (m[3]) {
      out.push(<em key={k}>{t.slice(1, -1)}</em>);
    } else {
      const label = t.slice(1, t.indexOf("]"));
      const href = t.slice(t.indexOf("(") + 1, -1);
      const safe = /^(https?:|mailto:)/i.test(href);
      out.push(
        safe ? (
          <a key={k} href={href} target="_blank" rel="noopener noreferrer nofollow" className="text-accent underline">
            {label}
          </a>
        ) : (
          <span key={k}>{label}</span>
        ),
      );
    }
    last = m.index + t.length;
  }
  if (last < text.length) out.push(text.slice(last));
  return out;
}

/** The cells of a table row; `\|` is a literal bar. */
const cells = (row: string) =>
  row
    .trim()
    .replace(/^\||(?<!\\)\|$/g, "")
    .split(/(?<!\\)\|/)
    .map((c) => c.trim().replace(/\\\|/g, "|"));
const isDivider = (row: string) => row.includes("|") && cells(row).every((c) => /^:?-+:?$/.test(c));
const startsTable = (lines: string[], i: number) => (lines[i] ?? "").includes("|") && isDivider(lines[i + 1] ?? "");

/** Block Markdown: headings, lists, tables, quotes, fenced code, rules, paragraphs. */
export function Markdown({ text, className = "p-4 text-sm-dense" }: { text: string; className?: string }) {
  const lines = text.replace(/\r\n?|[\u2028\u2029]/g, "\n").split("\n");
  const blocks: ReactNode[] = [];
  let i = 0;
  let n = 0;
  const key = () => `b${n++}`;
  while (i < lines.length) {
    const line = lines[i] ?? "";
    if (line.startsWith("```")) {
      const code: string[] = [];
      i++;
      while (i < lines.length && !(lines[i] ?? "").startsWith("```")) code.push(lines[i++] ?? "");
      i++;
      blocks.push(
        <pre key={key()} className="overflow-x-auto rounded-md bg-panel-2 p-3 font-mono text-xs">
          {code.join("\n")}
        </pre>,
      );
      continue;
    }
    const h = /^(#{1,6})\s+(.*)$/.exec(line);
    if (h) {
      const level = h[1]?.length ?? 1;
      const cls = ["text-xl", "text-lg", "text-base", "text-sm", "text-sm", "text-sm"][level - 1];
      blocks.push(
        <div key={key()} role="heading" aria-level={level} className={`${cls} mt-4 mb-2 font-semibold`}>
          {inline(h[2] ?? "", `h${n}`)}
        </div>,
      );
      i++;
      continue;
    }
    if (/^\s*([-*+]|\d+\.)\s+/.test(line)) {
      const ordered = /^\s*\d+\./.test(line);
      const items: ReactNode[] = [];
      while (i < lines.length && /^\s*([-*+]|\d+\.)\s+/.test(lines[i] ?? "")) {
        const at = i;
        let body = (lines[i++] ?? "").replace(/^\s*([-*+]|\d+\.)\s+/, "");
        // An indented line below an item belongs to it.
        while (/^\s+\S/.test(lines[i] ?? "") && !/^\s*([-*+]|\d+\.)\s+/.test(lines[i] ?? "")) body += ` ${(lines[i++] ?? "").trim()}`;
        items.push(<li key={`li${at}`}>{inline(body, `li${at}`)}</li>);
      }
      blocks.push(
        ordered ? (
          <ol key={key()} className="my-2 ml-6 list-decimal">
            {items}
          </ol>
        ) : (
          <ul key={key()} className="my-2 ml-6 list-disc">
            {items}
          </ul>
        ),
      );
      continue;
    }
    if (startsTable(lines, i)) {
      const head = cells(line);
      const rows: string[][] = [];
      i += 2;
      while (i < lines.length && (lines[i] ?? "").includes("|")) rows.push(cells(lines[i++] ?? ""));
      const t = key();
      blocks.push(
        <div key={t} className="my-2 overflow-x-auto">
          <table className="w-full border-collapse text-left">
            <thead>
              <tr>
                {head.map((c, x) => (
                  <th key={x} className="border-b border-line-strong py-1.5 pr-4 font-semibold">
                    {inline(c, `${t}h${x}`)}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {rows.map((r, y) => (
                <tr key={y}>
                  {head.map((_, x) => (
                    <td key={x} className="border-b border-line py-1.5 pr-4 align-top">
                      {inline(r[x] ?? "", `${t}r${y}c${x}`)}
                    </td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>,
      );
      continue;
    }
    if (line.startsWith(">")) {
      const q: string[] = [];
      while (i < lines.length && (lines[i] ?? "").startsWith(">")) q.push((lines[i++] ?? "").replace(/^>\s?/, ""));
      // GitHub's callouts start with their kind: `> [!NOTE]`.
      const kind = /^\[!([A-Z]+)\]\s*$/.exec(q[0] ?? "")?.[1];
      if (kind) q[0] = `**${kind.charAt(0)}${kind.slice(1).toLowerCase()}:**`;
      blocks.push(
        <blockquote key={key()} className="my-2 border-l-2 border-line pl-3 text-muted">
          {inline(q.join(" "), `q${n}`)}
        </blockquote>,
      );
      continue;
    }
    if (/^\s*([-*_])\s*\1\s*\1[\s\-*_]*$/.test(line)) {
      blocks.push(<hr key={key()} className="my-4 border-line" />);
      i++;
      continue;
    }
    if (!line.trim()) {
      i++;
      continue;
    }
    // Always takes this line, whatever it looks like, so the loop moves on.
    const para: string[] = [lines[i++] ?? ""];
    while (i < lines.length && (lines[i] ?? "").trim() && !startsTable(lines, i) && !/^(#{1,6}\s|```|>|\s*([-*+]|\d+\.)\s)/.test(lines[i] ?? "")) para.push(lines[i++] ?? "");
    blocks.push(
      <p key={key()} className="my-2 leading-6">
        {inline(para.join(" "), `p${n}`)}
      </p>,
    );
  }
  return <div className={className}>{blocks}</div>;
}
