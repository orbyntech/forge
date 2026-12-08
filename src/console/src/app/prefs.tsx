import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from "react";

export type Theme = "light" | "dark";
/** Colours of log and output consoles (not SSH terminals, which have their own scheme). */
export type ConsoleTheme = "dark" | "light";

interface Prefs {
  theme: Theme;
  toggleTheme: () => void;
  /** Optional environment filter applied to infrastructure views. */
  environment?: string;
  setEnvironment: (id?: string) => void;
  sidebarCollapsed: boolean;
  toggleSidebar: () => void;
  consoleTheme: ConsoleTheme;
  setConsoleTheme: (t: ConsoleTheme) => void;
}

const Ctx = createContext<Prefs | null>(null);

/**
 * The raw stored value of a per-browser preference, or null when it is unset
 * or storage is unavailable (private mode, blocked cookies).
 */
export function readPref(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

/** Stores a per-browser preference; when storage is unavailable it just isn't remembered. */
export function writePref(key: string, raw: string) {
  try {
    localStorage.setItem(key, raw);
  } catch {
    /* storage unavailable: the preference just isn't remembered */
  }
}

/** A stored JSON preference; anything unreadable is the fallback. */
export function readJsonPref<T>(key: string, fallback: T): T {
  const v = readPref(key);
  if (v === null) return fallback;
  try {
    return JSON.parse(v) as T;
  } catch {
    return fallback;
  }
}

export const writeJsonPref = (key: string, value: unknown) => writePref(key, JSON.stringify(value));

/**
 * A per-browser preference as state. `decode` turns the stored text (null
 * when unset, or anything an older console wrote) into a valid value;
 * `encode` is what gets stored.
 */
export function usePref<T>(key: string, decode: (raw: string | null) => T, encode: (v: T) => string = String): [T, (v: T) => void] {
  const [value, setValue] = useState<T>(() => decode(readPref(key)));
  const set = useCallback(
    (v: T) => {
      setValue(v);
      writePref(key, encode(v));
    },
    [key, encode],
  );
  return [value, set];
}

/** Per-browser UI preferences. Light theme is the default. */
export function PrefsProvider({ children }: { children: ReactNode }) {
  const [theme, setTheme] = useState<Theme>(() => readJsonPref<Theme>("forge.theme", "light"));
  const [environment, setEnvironment] = useState<string | undefined>(undefined);
  const [sidebarCollapsed, setCollapsed] = useState(() => readJsonPref("forge.sidebar", false));
  // Log consoles follow the app theme on every page load; the console toggle
  // overrides it for this visit only and is not saved. Switching the app theme
  // drops the override so both match again.
  const [consoleOverride, setConsoleTheme] = useState<ConsoleTheme>();
  const consoleTheme: ConsoleTheme = consoleOverride ?? theme;

  useEffect(() => {
    document.documentElement.dataset.console = consoleTheme;
  }, [consoleTheme]);

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    writeJsonPref("forge.theme", theme);
  }, [theme]);

  const toggleTheme = useCallback(() => {
    setTheme((t) => (t === "light" ? "dark" : "light"));
    setConsoleTheme(undefined);
  }, []);
  const toggleSidebar = useCallback(
    () =>
      setCollapsed((c) => {
        writeJsonPref("forge.sidebar", !c);
        return !c;
      }),
    [],
  );

  const value = useMemo(
    () => ({ theme, toggleTheme, environment, setEnvironment, sidebarCollapsed, toggleSidebar, consoleTheme, setConsoleTheme }),
    [theme, toggleTheme, environment, sidebarCollapsed, toggleSidebar, consoleTheme],
  );
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}

export function usePrefs(): Prefs {
  const c = useContext(Ctx);
  if (!c) throw new Error("usePrefs outside PrefsProvider");
  return c;
}
