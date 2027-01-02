// Monaco (the VS Code editor) for the file explorer and for code fields in
// forms. Loaded lazily (React.lazy), so the console's main bundle stays small;
// everything is bundled locally for air-gapped installs.
import { useEffect, useRef } from "react";

import type { Language } from "./lang";
import { BASE, followTheme, monaco, monacoLanguage } from "./monaco";

export { LANGUAGES, type Language, detectLanguage } from "./lang";

/** A Monaco editor; `value` is read once per `docKey` (reload/open). */
export function CodeEditor({
  value,
  docKey,
  lang,
  readOnly,
  wrap,
  minimap = true,
  onChange,
  onSave,
}: {
  value: string;
  docKey: string;
  lang: Language;
  readOnly: boolean;
  wrap: boolean;
  /** Show the overview minimap (off for narrow, embedded viewers). */
  minimap?: boolean;
  onChange: (v: string) => void;
  onSave?: () => void;
}) {
  const host = useRef<HTMLDivElement>(null);
  const ed = useRef<monaco.editor.IStandaloneCodeEditor | null>(null);
  const cb = useRef({ onChange, onSave });
  cb.current = { onChange, onSave };

  useEffect(() => {
    if (!host.current) return;
    followTheme();
    const e = monaco.editor.create(host.current, { ...BASE, value, language: monacoLanguage(lang), readOnly, wordWrap: wrap ? "on" : "off", minimap: { enabled: minimap } });
    e.addCommand(monaco.KeyMod.CtrlCmd | monaco.KeyCode.KeyS, () => cb.current.onSave?.());
    const sub = e.onDidChangeModelContent(() => cb.current.onChange(e.getValue()));
    ed.current = e;
    return () => {
      sub.dispose();
      e.getModel()?.dispose();
      e.dispose();
      ed.current = null;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- a new document or read-only switch builds a new editor; the rest sync below
  }, [docKey, readOnly, minimap]);

  useEffect(() => {
    const m = ed.current?.getModel();
    if (m) monaco.editor.setModelLanguage(m, monacoLanguage(lang));
  }, [lang, docKey, readOnly]);
  useEffect(() => {
    ed.current?.updateOptions({ wordWrap: wrap ? "on" : "off" });
  }, [wrap]);

  return <div ref={host} className="h-full min-h-0 overflow-hidden" />;
}

/** Options of a form field edited as code (see `CodeField`). */
export interface CodeFieldProps {
  value: string;
  onChange: (v: string) => void;
  lang: Language;
  id?: string;
  "aria-label"?: string;
  placeholder?: string;
  onBlur?: () => void;
  /** Ctrl+Enter (Cmd+Enter), with the text at that moment: `value` may be a render behind. */
  onSubmit?: (text: string) => void;
  invalid?: boolean;
  readOnly?: boolean;
  /** Visible lines: it grows from `minLines` up to `maxLines`, then scrolls. */
  minLines?: number;
  maxLines?: number;
  /** Line numbers and folding; on by default from six minimum lines. */
  gutter?: boolean;
  /** Soft-wrap long lines (default on). */
  wrap?: boolean;
  /** Problems shown as squiggles on their line (1-based), with the message on hover. */
  diagnostics?: Diagnostic[];
}

/** A problem on one line of a code field. */
export interface Diagnostic {
  line: number;
  message: string;
  severity?: "error" | "warning";
}

const LINE = BASE.lineHeight ?? 19;
const PAD = 8;

/**
 * A controlled code input for forms: Monaco with syntax highlighting and
 * find (Ctrl+F). It grows with its content and follows `value` when it
 * changes from outside (the form, an import, discard).
 */
export function CodeField({ value, onChange, lang, id, placeholder, onBlur, onSubmit, invalid = false, readOnly = false, minLines = 3, maxLines = 30, gutter, wrap = true, diagnostics, "aria-label": label }: CodeFieldProps) {
  const host = useRef<HTMLDivElement>(null);
  const ed = useRef<monaco.editor.IStandaloneCodeEditor | null>(null);
  const cb = useRef({ onChange, onBlur, onSubmit });
  cb.current = { onChange, onBlur, onSubmit };
  /** Texts reported to `onChange` that have not come back as `value` yet. */
  const sent = useRef<string[]>([]);
  /** Set while `value` replaces the text: that is not an edit to report. */
  const outside = useRef(false);
  const numbers = gutter ?? minLines >= 6;

  useEffect(() => {
    const el = host.current;
    if (!el) return;
    followTheme();
    const e = monaco.editor.create(el, {
      ...BASE,
      value,
      language: monacoLanguage(lang),
      readOnly,
      placeholder,
      ariaLabel: label,
      lineNumbers: numbers ? "on" : "off",
      folding: numbers,
      glyphMargin: false,
      lineDecorationsWidth: numbers ? 8 : 6,
      lineNumbersMinChars: 3,
      minimap: { enabled: false },
      overviewRulerLanes: 0,
      hideCursorInOverviewRuler: true,
      renderLineHighlight: "line",
      scrollbar: { alwaysConsumeMouseWheel: false, verticalScrollbarSize: 10, horizontalScrollbarSize: 10 },
      padding: { top: PAD / 2, bottom: PAD / 2 },
      wordWrap: wrap ? "on" : "off",
      domReadOnly: readOnly,
      renderValidationDecorations: "on",
    });
    // Only when used: otherwise Ctrl+Enter keeps inserting a line below.
    if (cb.current.onSubmit) e.addCommand(monaco.KeyMod.CtrlCmd | monaco.KeyCode.Enter, () => cb.current.onSubmit?.(e.getValue()));
    // Grow with the content between minLines and maxLines.
    const fit = () => {
      const h = Math.min(maxLines * LINE + PAD, Math.max(minLines * LINE + PAD, e.getContentHeight()));
      el.style.height = `${h}px`;
      e.layout();
    };
    fit();
    const subs = [
      e.onDidContentSizeChange(fit),
      e.onDidChangeModelContent(() => {
        if (outside.current) return;
        const text = e.getValue();
        sent.current.push(text);
        cb.current.onChange(text);
      }),
      e.onDidBlurEditorWidget(() => cb.current.onBlur?.()),
    ];
    if (id) e.getDomNode()?.querySelector("textarea")?.setAttribute("id", id);
    ed.current = e;
    return () => {
      for (const s of subs) s.dispose();
      e.getModel()?.dispose();
      e.dispose();
      ed.current = null;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- rebuilt only for options that shape the editor; `value` and `lang` sync below
  }, [readOnly, numbers, minLines, maxLines, placeholder, id, label]);

  useEffect(() => {
    ed.current?.updateOptions({ wordWrap: wrap ? "on" : "off" });
  }, [wrap, readOnly, numbers, minLines, maxLines, placeholder, id, label]);

  // Outside changes replace the text. One of the user's own edits coming back
  // does not, even when they have typed on since: that would undo the newer keys.
  useEffect(() => {
    const own = sent.current.lastIndexOf(value);
    if (own >= 0) {
      sent.current.splice(0, own + 1);
      return;
    }
    sent.current = [];
    const e = ed.current;
    if (!e || e.getValue() === value) return;
    outside.current = true;
    e.setValue(value);
    outside.current = false;
  }, [value]);
  useEffect(() => {
    const m = ed.current?.getModel();
    if (m) monaco.editor.setModelLanguage(m, monacoLanguage(lang));
  }, [lang, readOnly, numbers, minLines, maxLines, placeholder, id, label]);

  // Diagnostics become markers; they are set again whenever the text or the list changes.
  const marks = JSON.stringify(diagnostics ?? []);
  useEffect(() => {
    const m = ed.current?.getModel();
    if (!m) return;
    const last = m.getLineCount();
    const list = JSON.parse(marks) as Diagnostic[];
    monaco.editor.setModelMarkers(
      m,
      "forge",
      list.map((d) => {
        const line = Math.min(Math.max(1, d.line), last);
        return {
          startLineNumber: line,
          startColumn: m.getLineFirstNonWhitespaceColumn(line) || 1,
          endLineNumber: line,
          endColumn: m.getLineMaxColumn(line),
          message: d.message,
          severity: d.severity === "warning" ? monaco.MarkerSeverity.Warning : monaco.MarkerSeverity.Error,
        };
      }),
    );
  }, [marks, value, readOnly, numbers, minLines, maxLines, placeholder, id, label]);

  return (
    <div
      aria-invalid={invalid || undefined}
      className={`overflow-hidden rounded-md border transition-[border-color,box-shadow] focus-within:border-accent focus-within:shadow-[0_0_0_3px_color-mix(in_srgb,var(--color-accent)_18%,transparent)] ${invalid ? "border-bad" : "border-line"}`}
    >
      <div ref={host} style={{ height: minLines * LINE + PAD }} />
    </div>
  );
}

/** Width (px) from which the merge view puts the two versions side by side; narrower, one inline diff. */
const MERGE_SIDE_BY_SIDE_MIN = 900;

/**
 * The file as it is now on the node and your edit (editable); `onChange`
 * tracks the merge. Side by side (now left, read-only; yours right) from
 * `MERGE_SIDE_BY_SIDE_MIN` px, otherwise one inline diff. `onLayout` reports
 * which, so the explanation above can match.
 */
export function MergeEditor({ current, mine, lang, onChange, onLayout }: { current: string; mine: string; lang: Language; onChange: (v: string) => void; onLayout?: (sideBySide: boolean) => void }) {
  const host = useRef<HTMLDivElement>(null);
  const cb = useRef({ onChange, onLayout });
  cb.current = { onChange, onLayout };
  useEffect(() => {
    const el = host.current;
    if (!el) return;
    followTheme();
    const language = monacoLanguage(lang);
    const original = monaco.editor.createModel(current, language);
    const modified = monaco.editor.createModel(mine, language);
    // The layout is chosen here, not by Monaco's own fallback, so it is known.
    let side = el.clientWidth >= MERGE_SIDE_BY_SIDE_MIN;
    const d = monaco.editor.createDiffEditor(el, { ...BASE, originalEditable: false, renderSideBySide: side, useInlineViewWhenSpaceIsLimited: false });
    d.setModel({ original, modified });
    cb.current.onLayout?.(side);
    const sub = modified.onDidChangeContent(() => cb.current.onChange(modified.getValue()));
    const ro = new ResizeObserver(() => {
      const next = el.clientWidth >= MERGE_SIDE_BY_SIDE_MIN;
      if (next === side) return;
      side = next;
      d.updateOptions({ renderSideBySide: side });
      cb.current.onLayout?.(side);
    });
    ro.observe(el);
    return () => {
      ro.disconnect();
      sub.dispose();
      d.dispose();
      original.dispose();
      modified.dispose();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- the diff is rebuilt for new text; the callbacks are read through a ref
  }, [current, lang]);
  return <div ref={host} className="h-full min-h-0 overflow-hidden" />;
}

/**
 * A read-only before/after view: changed lines highlighted inline, long
 * unchanged runs folded. Fixed height; it scrolls.
 */
export function DiffField({ before, after, lang, height = 420, "aria-label": label }: { before: string; after: string; lang: Language; height?: number; "aria-label"?: string }) {
  const host = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!host.current) return;
    followTheme();
    const language = monacoLanguage(lang);
    const original = monaco.editor.createModel(before, language);
    const modified = monaco.editor.createModel(after, language);
    const d = monaco.editor.createDiffEditor(host.current, {
      ...BASE,
      readOnly: true,
      originalEditable: false,
      renderSideBySide: false,
      hideUnchangedRegions: { enabled: true, contextLineCount: 3, minimumLineCount: 6 },
      minimap: { enabled: false },
      renderOverviewRuler: false,
      ariaLabel: label,
      scrollbar: { alwaysConsumeMouseWheel: false, verticalScrollbarSize: 10, horizontalScrollbarSize: 10 },
    });
    d.setModel({ original, modified });
    return () => {
      d.dispose();
      original.dispose();
      modified.dispose();
    };
  }, [before, after, lang, label]);
  return (
    <div className="overflow-hidden rounded-md border border-line">
      <div ref={host} style={{ height }} />
    </div>
  );
}

export default CodeEditor;
