// The log search box: one line that grows with its text, coloured as you
// type, with suggestions of names, operators and values. Enter runs it,
// Shift+Enter starts a line, Tab takes the first suggestion.
import { AlertTriangle, AlignLeft, History, Loader2, Maximize2, Minimize2, Play, Search, X } from "lucide-react";
import { type KeyboardEvent, useId, useRef, useState } from "react";

import { useLogProperties, type LogFilter } from "../../api/logs";
import { usePref } from "../../app/prefs";
import { asPhrase, layout, type searchError, tokenize } from "../../lib/logQuery";
import { accept, type BuiltinValues, type Suggestion, type Suggestions, suggest } from "../../lib/logSuggest";

const MAX_RECENT = 8;
const readRecent = (raw: string | null): string[] => {
  try {
    const v: unknown = JSON.parse(raw ?? "[]");
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === "string").slice(0, MAX_RECENT) : [];
  } catch {
    return [];
  }
};

/** The text with its parts coloured, and the character a mistake is at underlined. */
function Coloured({ text, bad }: { text: string; bad?: number }) {
  const out = [];
  let at = 0;
  const plain = (from: number, to: number) => (bad !== undefined && bad >= from && bad < to ? <u key={`g${from}`}>{text.slice(from, to)}</u> : text.slice(from, to));
  for (const t of tokenize(text)) {
    if (t.from > at) out.push(plain(at, t.from));
    out.push(
      <span key={t.from} className={`q-${t.kind}${bad !== undefined && bad >= t.from && bad < t.to ? " q-bad" : ""}`}>
        {text.slice(t.from, t.to)}
      </span>,
    );
    at = t.to;
  }
  // The trailing character keeps the last empty line as high as the textarea's.
  return (
    <>
      {out}
      {text.slice(at)}
      {bad !== undefined && bad >= text.length && <u className="q-bad"> </u>}{" "}
    </>
  );
}

/** The draft follows the applied search; running one keeps the focus here, to correct or refine it. */
export function SearchEditor({
  value,
  filter,
  builtinValues,
  loading,
  error,
  onRun,
}: {
  value: string;
  /** The other filters: suggestions come from the events they select. */
  filter: LogFilter;
  builtinValues: BuiltinValues;
  loading: boolean;
  /** Why the applied search was refused. */
  error?: ReturnType<typeof searchError>;
  onRun: (q: string) => void;
}) {
  const [applied, setApplied] = useState(value);
  const [draft, setDraft] = useState(value);
  const [caret, setCaret] = useState(value.length);
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(-1);
  const [tall, setTall] = usePref("forge.logs.search.tall", (raw) => raw === "1", (v) => (v ? "1" : "0"));
  const [recent, setRecent] = usePref("forge.logs.search.recent", readRecent, JSON.stringify);
  const box = useRef<HTMLTextAreaElement>(null);
  const listId = useId();
  // Another search was applied, here or through the URL.
  if (value !== applied) {
    setApplied(value);
    setDraft(value);
    setCaret(value.length);
    setActive(-1);
  }
  const properties = useLogProperties(filter, open);

  const hints = open ? suggest(draft, caret, properties.data?.properties ?? [], { ...builtinValues, level: [...(builtinValues.level ?? []), ...(properties.data?.levels ?? [])] }) : undefined;
  const past = open && !draft.trim() ? recent : [];
  const count = (hints?.items.length ?? 0) + past.length;
  const at = active < count ? active : -1;
  const mistake = draft === value ? error : undefined;

  const write = (text: string, to: number) => {
    setDraft(text);
    setCaret(to);
    setActive(-1);
    // React sets the value first; the caret belongs behind what was inserted.
    requestAnimationFrame(() => {
      box.current?.focus();
      box.current?.setSelectionRange(to, to);
    });
  };
  const run = (text = draft) => {
    const q = text.trim();
    setOpen(false);
    setDraft(text);
    if (q) setRecent([q, ...recent.filter((r) => r !== q)].slice(0, MAX_RECENT));
    onRun(text);
  };
  const choose = (h: Suggestions, s: Suggestion) => {
    const next = accept(draft, h, s);
    write(next.text, next.caret);
  };
  const take = (i: number) => {
    if (i < past.length) return run(past[i]);
    const s = hints?.items[i - past.length];
    if (hints && s) choose(hints, s);
  };

  const onKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.nativeEvent.isComposing) return;
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      if (at >= 0) take(at);
      else run();
    } else if ((e.key === "ArrowDown" || e.key === "ArrowUp") && count > 0 && (at >= 0 || !draft.includes("\n"))) {
      e.preventDefault();
      setActive(e.key === "ArrowDown" ? (at + 1) % count : at <= 0 ? count - 1 : at - 1);
    } else if (e.key === "Tab" && !e.shiftKey && hints && draft.trim()) {
      e.preventDefault();
      take(Math.max(at, past.length));
    } else if (e.key === "Escape" && open) {
      e.preventDefault();
      setOpen(false);
    } else if (e.key === " " && e.ctrlKey) {
      e.preventDefault();
      setOpen(true);
    }
  };

  const option = (i: number, body: React.ReactNode, key: string) => (
    <li
      key={key}
      id={`${listId}-${i}`}
      role="option"
      aria-selected={i === at}
      ref={i === at ? (el) => el?.scrollIntoView({ block: "nearest" }) : undefined}
      // Keeps the focus, and with it the caret, in the text.
      onMouseDown={(e) => e.preventDefault()}
      onClick={() => take(i)}
    >
      {body}
    </li>
  );

  return (
    <div className={`seq-q ${tall ? "tall" : ""} ${mistake ? "wrong" : ""}`}>
      <form
        role="search"
        className="qbox"
        onSubmit={(e) => {
          e.preventDefault();
          run();
        }}
      >
        <span className="qic">{loading ? <Loader2 className="i animate-spin" /> : <Search className="i" />}</span>
        <div className="qscroll">
          <div className="qedit">
            <pre aria-hidden>
              <Coloured text={draft} bad={mistake?.at} />
            </pre>
            <textarea
              ref={box}
              rows={1}
              value={draft}
              data-bare
              spellCheck={false}
              autoCapitalize="off"
              autoComplete="off"
              placeholder="Find text, or write a condition: Customer = 'acme' AND Status >= 500"
              role="combobox"
              aria-label="Search events"
              aria-autocomplete="list"
              aria-expanded={count > 0}
              aria-controls={count > 0 ? listId : undefined}
              aria-activedescendant={at >= 0 ? `${listId}-${at}` : undefined}
              aria-invalid={!!mistake}
              onChange={(e) => {
                setDraft(e.target.value);
                setCaret(e.target.selectionStart);
                setActive(-1);
                setOpen(true);
              }}
              onSelect={(e) => setCaret(e.currentTarget.selectionStart)}
              onFocus={() => setOpen(true)}
              onBlur={() => setOpen(false)}
              onKeyDown={onKeyDown}
            />
          </div>
        </div>
        <span className="qbtns">
          {draft && (
            <button
              type="button"
              className="vbtn"
              aria-label="Clear the search"
              title="Clear"
              onClick={() => {
                write("", 0);
                onRun("");
              }}
            >
              <X className="i" />
            </button>
          )}
          {draft.trim().length > 40 && (
            <button type="button" className="vbtn" aria-label="Lay the search out over lines" title="One condition per line" onClick={() => write(layout(draft), layout(draft).length)}>
              <AlignLeft className="i" />
            </button>
          )}
          <button type="button" className="vbtn" aria-pressed={tall} aria-label={tall ? "Smaller search box" : "Larger search box"} title={tall ? "Smaller box" : "Larger box"} onClick={() => setTall(!tall)}>
            {tall ? <Minimize2 className="i" /> : <Maximize2 className="i" />}
          </button>
          <button type="submit" className="btn sm" title="Run (Enter)">
            <Play className="i" /> Run
          </button>
        </span>
      </form>
      {count > 0 && (
        <div className="qpop" onMouseDown={(e) => e.preventDefault()}>
          <ul id={listId} role="listbox" aria-label="Suggestions">
            {past.length > 0 && (
              <li role="presentation" className="qh">
                Recent searches
                <button type="button" className="linkbtn" onClick={() => setRecent([])}>
                  Forget
                </button>
              </li>
            )}
            {past.map((r, i) =>
              option(
                i,
                <>
                  <History className="i faint" />
                  <code className="ql">
                    <Coloured text={r} />
                  </code>
                </>,
                `r:${r}`,
              ),
            )}
            {hints && (
              <li role="presentation" className="qh">
                {hints.title}
                {properties.isFetching && !properties.data && <Loader2 className="i animate-spin" />}
              </li>
            )}
            {hints?.items.map((s, i) =>
              option(
                past.length + i,
                <>
                  <code className={`ql q-${s.kind === "value" ? "string" : s.kind}`}>{s.label}</code>
                  {s.detail && <span className="qd">{s.detail}</span>}
                </>,
                `${s.kind}:${s.label}`,
              ),
            )}
          </ul>
          <div className="qf">
            <span className="kbd">Tab</span> take <span className="kbd">↑↓</span> choose <span className="kbd">Enter</span> run <span className="kbd">Shift Enter</span> new line
          </div>
        </div>
      )}
      {mistake && (
        <p className="qerr" role="alert">
          <AlertTriangle className="i" />
          <span>
            {mistake.text} <span className="faint">(character {mistake.at + 1})</span>
          </span>
          <button type="button" className="linkbtn" onClick={() => run(asPhrase(value))}>
            Search for it as text
          </button>
        </p>
      )}
    </div>
  );
}
