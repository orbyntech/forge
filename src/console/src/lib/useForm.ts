// Form state as one object: `set` merges a partial update, so a new field
// needs one entry in the initial value and nothing else.
import { useCallback, useState } from "react";

/** One state object for a form and a merging setter. */
export function useForm<T extends object>(initial: T | (() => T)) {
  const [form, setForm] = useState<T>(initial);
  const set = useCallback((patch: Partial<T>) => setForm((f) => ({ ...f, ...patch })), []);

  return [form, set] as const;
}
