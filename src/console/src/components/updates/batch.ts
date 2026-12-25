/** The nodes updated at a time, within what the server takes. */
export const clampBatch = (n: number) => (Number.isFinite(n) ? Math.min(100, Math.max(1, Math.round(n))) : 1);
