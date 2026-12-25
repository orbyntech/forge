/** A release's notes, split for reading in the console. */
interface SplitNotes {
  /** What the release is about; empty when nobody wrote it. */
  about: string;
  /** Install commands, the file list and how to verify: for a manual install. */
  manual: string;
}

/**
 * Splits GitHub release notes at the sections `release-notes.sh` generates
 * for people who install by hand; the console updates by itself.
 */
export function splitNotes(notes: string): SplitNotes {
  const text = notes.replace(/\r\n/g, "\n").trim();
  const at = text.search(/^## (Install|Files|Verify)[ \t]*$/m);
  const about = (at < 0 ? text : text.slice(0, at)).trim();

  return {
    // Without the line the script writes when a release has no highlights.
    about: about.replace(/^Orbyn Forge \d[\w.+-]*\.?$/m, "").trim(),
    manual: at < 0 ? "" : text.slice(at).trim(),
  };
}
