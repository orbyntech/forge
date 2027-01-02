// Makes the whole text of a session safe to show in a smaller window.
import type { Terminal } from "@xterm/xterm";

/** The last line on the screen that has text, counted from 1. */
function lastLine(t: Terminal): number {
  const b = t.buffer.normal;
  for (let row = t.rows; row > 1; row--) if (b.getLine(b.baseY + row - 1)?.translateToString(true)) return row;
  return 1;
}

/**
 * Leaves the screen of a program and puts the cursor on the last line. A
 * terminal that gets fewer rows drops the lines below its cursor, and a
 * session can end with the cursor anywhere: that would cut off its end.
 */
export async function keepEnd(t: Terminal): Promise<void> {
  const write = (s: string) => new Promise<void>((done) => t.write(s, done));
  // Not 1049, which also moves the cursor to where it was saved before.
  await write("\x1b[?1047l");
  // Rows count from the top of the screen, whatever the session set (origin mode, a scroll region).
  await write(`\x1b[?6l\x1b[r\x1b[${lastLine(t)};1H`);
}
