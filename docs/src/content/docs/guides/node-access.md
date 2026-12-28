---
title: Control access to nodes
description: Say who may log in to which node with which account, and see what would change before you enforce it.
sidebar:
  order: 3
---

A role with `terminal.open` lets a person connect to a node. A **login
grant** says with which accounts: `deploy` on every node of an environment,
`root` on one node until tonight, or a single command for a backup script.

Forge checks the grant on the server when a terminal opens, for every
`forge nodes exec`, for a container shell that goes over SSH, and for a tunnel
to a node's SSH port. An open session ends within seconds when its grant is
taken away or expires.

## Before you begin

- Adding a grant and turning enforcement on or off needs `remote.grant`
  (**Admin** or **Platform admin**) and an
  [MFA-verified session](/docs/guides/mfa/) when the server requires MFA.
- Listing and removing grants needs `user.manage`.
- Nodes need a current agent, so that Forge knows which accounts are
  privileged.

## How a grant is decided

| A grant with | Covers |
| --- | --- |
| Named accounts | Exactly these accounts |
| **Any other account** | Every account the node reports, except privileged ones |
| **Only these commands** | These exact command lines, and no shell |
| **SSH port tunnels** | Tunnels to the node's SSH port |

An account is privileged when it is `root` or has user id 0, may run
everything with `sudo`, or is in a group that amounts to root, such as
`docker`. A grant must name such an account; **Any other account** never
includes it. A node that does not report its accounts is treated as if all of
them were privileged.

A grant holds for a workspace, a cluster, an environment or one node, and for
a person, a service account or an [access group](/docs/guides/access-profiles/#give-access-to-a-group).
Grants add up. A grant alone gives no access: the person still needs
`terminal.open` on the node.

A role or grant for an environment reaches only nodes that are assigned to that
environment, not nodes where its services happen to run. For a node of a
cluster, give access to the node itself:

```sh
forge access assignments add <person> <profile> server:<server-id>
```

:::caution
Behind a tunnel to the SSH port, Forge sees neither the account nor the
commands. Give that right only to people who need their own SSH client.
:::

## Turn it on after an update

On an installation that existed before login grants, nothing changes at first.
Grants only report: everybody connects as before, and Forge lists the logins
that no grant covers.

1. Open **Administration → Team & access → Node logins**, or run
   `forge nodes login-grants findings`.
2. Add a grant for each login that should keep working.
3. Wait until the list stays empty for as long as your rarest job needs.
4. Select **Enforce**, or run `forge nodes login-grants enforce`.

`forge nodes login-grants report-only` goes back at any time.

New installations enforce grants from the start. The first administrator gets
a grant for `root` and every ordinary account.

Grants say who gets in and as whom. To ask for a reason or an approval before
certain commands, add [rules](/docs/guides/command-rules/); to limit access to
certain hours, use an [access window](/docs/guides/access-windows/).

## Add a grant

```sh
# The ordinary accounts of every node in an environment, for a group
forge nodes login-grants add --group <group-name> --environment <environment-name> --any-account

# root on one node for the next eight hours
forge nodes login-grants add --user <user-name> --node <node-name> --account root --expires-in 8h

# One command for a script, and nothing else
forge nodes login-grants add --user <service-account> --node <node-name> --account deploy \
  --command 'systemctl status nginx'
```

A command must match exactly, character by character. Use
`forge nodes exec … -- <command>` with the same words.

## See where somebody can connect

```sh
forge nodes access
forge nodes access --user <user-name>
```

The answer lists each node with the accounts, the default account and any
limits.

## Find logins that do not go through Forge

A key in `authorized_keys` or a working password lets somebody log in to the
node directly. Grants, rules and recordings do not apply to such a login.

```sh
forge nodes direct-logins
```

```text
NODE    ACCOUNT  KEYS  PASSWORD
lab-a   deploy   2     no
lab-b   none
```

Forge only reports these accounts; it changes nothing. To close one, remove the
keys from the account's `authorized_keys` file, or lock its password with
`passwd -l <account>`. Keep one way in that does not need Forge, so that you can
still reach the node when the control plane is down.

The list comes from the node's last facts, which are at most a day old. It does
not look at `Match` blocks, `AllowUsers` or `AuthorizedKeysCommand` in the
`sshd` settings. System accounts and accounts with a locked password are listed
when a key opens them.

## Which account is used without `--login`

`forge nodes terminal` and `forge nodes exec` use the default account of the
grant that is closest to the node. Without a default they use the only account
you may use, then the node's first saved login you may use, then `root` if you
may use it.

## Verify

Ask for an account without a grant while grants are enforced:

```text
$ forge nodes terminal <node-name> --login root
forge: you may not use the account `root` on this node. You may use: deploy
```

The refusal is in the audit log as a denied `terminal.open`.

## Troubleshooting

| Message | Cause | What to do |
| --- | --- | --- |
| `you may not use the account …` | No grant names it | Add a grant, or use one of the accounts listed |
| `… has the rights of root on this node` | Only a wildcard covers it | Name the account in a grant |
| `this node does not report … as an ordinary account` | An older agent, an account that does not exist, or one made since the node's last daily report | Update the agent, refresh the report with `forge nodes command <node-name> collect_facts`, or name the account |
| `… lists the commands you may run` | The command differs from the listed one | Use the exact command, or change the grant |
| `a tunnel to a node's SSH port needs a login grant …` | The grant has no SSH port tunnels | Add a grant with `--ssh-tunnel` |

## Next steps

- [Browser terminal (SSH)](/docs/guides/terminal/)
- [See and watch terminal commands](/docs/guides/watch-terminals/)
- [`forge nodes login-grants`](/docs/reference/cli/nodes/#forge-nodes-login-grants-list)
