// The explanation above the file editor's conflict view. Monaco shows the two
// versions side by side in a wide panel and as one inline diff in a narrow
// one (`MergeEditor` reports which), so the text names what is on screen.

/** What the conflict view shows, for the layout in use; `null` while it is not known yet. */
export function mergeNote(sideBySide: boolean | null): string {
  const lead = "The file changed on the node since you opened it.";
  if (sideBySide === null) return `${lead} Merge the two versions below, then save.`;
  if (sideBySide) return `${lead} Left: the file now (read-only). Right: your edit. Merge on the right, then save.`;
  return `${lead} Red lines are only in the file now, green lines only in your edit. Edit the merged text, then save.`;
}
