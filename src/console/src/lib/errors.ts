/** Formats any thrown value as text, for a toast or an inline error. */
export const errorText = (e: unknown) => (e instanceof Error ? e.message : String(e));
