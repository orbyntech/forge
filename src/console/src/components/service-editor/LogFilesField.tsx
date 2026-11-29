import type { ServiceInput } from "../../api/types";
import { Mono } from "../ui";

/** Mirrors forge_catalog::apps::valid_log_file_pattern (the server is authoritative). */
export const LOG_FILE_RE = /^\/(?:[^*?[\n\r/]+\/)*[^/\n\r[]+$/;

/** Log files the node tails for the service (`log_files`), one pattern per line. */
export function LogFilesField({ value, set, home }: { value: ServiceInput; set: (p: Partial<ServiceInput>) => void; home: string }) {
  const files = value.log_files ?? [];
  const bad = files.filter((f) => !LOG_FILE_RE.test(f) || f.split("/").includes(".."));
  return (
    <div className="mt-4 border-t border-line pt-3">
      <label className="block text-xs font-medium" htmlFor="log-files">
        Log files
      </label>
      <p className="mb-1.5 text-xs text-faint">
        Files the node reads into Logs, one per line; <Mono>*</Mono> and <Mono>?</Mono> in the file name only. Only files inside <Mono>{home || "the service's folder"}</Mono> or one of its bind mounts are read. Rotated files are followed.
      </p>
      <textarea
        id="log-files"
        rows={Math.max(2, files.length + 1)}
        className="w-full rounded-md border border-line bg-panel px-2 py-1 font-mono text-xs"
        placeholder={`${home || "/srv/forge/apps/<environment>/<service>"}/logs/*.log`}
        spellCheck={false}
        value={files.join("\n")}
        aria-invalid={bad.length > 0 || undefined}
        onChange={(e) => set({ log_files: e.target.value.split("\n").map((l) => l.trim()).filter(Boolean) })}
      />
      {bad.length > 0 && <p className="mt-1 text-xs text-bad">Not a valid pattern: {bad.join(", ")}</p>}
    </div>
  );
}
