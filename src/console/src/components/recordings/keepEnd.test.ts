import { Terminal } from "@xterm/xterm";
import { describe, expect, it } from "vitest";

import { keepEnd } from "./keepEnd";

const LINES = Array.from({ length: 200 }, (_, i) => `${i + 1}`);
const END = ["$ exit", "logout"];

const textOf = (t: Terminal) => {
  const b = t.buffer.normal;
  return Array.from({ length: b.length }, (_, i) => b.getLine(i)!.translateToString(true));
};

/** The text of a session recorded with 24 rows, in a window with 10. */
async function shown(output: string) {
  const t = new Terminal({ rows: 24, cols: 80, allowProposedApi: true, scrollback: 1_000 });
  await new Promise<void>((done) => t.write(output, done));
  await keepEnd(t);
  t.resize(80, 10);
  const text = textOf(t).join("\n").trimEnd().split("\n");
  t.dispose();
  return text;
}

describe("the end of a session", () => {
  const all = [...LINES, ...END];
  const output = `${all.join("\r\n")}\r\n`;

  it.each([
    ["ends below its last line", output],
    ["ends with the cursor at the top", `${output}\x1b[H`],
    ["ends with a saved cursor", `\x1b7${output}`],
    ["ends in vi", `${output}\x1b[?1049h\x1b[Hfile`],
    ["ran a program that left the cursor at the top", `${output}\x1b[?47h\x1b[Hfile\x1b[?47l`],
    ["ends with a scroll region and origin mode", `${output}\x1b[3;8r\x1b[?6h`],
  ])("is kept when it %s", async (_, text) => {
    expect(await shown(text)).toEqual(all);
  });

  it("keeps a session that is shorter than the window", async () => {
    expect(await shown("$ ls\r\na\r\n")).toEqual(["$ ls", "a"]);
    expect(await shown("")).toEqual([""]);
  });
});
