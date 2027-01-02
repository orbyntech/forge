// "Try a command": what the rules would say (D-336). Nothing runs.
import { FlaskConical, Loader2 } from "lucide-react";

import { useServerLogins, useServers, useUsers } from "../../api/hooks";
import { type RuleVerdict, useTestRules } from "../../api/remoteRules";
import { nodeName } from "../../api/types";
import { loginOf } from "../../api/users";
import { errorText } from "../../app/toast";
import { sentence } from "../../lib/format";
import { useForm } from "../../lib/useForm";
import { CodeText } from "../CodeText";
import { Input, Select, Switch } from "../ui";
import { Card } from "../ui/forge";
import { ResultPill } from "./parts";
import { type TryForm, tryBody, tryProblem, verdictText } from "./rules";

export function TryCommand() {
  const [form, set] = useForm<TryForm>({ server: "", account: "", user: "", what: "command", command: "", container: false, allRules: false });
  const nodes = (useServers().data ?? []).filter((n) => n.status !== "revoked");
  const people = (useUsers().data ?? []).filter((u) => !u.disabled);
  const logins = useServerLogins(form.server || undefined).data;
  const known = [...new Set([...(logins?.saved ?? logins?.logins ?? []), ...(logins?.discovered ?? [])])];
  const test = useTestRules();
  const problem = tryProblem(form);
  const body = tryBody(form);
  // An answer belongs to the question it was asked for.
  const current = JSON.stringify(test.variables) === JSON.stringify(body);

  return (
    <Card title="Try a command" sub="What the rules say about it now. Nothing runs.">
      <form
        className="space-y-3"
        onSubmit={(e) => {
          e.preventDefault();
          if (!problem) test.mutate(body);
        }}
      >
        <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
          <Select aria-label="Node" value={form.server} onChange={(e) => set({ server: e.target.value, account: "" })}>
            <option value="">Choose a node…</option>
            {nodes.map((n) => (
              <option key={n.id} value={n.id}>
                {nodeName(n)}
              </option>
            ))}
          </Select>
          <Input
            aria-label="Account on the node"
            className="font-mono"
            placeholder={form.container ? "The container's own user" : "Account, such as deploy"}
            autoCapitalize="none"
            spellCheck={false}
            list="try-accounts"
            disabled={form.container}
            value={form.container ? "" : form.account}
            onChange={(e) => set({ account: e.target.value })}
          />
          <datalist id="try-accounts">
            {known.map((a) => (
              <option key={a} value={a} />
            ))}
          </datalist>
          <Select aria-label="For whom" value={form.user} onChange={(e) => set({ user: e.target.value })}>
            <option value="">For you</option>
            {people.map((u) => (
              <option key={u.id} value={u.id}>
                For {u.display_name || loginOf(u)}
              </option>
            ))}
          </Select>
        </div>
        <div className="flex min-w-0 flex-wrap items-center gap-2 sm:flex-nowrap">
          <div className="seg shrink-0" role="group" aria-label="What to try">
            {(["command", "shell"] as const).map((w) => (
              <button key={w} type="button" className={form.what === w ? "on" : ""} aria-pressed={form.what === w} onClick={() => set({ what: w })}>
                {w === "command" ? "Command" : "Shell"}
              </button>
            ))}
          </div>
          <Input
            aria-label="Command"
            className="min-w-0 flex-1 basis-56 font-mono text-xs"
            placeholder={form.what === "shell" ? "A shell, without a command" : "sudo systemctl restart nginx"}
            autoCapitalize="none"
            autoCorrect="off"
            spellCheck={false}
            disabled={form.what === "shell"}
            value={form.what === "shell" ? "" : form.command}
            onChange={(e) => set({ command: e.target.value })}
          />
          <button type="submit" className="btn pri shrink-0" disabled={!!problem || test.isPending} title={problem ?? undefined}>
            {test.isPending ? <Loader2 className="i animate-spin" /> : <FlaskConical className="i" />}
            Try it
          </button>
        </div>
        <div className="flex flex-wrap gap-x-5 gap-y-1.5">
          <Switch checked={form.allRules} onChange={(allRules) => set({ allRules })} label="As if every rule was switched on" />
          <Switch checked={form.container} onChange={(container) => set({ container })} label="In a container" />
        </div>
      </form>
      {current && test.isError && (
        <p role="alert" className="mt-3 rounded-md bg-bad-soft px-3 py-2 text-sm-dense text-bad">
          {sentence(errorText(test.error))}
        </p>
      )}
      {current && test.data && <Verdict v={test.data} command={form.what === "command"} />}
    </Card>
  );
}

function Verdict({ v, command }: { v: RuleVerdict; command: boolean }) {
  return (
    <div role="status" className="mt-3 space-y-2 border-t border-line pt-3 text-sm-dense">
      <p className="flex min-w-0 flex-wrap items-center gap-2">
        <ResultPill result={v.result} approvers={v.approvers} />
        <span>{verdictText(v)}</span>
      </p>
      {v.matched.length > 0 && (
        <ul aria-label="Rules that match" className="space-y-1">
          {v.matched.map((m, i) => (
            <li key={m.id || i} className="flex min-w-0 items-center gap-2 text-xs">
              <ResultPill result={m.result} />
              <span className="min-w-0 truncate" title={m.name}>
                {m.name}
              </span>
            </li>
          ))}
        </ul>
      )}
      {command && (
        <p className="text-xs text-muted">
          Programs found: {v.programs.length ? <span className="font-mono text-fg [overflow-wrap:anywhere]">{v.programs.join(", ")}</span> : "none"}
        </p>
      )}
      {v.unknown && (
        <p className="text-xs text-warn">
          Forge cannot be sure what it does: <CodeText text={v.unknown.trim()} />. A rule for commands no other rule names holds it too, unless a rule allows this exact line.
        </p>
      )}
    </div>
  );
}
