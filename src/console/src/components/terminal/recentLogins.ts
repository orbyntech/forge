// The accounts used last on each node, kept in this browser.
import { readJsonPref, writeJsonPref } from "../../app/prefs";

const RECENT_KEY = (id: string) => `forge-term-recent:${id}`;

export function recentLogins(nodeId: string): string[] {
  const v = readJsonPref<unknown>(RECENT_KEY(nodeId), []);
  return Array.isArray(v) ? v.filter((x): x is string => typeof x === "string").slice(0, 8) : [];
}

export function rememberLogin(nodeId: string, login: string) {
  writeJsonPref(RECENT_KEY(nodeId), [login, ...recentLogins(nodeId).filter((l) => l !== login)].slice(0, 8));
}
