// When each part of a recording is shown. `forge sessions replay` keeps the
// same pace (commands/sessions/pace.rs in the CLI): change both.
import type { Cast } from "./cast";

/** One line of output: about 3 lines a second. */
const LINE = 300;
/** Output that came in one go takes no longer than this, however long it is. */
const OUTPUT = 20_000;
/** Longest wait when nothing happened. */
const PAUSE = 1_000;
/** Parts closer than this came in one go. */
const TOGETHER = 100;

/** The program puts text at places of its own, as `top` does: line by line says nothing there. `clear` is no such program. */
// eslint-disable-next-line no-control-regex -- escape sequences start with one
const DRAWS = /\x1b\[\d*(?:;\d*)?H(?!\x1b\[[23]?J)/;
// eslint-disable-next-line no-control-regex -- see above
const WHOLE_SCREEN = /\x1b\[\?(?:1049|1047|47)([hl])/g;

/** Whether a program has the whole screen after `text`, when `before` says so before it. */
const wholeAfter = (text: string, before: boolean): boolean => {
  const last = [...text.matchAll(WHOLE_SCREEN)].at(-1);
  return last ? last[1] === "h" : before;
};

/** As it happened, in ms from the start. */
export const realTimes = (cast: Cast): number[] => cast.events.map((e) => e.at);

/** The same pace for every session: lines come one after the other, and nobody waits long. */
export function evenTimes({ events }: Cast): number[] {
  const times: number[] = [];
  let [at, before, whole] = [0, 0, false];
  // The next text starts a line, which takes its time.
  let fresh = true;

  for (let i = 0; i < events.length; ) {
    let end = i + 1;
    while (end < events.length && events[end]!.at - events[end - 1]!.at < TOGETHER) end++;

    let [lines, draws] = [0, whole];
    for (let k = i; k < end; k++) {
      const e = events[k]!;
      if (!("text" in e)) continue;
      if (e.text.endsWith("\n")) lines++;
      whole = wholeAfter(e.text, whole);
      draws ||= whole || DRAWS.test(e.text);
    }
    const line = draws ? 0 : Math.min(LINE, OUTPUT / Math.max(lines, 1));

    for (; i < end; i++) {
      const e = events[i]!;
      const wait = Math.min(e.at - before, PAUSE);
      before = e.at;
      at += "text" in e && fresh ? Math.max(wait, line) : wait;
      times.push(at);
      if ("text" in e) fresh = e.text.endsWith("\n");
    }
  }
  return times;
}

/** Whether a program took the whole screen: what it drew is not in the text. */
export const tookScreen = (cast: Cast): boolean => cast.events.some((e) => "text" in e && wholeAfter(e.text, false));
