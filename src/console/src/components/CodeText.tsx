// A text of the server in which code stands between backticks, as in Markdown.
import { Fragment } from "react";

/** Splits a text into words and code: `` `a` `` and ``` `` ` `` ```. A backtick without a partner stays as it is. */
export function splitCode(text: string): { code: boolean; text: string }[] {
  const parts: { code: boolean; text: string }[] = [];
  let from = 0;
  for (const m of text.matchAll(/(?<!`)(`+)(?!`)(.+?)(?<!`)\1(?!`)/gs)) {
    if (m.index > from) parts.push({ code: false, text: text.slice(from, m.index) });
    const inner = m[2]!;
    // One space on each side lets the code itself begin or end with a backtick.
    const padded = inner.startsWith(" ") && inner.endsWith(" ") && inner.trim() !== "";
    parts.push({ code: true, text: padded ? inner.slice(1, -1) : inner });
    from = m.index + m[0].length;
  }
  if (from < text.length) parts.push({ code: false, text: text.slice(from) });
  return parts;
}

export const CodeText = ({ text }: { text: string }) => (
  <>
    {splitCode(text).map((p, i) => (p.code ? <code key={i} className="rounded bg-panel-2 px-1 font-mono text-2xs text-fg">{p.text}</code> : <Fragment key={i}>{p.text}</Fragment>))}
  </>
);
