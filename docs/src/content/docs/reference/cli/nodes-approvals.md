---
title: forge nodes approvals
description: The forge nodes commands for rules that ask for a reason or an approval before a command runs, for requests, more time and break-glass.
sidebar:
  order: 5
---

These commands keep the [rules](/docs/guides/command-rules/) for commands and
shells on nodes, and the requests they lead to. Each one calls the
[same endpoints](/docs/reference/rest-api/#rules-and-approvals) as the console
and takes the [global flags](/docs/reference/cli/#global-flags).

## Commands

| Command | What it does |
| --- | --- |
| [`forge nodes exec-rules list`](#forge-nodes-exec-rules-list) | Lists the rules |
| [`forge nodes exec-rules add`](#forge-nodes-exec-rules-add) | Adds a rule |
| [`forge nodes exec-rules add-examples`](#forge-nodes-exec-rules-add-examples) | Adds example rules, switched off |
| [`forge nodes exec-rules update`](#forge-nodes-exec-rules-update) | Replaces a rule with one from a file |
| [`forge nodes exec-rules enable`](#forge-nodes-exec-rules-enable) | Switches a rule on |
| [`forge nodes exec-rules disable`](#forge-nodes-exec-rules-disable) | Switches a rule off |
| [`forge nodes exec-rules remove`](#forge-nodes-exec-rules-remove) | Removes a rule |
| [`forge nodes exec-rules test`](#forge-nodes-exec-rules-test) | Says what the rules do with a command |
| [`forge nodes exec-rules times`](#forge-nodes-exec-rules-times) | Shows or changes how long requests wait |
| [`forge nodes requests list`](#forge-nodes-requests-list) | Lists requests for an approval |
| [`forge nodes requests show`](#forge-nodes-requests-show) | Shows one request in full |
| [`forge nodes requests approve`](#forge-nodes-requests-approve) | Approves a request |
| [`forge nodes requests deny`](#forge-nodes-requests-deny) | Refuses a request |
| [`forge nodes requests cancel`](#forge-nodes-requests-cancel) | Takes your own request back |
| [`forge nodes extend`](#forge-nodes-extend) | Asks for more time after an access window |
| [`forge nodes break-glass list`](#forge-nodes-break-glass-list) | Lists where somebody used break-glass |
| [`forge nodes break-glass review`](#forge-nodes-break-glass-review) | Notes that you looked at one |

### forge nodes exec-rules list

Lists the rules at scopes where you have `user.manage`.

**Synopsis**

```text
forge nodes exec-rules list
```

**Examples**

```sh
forge nodes exec-rules list
```

**Output**

```text
ID        NAME                       ON   RESULT   MATCHES                              WHERE                          FOR        ACCOUNTS  HOURS
0190…01   Restart or stop a service  yes  approve  systemctl, service with /\b(start…/  workspace main, protected only  everybody  any       always
```

With `-o json`, the rules as the [API](/docs/reference/rest-api/#rules-and-approvals) returns them.

Exit codes:

- `0`: done.
- `3`: not signed in.


### forge nodes exec-rules add

Adds a rule. Needs `remote.rules` where the rule holds and an MFA-verified session when the server requires MFA. Audited as
`remote.rule.create`.

**Synopsis**

```text
forge nodes exec-rules add <NAME> --result <RESULT>
    (--program <NAME>... [--arguments <REGEX>] | --exact <COMMAND> | --any | --unknown | --shells | --containers)
    [--node <NODE> | --environment <ENVIRONMENT> | --cluster <CLUSTER>] [--protected]
    [--user <USER>]... [--group <GROUP>]... [--account <ACCOUNT>... | --privileged-accounts]
    [--hours <HH:MM-HH:MM> --zone <ZONE> [--days <DAYS>]]
    [--approvers <N>] [--approver-group <GROUP>] [--keep-output] [--disabled]
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<name>` | text | — | yes | What the rule is for. People see it when it stops them | `"No docker"` |
| `--result <RESULT>` | `allow`, `reason`, `approve`, `block` | — | yes | What happens when it matches. The strictest rule that matches counts | `--result approve` |
| `--program <NAME>` | program name | — | one kind of match | A program, wherever it is in the command; repeat it for more | `--program systemctl` |
| `--arguments <REGEX>` | regular expression | any | no | With `--program`: must match a part of the arguments; with `--result allow`, all of them | `--arguments '^(stop\|restart) '` |
| `--exact <COMMAND>` | command line | — | one kind of match | This command line and no other | `--exact 'sh /opt/shop/backup.sh'` |
| `--any` | flag | — | one kind of match | Every command and every shell | `--any` |
| `--unknown` | flag | — | one kind of match | Commands that no other rule names, or that cannot be understood | `--unknown` |
| `--shells` | flag | — | one kind of match | Shells on a node | `--shells` |
| `--containers` | flag | — | one kind of match | Shells and commands in containers | `--containers` |
| `--node <NODE>` | node id, host name or display name | every node | no | Only on this node | `--node web-01` |
| `--environment <ENVIRONMENT>` | environment id or name | every node | no | Only on nodes of this environment | `--environment production` |
| `--cluster <CLUSTER>` | cluster id, name or abbreviation | every node | no | Only on nodes of this cluster | `--cluster eu` |
| `--protected` | flag | off | no | Only on nodes of protected environments | `--protected` |
| `--user <USER>` | user name, e-mail or id | everybody | no | Only for this person or service account; repeat it for more | `--user ann` |
| `--group <GROUP>` | group name or id | everybody | no | Only for this access group; repeat it for more | `--group web` |
| `--account <ACCOUNT>` | account | every account | no | Only for this account on the node, also when `sudo` changes to it; repeat it for more | `--account postgres` |
| `--privileged-accounts` | flag | off | no | Only for `root` and accounts that are root in practice | `--privileged-accounts` |
| `--hours <HH:MM-HH:MM>` | hours | always | no | Only in these hours. An end at or before the start is on the next day | `--hours 18:00-08:00` |
| `--zone <ZONE>` | IANA time zone | — | with `--hours` | The time zone of the hours | `--zone Europe/Amsterdam` |
| `--days <DAYS>` | days | every day | no | The days of the hours | `--days mon-fri` |
| `--approvers <N>` | 1 to 3 | `1` | no | With `--result approve`: how many people must approve | `--approvers 2` |
| `--approver-group <GROUP>` | group name or id | anybody with `remote.approve` | no | With `--result approve`: only people of this group count | `--approver-group leads` |
| `--keep-output` | flag | off | no | Keeps the output of a command it matches, for [`forge sessions replay`](/docs/reference/cli/sessions/#forge-sessions-replay) | `--keep-output` |
| `--disabled` | flag | off | no | Adds it switched off | `--disabled` |

**Examples**

```sh
# Block a program on every node
forge nodes exec-rules add "No docker" --result block --program docker

# Two approvals in protected environments
forge nodes exec-rules add "Drop a database" --result approve --approvers 2 --program dropdb --protected
```

**Output**

A table with one row for each rule. With `-o json`, the rules as the
[API](/docs/reference/rest-api/#rules-and-approvals) returns them.

Exit codes:

- `0`: added.
- `3`: not signed in.
- `2`: the rule is not valid, such as a pattern that cannot be read.
- `4`: you lack the permission.
- `5`: an MFA-verified session is needed; step up and try again.


### forge nodes exec-rules add-examples

Adds the example rules, all switched off. Those whose name exists already are
left out. Needs `remote.rules` on the workspace and an MFA-verified session when the server requires MFA.

**Synopsis**

```text
forge nodes exec-rules add-examples
```

**Examples**

```sh
forge nodes exec-rules add-examples
```

**Output**

A table with one row for each rule. With `-o json`, the rules as the
[API](/docs/reference/rest-api/#rules-and-approvals) returns them.

Exit codes:

- `0`: done.
- `3`: not signed in.
- `4`: you lack the permission.
- `5`: an MFA-verified session is needed; step up and try again.


### forge nodes exec-rules update

Replaces a rule with the one in a JSON file. Needs `remote.rules` on the old and
the new scope and an MFA-verified session when the server requires MFA. Audited as `remote.rule.update`.

**Synopsis**

```text
forge nodes exec-rules update <RULE> -f <FILE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<rule>` | id or name | — | yes | The rule | `"No docker"` |
| `-f`, `--file <FILE>` | path or `-` | — | yes | The [body](/docs/reference/rest-api/#rules-and-approvals) of `PUT /remote-access/rules/{id}` | `-f rule.json` |

**Examples**

```sh
forge nodes exec-rules update "No docker" -f rule.json
```

**Output**

A table with one row for each rule. With `-o json`, the rules as the
[API](/docs/reference/rest-api/#rules-and-approvals) returns them.

Exit codes:

- `0`: done.
- `3`: not signed in.
- `2`: the file is not a valid rule.
- `4`: you lack the permission.
- `5`: an MFA-verified session is needed; step up and try again.
- `6`: no such rule.


### forge nodes exec-rules enable

Switches a rule on. Needs `remote.rules` on its scope and an MFA-verified session when the server requires MFA.

**Synopsis**

```text
forge nodes exec-rules enable <RULE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<rule>` | id or name | — | yes | The rule | `"No docker"` |

**Examples**

```sh
forge nodes exec-rules enable "Restart or stop a service"
```

**Output**

A table with one row for each rule. With `-o json`, the rules as the
[API](/docs/reference/rest-api/#rules-and-approvals) returns them.

Exit codes:

- `0`: done.
- `3`: not signed in.
- `4`: you lack the permission.
- `5`: an MFA-verified session is needed; step up and try again.
- `6`: no such rule.


### forge nodes exec-rules disable

Switches a rule off. Needs `remote.rules` on its scope and an MFA-verified session when the server requires MFA.

**Synopsis**

```text
forge nodes exec-rules disable <RULE>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<rule>` | id or name | — | yes | The rule | `"No docker"` |

**Examples**

```sh
forge nodes exec-rules disable "Restart or stop a service"
```

**Output**

A table with one row for each rule. With `-o json`, the rules as the
[API](/docs/reference/rest-api/#rules-and-approvals) returns them.

Exit codes:

- `0`: done.
- `3`: not signed in.
- `4`: you lack the permission.
- `5`: an MFA-verified session is needed; step up and try again.
- `6`: no such rule.


### forge nodes exec-rules remove

Removes a rule. Needs `remote.rules` on its scope and an MFA-verified session when the server requires MFA. Audited as
`remote.rule.delete`.

**Synopsis**

```text
forge nodes exec-rules remove <RULE> [--yes]
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<rule>` | id or name | — | yes | The rule | `"No docker"` |
| `--yes` | flag | off | no | Does not ask for confirmation | `--yes` |

**Examples**

```sh
forge nodes exec-rules remove "No docker"
```

**Output**

`{"removed": "<id>"}`

Exit codes:

- `0`: done.
- `3`: not signed in.
- `4`: you lack the permission.
- `5`: an MFA-verified session is needed; step up and try again.
- `6`: no such rule.


### forge nodes exec-rules test

Says what the rules do with a command, or with a shell when you give none.
Nothing runs on the node. Needs `user.manage` on the node.

**Synopsis**

```text
forge nodes exec-rules test <NODE> [-l <LOGIN>] [--user <USER>] [--all-rules] [--container] [--shell] [-- <ARGV>...]
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<node>` | node id, host name or display name | — | yes | The node | `web-01` |
| `-l`, `--login <LOGIN>` | account | `root` | no | The account on the node | `--login deploy` |
| `--user <USER>` | user name, e-mail or id | you | no | For whom | `--user ann` |
| `--all-rules` | flag | off | no | As if every rule was switched on | `--all-rules` |
| `--container` | flag | off | no | In a container instead of on the node | `--container` |
| `--shell` | flag | off | no | The words are one shell command line, as with `forge nodes exec --shell` | `--shell -- 'df -h \| sort'` |
| `<argv>` | words after `--` | a shell | no | The command | `-- systemctl stop nginx` |

**Examples**

```sh
forge nodes exec-rules test web-01 --login deploy -- sudo systemctl restart nginx
```

**Output**

```text
Needs an approval by somebody else.
  approve: "Restart or stop a service"
Programs found: sudo, systemctl
```

With `-o json`: `{result, matched: [{id, name, result}], approvers, reason_required, unknown?, programs}`.

Exit codes:

- `0`: done.
- `3`: not signed in.
- `4`: you lack the permission.
- `6`: no such node.


### forge nodes exec-rules times

Shows how long requests wait, or changes it. Changing needs `remote.rules` on
the workspace and an MFA-verified session when the server requires MFA.

**Synopsis**

```text
forge nodes exec-rules times [--answer-minutes <N>] [--use-minutes <N>]
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `--answer-minutes <N>` | 1 to 1440 | `30` on the server | no | Minutes until a request nobody answered ends | `--answer-minutes 60` |
| `--use-minutes <N>` | 1 to 240 | `10` on the server | no | Minutes in which an approved request must be used | `--use-minutes 15` |

**Examples**

```sh
forge nodes exec-rules times
forge nodes exec-rules times --answer-minutes 60
```

**Output**

`{"answer_minutes": 30, "use_minutes": 10}`

Exit codes:

- `0`: done.
- `3`: not signed in.
- `2`: a number that is out of range.
- `4`: you lack the permission.
- `5`: an MFA-verified session is needed; step up and try again.


### forge nodes requests list

Lists your own requests, and those on nodes where you have `remote.approve`; the
newest first.

**Synopsis**

```text
forge nodes requests list [--status <STATUS>] [--mine] [--limit <N>]
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `--status <STATUS>` | `pending`, `approved`, `used`, `denied`, `cancelled`, `expired` | all | no | Only this status | `--status pending` |
| `--mine` | flag | off | no | Only your own | `--mine` |
| `--limit <N>` | 1 to 200 | `50` | no | How many | `--limit 100` |

**Examples**

```sh
forge nodes requests list --status pending
```

**Output**

```text
ID       STATUS   FROM  NODE  ACCOUNT  WHAT                          REASON    UNTIL
0190…07  pending  ann   db-1  root     systemctl restart postgresql  CHG-1042  2027-01-10 14:35
```

With `-o json`, the requests as the [API](/docs/reference/rest-api/#rules-and-approvals) returns them.

Exit codes:

- `0`: done.
- `3`: not signed in.
- `2`: no such status.


### forge nodes requests show

Shows everything an approver should read. Characters that cannot be seen are
written out, with a warning.

**Synopsis**

```text
forge nodes requests show <ID>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<id>` | request id | — | yes | The request | `<request-id>` |

**Examples**

```sh
forge nodes requests show <request-id>
```

**Output**

Everything about the request, one line each. With `-o json`, the request as the
[API](/docs/reference/rest-api/#rules-and-approvals) returns it.

Exit codes:

- `0`: done.
- `3`: not signed in.
- `6`: no such request, or not one you may see.


### forge nodes requests approve

Approves somebody else's request, after showing it. Needs `remote.approve` on the
node and an MFA-verified session when the server requires MFA. Not possible
with an API key, for your own request, or for one of your own service account.
Audited as `remote.request.approve`.

**Synopsis**

```text
forge nodes requests approve <ID> [--note <TEXT>] [--yes]
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<id>` | request id | — | yes | The request | `<request-id>` |
| `--note <TEXT>` | one line | none | no | For the requester | `--note "after 18:00"` |
| `--yes` | flag | off | no | Does not ask for confirmation | `--yes` |

**Examples**

```sh
forge nodes requests approve <request-id>
```

**Output**

Everything about the request, one line each. With `-o json`, the request as the
[API](/docs/reference/rest-api/#rules-and-approvals) returns it.

Exit codes:

- `0`: done.
- `3`: not signed in.
- `4`: you may not decide this one; the message says why.
- `5`: an MFA-verified session is needed; step up and try again.
- `6`: no such request.
- `7`: it is not waiting for an answer any more.


### forge nodes requests deny

Refuses a request; one "no" ends it. Needs `remote.approve` on the node and an
MFA-verified session when the server requires MFA. Not possible with an API key.
Audited as `remote.request.deny`.

**Synopsis**

```text
forge nodes requests deny <ID> [--note <TEXT>]
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<id>` | request id | — | yes | The request | `<request-id>` |
| `--note <TEXT>` | one line | none | no | For the requester | `--note "after 18:00"` |

**Examples**

```sh
forge nodes requests deny <request-id> --note "after 18:00"
```

**Output**

Everything about the request, one line each. With `-o json`, the request as the
[API](/docs/reference/rest-api/#rules-and-approvals) returns it.

Exit codes:

- `0`: done.
- `3`: not signed in.
- `4`: you lack the permission.
- `5`: an MFA-verified session is needed; step up and try again.
- `6`: no such request.
- `7`: it is not waiting for an answer any more.


### forge nodes requests cancel

Takes your own request back. Audited as `remote.request.cancel`.

**Synopsis**

```text
forge nodes requests cancel <ID>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<id>` | request id | — | yes | The request | `<request-id>` |

**Examples**

```sh
forge nodes requests cancel <request-id>
```

**Output**

Everything about the request, one line each. With `-o json`, the request as the
[API](/docs/reference/rest-api/#rules-and-approvals) returns it.

Exit codes:

- `0`: done.
- `3`: not signed in.
- `4`: it is not yours; deny it instead.
- `6`: no such request.
- `7`: it is not waiting for an answer any more.


### forge nodes extend

Asks for more time on a node whose [access window](/docs/guides/access-windows/)
closes, or closed within the last hour. Somebody with `remote.approve` decides.
The minutes count from the approval.

**Synopsis**

```text
forge nodes extend <NODE> --minutes <N> --reason <TEXT>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<node>` | node id, host name or display name | — | yes | The node | `db-1` |
| `--minutes <N>` | 1 to 240 | — | yes | How many minutes more | `--minutes 30` |
| `--reason <TEXT>` | one line | — | yes | Why you need them | `--reason "migration runs late"` |

**Examples**

```sh
forge nodes extend db-1 --minutes 30 --reason "migration runs late"
```

**Output**

Everything about the request, one line each. With `-o json`, the request as the
[API](/docs/reference/rest-api/#rules-and-approvals) returns it.

Exit codes:

- `0`: asked.
- `3`: not signed in.
- `6`: no such node.
- `7`: you have no window there that closes, or closed within the last hour.


### forge nodes break-glass list

Lists the use of break-glass on nodes where you have `remote.approve`, and your
own; the newest first.

**Synopsis**

```text
forge nodes break-glass list [--open] [--limit <N>]
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `--open` | flag | off | no | Only what nobody reviewed yet | `--open` |
| `--limit <N>` | 1 to 200 | `50` | no | How many | `--limit 100` |

**Examples**

```sh
forge nodes break-glass list --open
```

**Output**

A table with the session, time, person, node, account, command, reason and who
reviewed it. With `-o json`, the entries as the
[API](/docs/reference/rest-api/#rules-and-approvals) returns them.

Exit codes:

- `0`: done.
- `3`: not signed in.


### forge nodes break-glass review

Closes an entry with a note and ends its alarm. Needs `remote.approve` on the
node and an MFA-verified session when the server requires MFA. Not possible with
an API key, or for your own use. Audited as `remote.break_glass.review`.

**Synopsis**

```text
forge nodes break-glass review <SESSION> --note <TEXT>
```

**Arguments and flags**

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<session>` | session id | — | yes | The session, as the list shows it | `<session-id>` |
| `--note <TEXT>` | one line | — | yes | What you found | `--note "restart was right"` |

**Examples**

```sh
forge nodes break-glass review <session-id> --note "restart was right"
```

**Output**

The entry.

Exit codes:

- `0`: done.
- `3`: not signed in.
- `4`: you lack the permission.
- `5`: an MFA-verified session is needed; step up and try again.
- `6`: no such entry.
- `7`: it was reviewed already.
