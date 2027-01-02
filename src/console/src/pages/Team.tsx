// Team & access (design/plans/mockups/team.html): members, the Access
// dashboard (users, groups and custom roles on every resource), the built-in
// role matrix, and service accounts. Invitations are not built: users are
// created with a password. `/members` and `/access` redirect here.
import { Link, useNavigate, useSearch } from "@tanstack/react-router";
import { Bot, KeyRound, ListChecks, Shield, ShieldCheck, SquareTerminal, UserPlus, Users } from "lucide-react";
import { useState } from "react";

import { useMyCapabilities } from "../api/access";
import { useUsers } from "../api/hooks";
import { loginOf, signInOf } from "../api/users";
import type { TeamTab } from "../app/router";
import { useCrumbs } from "../app/crumbs";
import { AccessDashboard, type AccessView } from "../components/access/Dashboard";
import { CommandRulesTab } from "../components/rules/CommandRulesTab";
import { ServiceAccountsPanel } from "../components/settings/SettingsSections";
import { useAccountAccess } from "../components/team/accountAccess";
import { MembersTab } from "../components/team/MembersTab";
import { NodeLoginsTab } from "../components/team/NodeLoginsTab";
import { RolesTab } from "../components/team/RolesTab";
import { AddUserDrawer, GrantRoleDrawer } from "../components/team/UserDrawers";
import { Skeleton } from "../components/ui";
import { Hint, PageHead, TabBar } from "../components/ui/forge";

type Dialog = { kind: "add" } | { kind: "grant"; login?: string };

export function Team() {
  const search = useSearch({ from: "/team" });
  const navigate = useNavigate();
  const go = (s: { tab: TeamTab; view?: AccessView; id?: string }) => void navigate({ to: "/team", search: s, replace: true });
  const capsQ = useMyCapabilities();
  // The page opens with users_manage or access_manage, but the user list
  // (GET /users), the login policy and the command rules need users_manage:
  // without it those tabs are hidden and the page starts on Access.
  const canUsers = capsQ.data?.users_manage === true;
  const capsLoading = capsQ.isPending;
  const requested: TeamTab = search.tab ?? "members";
  const tab: TeamTab = ["members", "logins", "rules"].includes(requested) && !canUsers && !capsLoading ? "access" : requested;
  const users = useUsers(canUsers);
  const [dialog, setDialog] = useState<Dialog | null>(null);
  useCrumbs([{ label: "Team & access" }]);

  const grant = (login: string) => setDialog({ kind: "grant", login });
  const showAccess = (id: string) => go({ tab: "access", view: "users", id });
  const accountAccess = useAccountAccess({ onGrant: grant, onAccess: showAccess });
  const people = users.data?.filter((u) => signInOf(u) !== "token").length;

  const logins = (users.data ?? []).map(loginOf);
  const addUser = canUsers ? () => setDialog({ kind: "add" }) : undefined;

  return (
    <>
      <PageHead
        title="Team & access"
        sub="People, groups, roles and service accounts, with a role per project, environment or cluster."
        info={
          <>
            <p>
              <b>Members</b> are people, who sign in with a password or single sign-on. <b>Service accounts</b> are for CI and scripts and use API tokens only. A <b>role</b> grants a set of actions on a scope and everything below it.
            </p>
            <p>
              <b>Node logins</b> say which accounts on the nodes a person or group may use, on top of a role that includes terminals. <b>Command rules</b> ask for a reason or an approval before a command or shell starts there, or block it.
            </p>
            <p>Built-in roles are granted from Members and Service accounts, and shown, read-only, under Access next to custom roles and groups. Every change is checked by Cedar on the server and audited.</p>
          </>
        }
        actions={
          <>
            {canUsers && (
              <button type="button" className="btn" onClick={() => setDialog({ kind: "add" })}>
                <UserPlus className="i" />
                Add user
              </button>
            )}
            <button type="button" className="btn pri" onClick={() => setDialog({ kind: "grant" })}>
              <KeyRound className="i" />
              Grant role
            </button>
          </>
        }
      />

      <TabBar
        label="Team sections"
        value={tab}
        onChange={(t) => go({ tab: t })}
        tabs={[
          ...(canUsers || capsLoading ? [{ id: "members" as const, label: "Members", icon: <Users className="i" />, count: people }] : []),
          { id: "access", label: "Access", icon: <ShieldCheck className="i" /> },
          { id: "roles", label: "Roles", icon: <Shield className="i" /> },
          ...(canUsers || capsLoading
            ? [
                { id: "logins" as const, label: "Node logins", icon: <SquareTerminal className="i" /> },
                { id: "rules" as const, label: "Command rules", icon: <ListChecks className="i" /> },
              ]
            : []),
          { id: "accounts", label: "Service accounts", icon: <Bot className="i" /> },
        ]}
      />

      {tab === "members" && capsLoading && <Skeleton rows={6} />}
      {tab === "members" && canUsers && <MembersTab canManage onAdd={addUser} onGrant={(login) => setDialog({ kind: "grant", login })} onAccess={showAccess} />}
      {tab === "access" && <AccessDashboard view={search.view ?? "users"} id={search.id} onSelect={(view, id) => go({ tab: "access", view, id })} onAddUser={addUser} />}
      {tab === "roles" && <RolesTab />}
      {tab === "logins" && (canUsers ? <NodeLoginsTab /> : <Skeleton rows={6} />)}
      {tab === "rules" && (canUsers ? <CommandRulesTab /> : <Skeleton rows={6} />)}
      {tab === "accounts" && (
        <div className="col">
          <Hint>
            Service accounts own API keys for CI and scripts, so a key keeps working when a person leaves. Your own keys are on your{" "}
            <Link to="/profile/$section" params={{ section: "tokens" }}>
              profile
            </Link>
            .
          </Hint>
          <ServiceAccountsPanel access={accountAccess} />
        </div>
      )}

      {dialog?.kind === "add" && (
        <AddUserDrawer
          onClose={() => setDialog(null)}
          onCreated={(login) => setDialog({ kind: "grant", login })}
        />
      )}
      {dialog?.kind === "grant" && <GrantRoleDrawer login={dialog.login} logins={logins} onClose={() => setDialog(null)} />}
    </>
  );
}
