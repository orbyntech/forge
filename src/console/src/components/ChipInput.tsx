// A list of short names typed as chips: Enter, a comma or leaving the field
// adds what was typed, Backspace in the empty field takes the last one back.
import { Plus, X } from "lucide-react";
import { useState } from "react";

interface ChipInputProps {
  id?: string;
  label: string;
  values: string[];
  onChange: (next: string[]) => void;
  /** Splits typed or pasted text into values. */
  split: (text: string) => string[];
  /** What is wrong with a value, or `null`. */
  problem: (value: string) => string | null;
  /** Offered under the field while they are not in the list. */
  suggestions?: string[];
  placeholder?: string;
  /** Shown under the field when nothing is wrong. */
  help?: string;
}

export function ChipInput({ id, label, values, onChange, split, problem, suggestions = [], placeholder, help }: ChipInputProps) {
  const [draft, setDraft] = useState("");
  const [error, setError] = useState<string | null>(null);

  const add = (text: string) => {
    const parts = split(text);
    const wrong = parts.filter((p) => problem(p));
    const fresh = parts.filter((p) => !problem(p));
    if (fresh.length) onChange([...new Set([...values, ...fresh])]);
    // What does not work stays in the field, to be corrected.
    setDraft(wrong.join(" "));
    setError(wrong[0] ? problem(wrong[0]) : null);
  };
  const remove = (v: string) => onChange(values.filter((x) => x !== v));
  const offered = suggestions.filter((s) => !values.includes(s));

  return (
    <div className="grid min-w-0 gap-1.5">
      <div className="flex min-h-[34px] min-w-0 flex-wrap items-center gap-1 rounded-[9px] border border-line bg-panel px-1.5 py-1 focus-within:border-accent">
        {values.map((v) => (
          <span key={v} className="inline-flex h-6 max-w-full min-w-0 items-center gap-1 rounded border border-line bg-panel-2 pl-1.5 font-mono text-xs">
            <span className="truncate" title={v}>
              {v}
            </span>
            <button type="button" aria-label={`Remove ${v}`} onClick={() => remove(v)} className="grid h-full w-5 shrink-0 place-items-center text-muted hover:text-bad focus-visible:outline-2 focus-visible:outline-accent">
              <X className="size-3" />
            </button>
          </span>
        ))}
        <input
          id={id}
          data-bare
          aria-label={label}
          aria-invalid={!!error}
          autoCapitalize="none"
          autoCorrect="off"
          autoComplete="off"
          spellCheck={false}
          value={draft}
          placeholder={values.length ? undefined : placeholder}
          className="h-6 min-w-24 flex-1 bg-transparent px-1 font-mono text-xs outline-none placeholder:text-faint"
          onChange={(e) => {
            const v = e.target.value;
            if (/[\s,]/.test(v)) add(v);
            else {
              setDraft(v);
              setError(null);
            }
          }}
          onBlur={() => draft && add(draft)}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              if (draft) add(draft);
            } else if (e.key === "Backspace" && !draft && values.length) {
              remove(values[values.length - 1]!);
            }
          }}
        />
      </div>
      {offered.length > 0 && (
        <div className="flex max-h-20 flex-wrap gap-1 overflow-y-auto">
          {offered.map((s) => (
            <button
              key={s}
              type="button"
              onClick={() => add(s)}
              aria-label={`Add ${s}`}
              className="inline-flex h-6 items-center gap-0.5 rounded-full border border-dashed border-line-strong px-2 font-mono text-2xs text-muted hover:border-accent hover:bg-accent-soft hover:text-accent focus-visible:outline-2 focus-visible:outline-accent"
            >
              <Plus className="size-3" /> {s}
            </button>
          ))}
        </div>
      )}
      {(error || help) && <span className={error ? "xs t-bad" : "help"}>{error ?? help}</span>}
    </div>
  );
}
