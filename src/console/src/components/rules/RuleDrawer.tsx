// Adds or changes a command rule (D-336). Mounts when open, so its first
// state is the reset (or the rule that is there).
import { ArrowRight } from "lucide-react";

import { useGroups, useMay } from "../../api/accessControl";
import { useUsers } from "../../api/hooks";
import { RULE_RESULTS, useSaveRule } from "../../api/remoteRules";
import { loginOf } from "../../api/users";
import { errorText, useToast } from "../../app/toast";
import { sentence } from "../../lib/format";
import { useForm } from "../../lib/useForm";
import { HoursFields } from "../access/HoursFields";
import { type ScopeIndex, ScopeLabel, ScopePicker } from "../access/scopes";
import { hoursText } from "../access/windows";
import { ChipInput } from "../ChipInput";
import { type CheckOption, CheckDropdown } from "../filters/CheckDropdown";
import { GRANT_SCOPES, accountProblem, splitAccounts } from "../team/loginGrants";
import { Foot } from "../team/UserDrawers";
import { Drawer, Input, Select, Switch } from "../ui";
import { MATCH_KINDS, MOST_APPROVERS, type MatchKind, RESULT, type RuleForm, emptyRuleForm, programProblem, ruleBody, ruleProblem, splitPrograms } from "./rules";

interface Props {
  /** Missing: a new rule. */
  id?: string;
  initial?: RuleForm;
  idx: ScopeIndex;
  onClose: () => void;
}

interface FieldsProps {
  form: RuleForm;
  set: (p: Partial<RuleForm>) => void;
}

export function RuleDrawer({ id, initial, idx, onClose }: Props) {
  const everywhere = idx.workspaceId ? `workspace:${idx.workspaceId}` : "";
  const [stored, set] = useForm<RuleForm>(() => initial ?? emptyRuleForm());
  // The workspace may be known only after the drawer opened.
  const form = stored.scope ? stored : { ...stored, scope: everywhere };
  const save = useSaveRule();
  const toast = useToast();
  const [kind = "", scopeId = ""] = form.scope.split(":");
  const may = useMay("remote.rules", form.scope);
  const problem = ruleProblem(form) ?? (may ? null : "Needs the right to manage command rules there (remote.rules)");

  return (
    <Drawer
      open
      onOpenChange={(o) => !o && !save.isPending && onClose()}
      title={id ? "Change command rule" : "New command rule"}
      sub="Checked before a command or a shell starts on a node"
      footer={<Foot form="command-rule" busy={save.isPending} label={id ? "Save rule" : "Add rule"} onCancel={onClose} disabled={!!problem} note={problem} />}
    >
      <form
        id="command-rule"
        onSubmit={(e) => {
          e.preventDefault();
          if (problem) return;
          save.mutate(
            { id, rule: ruleBody(form) },
            {
              onSuccess: () => {
                toast(id ? "Command rule saved" : "Command rule added");
                onClose();
              },
              onError: (err) => toast(sentence(errorText(err)), "error"),
            },
          );
        }}
      >
        <div className="field">
          <label htmlFor="cr-name">Name</label>
          <Input id="cr-name" value={form.name} onChange={(e) => set({ name: e.target.value })} placeholder="Restart a database" maxLength={80} />
          <span className="help">People whose command is held or blocked see it.</span>
          <Switch checked={form.enabled} onChange={(enabled) => set({ enabled })} label="Switched on" />
        </div>
        <MatchFields form={form} set={set} />
        <ResultFields form={form} set={set} />
        <div className="field">
          <Switch checked={form.keepOutput} onChange={(keepOutput) => set({ keepOutput })} label="Keep the output of a matching command" />
          <span className="help">
            {form.match === "shell" ? "Nothing to keep for a shell: whether shells are recorded is set below the list of rules." : "At most 256 KB, encrypted, for as long as recordings. It can hold secrets, so use it for commands you know. Not for commands sent through the Docker API."}
          </span>
        </div>
        <div className="field">
          <label>Where</label>
          <ScopePicker idx={idx} value={form.scope} onChange={(scope) => set({ scope })} height={160} kinds={GRANT_SCOPES} />
          <span className="help flex h-5 min-w-0 items-center">{form.scope && <ScopeLabel idx={idx} scope={{ kind, id: scopeId }} />}</span>
          <Switch checked={form.protectedOnly} onChange={(protectedOnly) => set({ protectedOnly })} label="Only on nodes of protected environments" />
        </div>
        <WhoFields form={form} set={set} />
        <div className="field">
          <Switch checked={form.timed} onChange={(timed) => set({ timed })} label="Only at certain hours" />
          {!form.timed && <span className="help">It holds at every hour.</span>}
        </div>
        {form.timed && (
          <>
            <HoursFields form={form.hours} set={(p) => set({ hours: { ...form.hours, ...p } })} />
            {form.hours.start && form.hours.end && form.hours.days.length > 0 && <p className="mb-3 text-xs text-muted">Holds {hoursText(form.hours)}.</p>}
          </>
        )}
      </form>
    </Drawer>
  );
}

function MatchFields({ form, set }: FieldsProps) {
  const kind = MATCH_KINDS.find((k) => k.id === form.match);
  return (
    <>
      <div className="field">
        <label>Matches</label>
        <Select aria-label="Matches" value={form.match} onChange={(e) => set({ match: e.target.value as MatchKind })}>
          {MATCH_KINDS.map((k) => (
            <option key={k.id} value={k.id}>
              {k.label}
            </option>
          ))}
        </Select>
        <span className="help">{kind?.help}</span>
      </div>
      {form.match === "program" && (
        <>
          <div className="field">
            <label htmlFor="cr-programs">Programs</label>
            <ChipInput id="cr-programs" label="Programs" values={form.programs} onChange={(programs) => set({ programs })} split={splitPrograms} problem={programProblem} placeholder="systemctl" help="Without the folder. Press Enter after each one." />
          </div>
          <div className="field">
            <label htmlFor="cr-pattern">Arguments (optional)</label>
            <Input id="cr-pattern" className="font-mono text-xs" value={form.pattern} onChange={(e) => set({ pattern: e.target.value })} placeholder="\b(restart|stop)\b" autoCapitalize="none" autoCorrect="off" spellCheck={false} />
            <span className="help">
              A regular expression. {form.result === "allow" ? "To allow, it must match all of the arguments." : "It may match a part of the arguments."} Empty: whatever the arguments are.
            </span>
          </div>
        </>
      )}
      {form.match === "exact" && (
        <div className="field">
          <label htmlFor="cr-command">Command line</label>
          <textarea id="cr-command" className="input mono" rows={2} spellCheck={false} autoCapitalize="none" placeholder="sh -c /opt/shop/rotate-logs.sh" value={form.command} onChange={(e) => set({ command: e.target.value })} />
          <span className="help">Exactly as it is sent; one more space makes it another command.</span>
        </div>
      )}
    </>
  );
}

function ResultFields({ form, set }: FieldsProps) {
  const groups = useGroups();
  return (
    <>
      <div className="field">
        <label>Result</label>
        <Select aria-label="Result" value={form.result} onChange={(e) => set({ result: RULE_RESULTS.find((r) => r === e.target.value) ?? form.result })}>
          {RULE_RESULTS.map((r) => (
            <option key={r} value={r}>
              {RESULT[r].label}
            </option>
          ))}
        </Select>
        <span className="help">{RESULT[form.result].help}</span>
      </div>
      {form.result === "approve" && (
        <div className="field">
          <label>Approvals</label>
          <div className="flex min-w-0 items-center gap-2">
            <div className="seg shrink-0" role="group" aria-label="How many people must approve">
              {Array.from({ length: MOST_APPROVERS }, (_, i) => i + 1).map((n) => (
                <button key={n} type="button" className={form.approvers === n ? "on" : ""} aria-pressed={form.approvers === n} onClick={() => set({ approvers: n })}>
                  {n}
                </button>
              ))}
            </div>
            <ArrowRight aria-hidden className="size-3.5 shrink-0 text-faint" />
            <div className="min-w-0 flex-1">
              <Select aria-label="Who may approve" value={form.approverGroup} onChange={(e) => set({ approverGroup: e.target.value })}>
                <option value="">Anybody who may approve there</option>
                {(groups.data ?? []).map((g) => (
                  <option key={g.id} value={g.id} data-code={`${g.members.length} member${g.members.length === 1 ? "" : "s"}`}>
                    Only {g.name}
                  </option>
                ))}
              </Select>
            </div>
          </div>
          {groups.error && <span className="xs t-bad">Could not list groups: {errorText(groups.error)}</span>}
          <span className="help">They also need the right to approve on the node (remote.approve). Nobody can approve their own request, so at least {form.approvers + 1} people should have it.</span>
        </div>
      )}
    </>
  );
}

function WhoFields({ form, set }: FieldsProps) {
  const users = useUsers();
  const groups = useGroups();
  const options: CheckOption[] = [
    ...(groups.data ?? []).map((g) => ({ value: `group:${g.id}`, label: g.name, group: "Groups" })),
    ...(users.data ?? []).filter((u) => !u.disabled || form.who.includes(`user:${u.id}`)).map((u) => ({ value: `user:${u.id}`, label: u.display_name ? `${u.display_name} (${loginOf(u)})` : loginOf(u), group: "People and service accounts" })),
  ];
  const failed = users.error ?? groups.error;

  return (
    <>
      <div className="field">
        <label>For whom</label>
        <CheckDropdown label="For whom" placeholder="Everybody" noun="people and groups" options={options} value={form.who} onChange={(who) => set({ who })} width="w-full" />
        {form.who.length > 1 && <span className="help [overflow-wrap:anywhere]">{form.who.map((w) => options.find((o) => o.value === w)?.label ?? w).join(", ")}</span>}
        {failed && <span className="xs t-bad">Could not list everybody: {errorText(failed)}</span>}
      </div>
      <div className="field">
        <label>Accounts on the node</label>
        <Select aria-label="Accounts on the node" value={form.about} onChange={(e) => set({ about: e.target.value as RuleForm["about"] })}>
          <option value="any">Every account</option>
          <option value="privileged">Root and its equals</option>
          <option value="named">Only these accounts</option>
        </Select>
        {form.about === "named" && <ChipInput label="Account names" values={form.accounts} onChange={(accounts) => set({ accounts })} split={splitAccounts} problem={accountProblem} placeholder="postgres" />}
        <span className="help">{form.about === "privileged" ? "root, and accounts the node reports with full sudo or in the docker group. " : ""}{form.about === "any" ? "" : "The account that sudo changes to counts too. It never matches in a container."}</span>
      </div>
    </>
  );
}
