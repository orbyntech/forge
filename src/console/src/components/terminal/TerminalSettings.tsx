// Colours, font size and copying of terminals, kept in this browser.
import { usePrefs } from "../../app/prefs";
import { useTerminals } from "../../app/terminals";
import { Field, Modal } from "../ui";
import { TERM_THEMES, termColors } from "./themes";

export function TerminalSettings({ open, onOpenChange }: { open: boolean; onOpenChange(o: boolean): void }) {
  const { prefs, setPrefs } = useTerminals();
  const { theme, consoleTheme, setConsoleTheme } = usePrefs();
  return (
    <Modal open={open} onOpenChange={onOpenChange} title="Terminal settings" description="Saved in this browser.">
      <div className="space-y-4">
        <Field label="Log consoles" hint="Matches the app theme when the page opens; a change here lasts until you reload. Terminals use the colour scheme below.">
          <div className="grid grid-cols-2 gap-2" role="radiogroup" aria-label="Log console colours">
            {(
              [
                ["dark", "Dark", "Light text on a dark background"],
                ["light", "Light", "Dark text on a light background"],
              ] as const
            ).map(([id, label, body]) => (
              <button
                key={id}
                type="button"
                role="radio"
                aria-checked={consoleTheme === id}
                onClick={() => setConsoleTheme(id)}
                className={`flex items-center gap-2 rounded-lg border p-2 text-left text-xs ${consoleTheme === id ? "border-accent ring-1 ring-accent/40" : "border-line hover:border-accent/50"}`}
              >
                <span className={`grid h-7 w-10 shrink-0 place-items-center rounded font-mono text-[10px] ${id === "dark" ? "bg-term text-term-fg" : "border border-line bg-white text-[#0f172a]"}`}>abc</span>
                <span className="min-w-0">
                  <span className="block font-medium">{label}</span>
                  <span className="block text-faint">{body}</span>
                </span>
              </button>
            ))}
          </div>
        </Field>
        <Field label="Colour scheme">
          <div className="grid grid-cols-2 gap-2">
            {TERM_THEMES.map((th) => (
              <button
                key={th.id}
                onClick={() => setPrefs({ themeId: th.id })}
                className={`rounded-lg border p-2 text-left text-xs ${prefs.themeId === th.id ? "border-accent ring-1 ring-accent/40" : "border-line hover:border-accent/50"}`}
              >
                <div className="mb-1.5 rounded px-2 py-1.5 font-mono" style={{ background: termColors(th.id, theme).background, color: termColors(th.id, theme).foreground }}>
                  <span style={{ color: th.theme.green }}>forgeops</span>@node:~$ <span style={{ color: th.theme.cyan }}>ls</span>
                </div>
                {th.label}
              </button>
            ))}
          </div>
        </Field>
        <Field label={`Font size: ${prefs.fontSize}px`}>
          <input type="range" min={10} max={24} value={prefs.fontSize} onChange={(e) => setPrefs({ fontSize: Number(e.target.value) })} className="w-full accent-[var(--color-accent)]" />
        </Field>
        <label className="flex items-center gap-2 text-sm-dense">
          <input type="checkbox" checked={prefs.copyOnSelect} onChange={(e) => setPrefs({ copyOnSelect: e.target.checked })} />
          Copy text to the clipboard when selected (Ctrl+C with a selection and right-click also copy)
        </label>
      </div>
    </Modal>
  );
}
