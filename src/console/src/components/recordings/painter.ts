// Draws a recording on a terminal, forwards and backwards. One loop writes at
// a time and waits for the terminal, which drops data that comes too fast.
import type { Cast, CastSize } from "./cast";

/** The part of xterm it needs. */
export interface Screen {
  write(data: string, done: () => void): void;
  resize(cols: number, rows: number): void;
  reset(): void;
}

/** Characters in one write: seeking stays quick, and can still be changed on the way. */
const ONE_WRITE = 200_000;
/** Ends an escape sequence that was cut in the middle, so that a reset starts clean. */
const CANCEL = "\x18";

export class Painter {
  private shown = 0;
  private wanted = 0;
  private running: Promise<void> | null = null;
  private stopped = false;

  constructor(
    private readonly screen: Screen,
    private readonly cast: Cast,
    /** Told when it falls behind, and when it is there. */
    private readonly onBehind?: (behind: boolean) => void,
  ) {
    this.resize(cast.size);
  }

  /** Shows the first `count` events; done when they are drawn. */
  show(count: number): Promise<void> {
    this.wanted = Math.min(Math.max(count, 0), this.cast.events.length);
    if (!this.running && this.shown !== this.wanted) this.running = this.run();
    return this.running ?? Promise.resolve();
  }

  stop(): void {
    this.stopped = true;
  }

  private resize({ cols, rows }: CastSize) {
    this.screen.resize(cols, rows);
  }

  private write(text: string): Promise<void> {
    return new Promise((done) => this.screen.write(text, done));
  }

  private async run() {
    const started = performance.now();
    let behind = false;
    while (!this.stopped && this.shown !== this.wanted) {
      if (this.wanted < this.shown) {
        await this.write(CANCEL);
        if (this.stopped) break;
        this.screen.reset();
        this.resize(this.cast.size);
        this.shown = 0;
        continue;
      }
      const { text, size, next } = this.next();
      if (text) await this.write(text);
      if (this.stopped) break;
      if (size) this.resize(size);
      this.shown = next;
      if (!behind && performance.now() - started > 300) this.onBehind?.((behind = true));
    }
    this.running = null;
    if (behind && !this.stopped) this.onBehind?.(false);
  }

  /** The output up to the next size, the wanted event or a full write. */
  private next(): { text: string; size?: CastSize; next: number } {
    let text = "";
    let i = this.shown;
    while (i < this.wanted && text.length < ONE_WRITE) {
      const e = this.cast.events[i++]!;
      if ("size" in e) return { text, size: e.size, next: i };
      text += e.text;
    }
    return { text, next: i };
  }
}
