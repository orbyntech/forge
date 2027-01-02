---
title: Upgrade notes
description: What migrations and security changes do to existing data and settings when you update Forge, and what to review afterwards.
sidebar:
  order: 7
---

Most updates only add tables and columns. This page lists the changes that
also change existing data or break existing scripts, and the security changes
that can refuse settings you saved before, so you know what to check after
you update. Forge runs migrations automatically on start, on SQLite and
PostgreSQL alike.

## AI agents wait in protected environments

This applies when `[mcp] enabled` is on.

- **An agent in auto mode no longer changes a protected environment directly.**
  The change waits on the **Approvals** page. So does a change whose
  environment Forge does not know, and every `forge_cancel_job`. Mark your
  production environments as protected. See
  [Modes](/docs/reference/mcp/#modes).
- **Existing connections keep their reach.** To limit one to projects or
  environments, revoke it and connect the agent again.
- **Before you go back to an earlier version, revoke the limited connections.**
  An earlier version ignores the limit, so they would reach everything their
  person can.

## Failed releases raise an alarm

A rule on `app.deploy.status`, such as **Deployment failed**, did not fire when
a release failed while the version before it kept serving. Now it does.

- **You may get alarms right after the update**, one for each service whose
  last release failed and was never followed by one that worked. Deploy the
  service again, or acknowledge the alarm.
- The alarm of a failed release is about the service and names no node. One
  that is open for a node during the update resolves with the next deployment.

## Each endpoint decides about HSTS

A cluster whose ingress settings turn HSTS on used to send the header for
every endpoint, also for one with HSTS turned off. Now the endpoint decides,
and the cluster's setting is the default for new endpoints.

- **An endpoint with HSTS off stops sending it** the next time you apply the
  endpoint or the cluster's ingress settings. If you relied on the cluster's
  setting, turn **HSTS** on in the endpoint.
- Edges need the updated agent for this.

## Canary gates see the traffic of the edges

On most systems the agent was not allowed to read the edges' traffic log. The
gates of a canary (`max_error_rate`, `max_p95_ms`) then had no data, and the
release went on with a warning. Once you update the agents on the edges, the
gates work: a release that breaks them fails.

- **Check the limits in your deployment files** before the next canary release.
- **Ingress** shows requests per second again.

## Stack deploys wait for one-off tasks

A stack deploy used to succeed while a one-off task, such as a database
migration, still ran. It now waits for the task to end and fails with it. A
service with `restart: "no"` that never ends, publishes no ports and has no
health check makes each deploy wait 9½ minutes: give it a health check, or
`restart: unless-stopped`. See
[Start the services](/docs/guides/compose-stacks/#5-start-the-services).

## Other sites on an edge show the Nginx version again

Since 0.1.13, a cluster's ingress settings no longer change sites that Forge
does not manage. These sites then send Nginx's version in the `Server` header,
unless their own configuration has `server_tokens off;`.

## An edge answers only for its own names

When you apply an endpoint with an updated agent, Forge also closes connections
for names that no endpoint serves, and for the bare IP address. See
[What Nginx answers for other names](/docs/guides/ingress/#what-nginx-answers-for-other-names).

- **Check what asks your edges by IP address**, such as a load balancer's health
  check or a monitor. Have it send an endpoint's name, or turn on **Answer
  unknown names** for the endpoint that should answer.
- An edge where you set a `default_server` yourself does not change.
- Forge's own check for DNS failover asks for a name of its own and keeps working.

## A cluster's ingress settings stay inside Forge's endpoints

The Nginx settings of a cluster's ingress profile used to apply to every site
of the node. They now go into Forge's endpoints only.

- **Update the agents on the edges, then apply each ingress profile once.**
  Until then the old settings stay in force on the whole node.
- Other sites on an edge lose the settings they got this way: HSTS, gzip,
  timeouts, the body size limit (Nginx's own is 1 MB), trusted proxies and the
  rate limit. Set what they need in their own files first.
- **Worker connections** now take effect: Forge sets them in
  `/etc/nginx/nginx.conf`.

## New endpoints mask secrets in their access log

An endpoint created without `access_log_query` now gets `masked`; it used to be
`full`. Existing endpoints do not change, also when a script updates them
without the field. To keep the whole URL, send `"access_log_query": "full"`.

## Alert emails have new subjects

Alert emails now say what happened in plain words. The subject changed from
`[FIRING][critical] Node offline — lab-b` to
`[FIRING] Forge lost contact with lab-b`.

- **Check your mail filters.** The markers `[FIRING]`, `[REMINDER]`,
  `[RESOLVED]`, `[ENDED]` and `[TEST]` and the channel's prefix stay the same.
  The severity and the rule's name are no longer in the subject. They are in the
  body, on the lines `Severity:` and `Alert rule:`.
- Webhooks and Slack-compatible messages did not change.

## A script chooses what happens to agents in production

`forge system apply` updates the server, then the agents. When that reaches
nodes of a [protected environment](/docs/guides/project-explorer/), the
question before the start now names them.

- **Scripts that pass `--yes` must choose.** Without `--agents`, the command
  stops with `agents_not_chosen` and changes nothing. Add `--agents rollout` to
  update every agent, or `--agents none` to leave them all.
- An installation without protected environments needs no change.

## A lost node's services stay among nodes of their kind

When a node is lost, Forge moves a movable service only to an empty node or to
one that serves the same kind of environments: protected or not protected. A
service from a staging node no longer moves to a production node. If no such node
is online, the service stays and raises the `service-stranded` alert.

Adopted containers now turn `stranded` too when their node is lost. Forge still
never starts, deploys or moves them, but rules about stranded services can start
to fire for them.

## Alert rules see more services

Rules about a service's state or its default health check used to have data only
for containers Forge had deployed itself. They now also see adopted containers,
the services of compose stacks, and packages that stop outside Forge.

- **Existing rules may start firing after the update.** An alarm then is about
  something that is down now and that no rule could see before. Open
  **Observe → Alerts** after the update, and
  [silence](/docs/guides/silence-alarms/) what you keep stopped on purpose.
- **Update the agents too.** An older agent reports only changes, so a service
  whose state did not change stays unknown to these rules until its node runs
  the new agent. Nothing is redeployed or restarted for it.
- **A state nobody confirms for 5 minutes is unknown.** Before, the state of the
  last deploy counted for ever.
- **"Instance failed" from the template now includes stopped containers.** Rules
  you created from it earlier keep their condition, `failed`, which only systemd
  services report. Create the rule again, or add `exited` to its states.

## An in-place deploy waits until the new copy runs

A service that does not use its release strategy is replaced in place. That
deploy used to succeed as soon as the node had started the container, also when
its program ended at once. With an updated agent it now takes about five seconds
longer, and fails when the program keeps ending. Pipelines that run
`forge services deploy --wait` then get exit code `10`. The service is not rolled
back: the message says how to go back.

## A failed release goes back to the one before by itself

A service that follows its release strategy without a deployment document used
to stay on the release that failed. With `recreate`, the service was then down
until someone rolled it back. Forge now starts the release before again, as it
already did for services with a document. This does not undo a database
migration, so the release before must work with the new schema. To keep a failed
release in place, deploy a [document](/docs/reference/deployment-yaml/#specrollback)
with `rollback.automatic: false` once; later deploys keep that.

## A node's network figure counts each packet once

The agent used to add up every interface of a node. Traffic of a container
also passes its virtual interface and a Docker bridge, so it was counted up to
three times. An updated agent counts the hardware interfaces only, so the
network charts of nodes with containers drop when the agent is updated. The
traffic itself has not changed. History from before keeps the old figures.

## Stopped services follow their restart policy

Forge used to start every copy that stopped by itself again, whatever the
service's restart policy said. It now leaves a copy stopped when the policy is
`no`, and with `on-failure` starts only one that ended with an error. Services
without a policy are restarted as before. Set the policy to `unless-stopped` on
a service that relied on the old behaviour.

## Deploys check the node first

A deploy is refused with `node_lacks` when a node does not have a Docker
network or an address the service names. It used to fail on that node, after
other nodes had changed. Update the agents to have addresses checked too.

## Login grants say who may use which account

Forge now knows which accounts a person may use on a node. After this update
grants only report, so nobody loses access: Forge lists the logins that no
grant covers. Add the grants you want, then
[turn enforcement on](/docs/guides/node-access/#turn-it-on-after-an-update).
Creating a terminal account with `sudo` now needs `remote.grant` besides
`server.command`, which leaves it to administrators.

## Rules can ask for an approval before a command

There are no [rules](/docs/guides/command-rules/) after the update, so scripts
and terminals work as before. Before you add rules that ask for a reason or an
approval, update the Forge CLI on the machines that use `forge nodes exec`: an
older CLI cannot answer, and its command is refused.

## Shells in production are recorded

What a shell shows is now recorded on nodes where something of a **protected**
environment runs, for 30 days. What people type is not. The shell says so in its
first line. [Turn it off or record more](/docs/guides/watch-terminals/#choose-what-is-recorded)
with `forge sessions recordings`. Tell the people who use terminals, and
make sure that the Forge server's data folder has room: up to
[10 GB](/docs/guides/watch-terminals/#choose-what-is-recorded) for all recordings
together. If they already take more, Forge deletes the oldest ones when it starts;
download the ones you need before you update.

## Rules and recordings follow what runs on a node

A rule for an environment, or for protected ones, and the recording of protected
environments hold on every node where something of the environment runs. In a
Swarm cluster that is every node. After the update, look through your
[rules](/docs/guides/command-rules/) with this in mind: a shell may ask for a
reason or an approval, or be recorded, on more nodes than before. Tell the people
who use terminals there.

## The command log has its own permission

Reading other people's terminals and commands now needs `remote.history`
instead of `audit.read`. **Platform admin**, **Admin** and **Auditor** have it.
Add it to an access profile of your own that relied on `audit.read`. Terminals
and commands are kept for 180 days instead of 90, unless you set
[`audit.command_days`](/docs/reference/configuration/#audit-log).

## Container shells need MFA

`container.exec` now needs an MFA-verified session, like a terminal on the
node. That covers container shells, and exec, attach, archive and export calls
through the [Docker Engine API](/docs/concepts/docker-engine-api/). A script
that makes those calls needs an elevated API key.

## System folders are read-only in the file explorer

The file explorer and SFTP can no longer change `sudo`, cron, systemd and
sign-in files on Linux nodes; the
[full list](/docs/concepts/file-explorer/#system-folders-are-read-only) is in
the file explorer's page. Change them in a terminal. `.ssh` folders are
protected wherever they are. Update the agents too.

## `forge packages updates` lists updates only

Installations that are up to date are left out, in the JSON output too. A
script that reads every installation needs `--current`.

## Terminal commands are recorded

Forge now records the commands run in terminals that are opened through it, on
every environment, for 180 days. People with `remote.history` on the workspace
can read them. Tell the people who use terminals.

- **Update the agents** to record commands. Until then only the terminal itself
  is recorded.
- Change how long commands are kept with
  [`audit.command_days`](/docs/reference/configuration/#audit-log).
- No alert rules are added. [Add the ones you want](/docs/guides/watch-terminals/#get-an-alert).

## Live events are described by the server

Messages on `GET /api/v1/events` have a new shape: each is an
[event with a title and names](/docs/reference/rest-api/#live-events), and one
job keeps one `id`. `type`, `job_id`, `kind`, `status` and `step` are still
there. A script that read them keeps working if it ignores other fields and
the new type `activity`. Update the agents to see container exits.

## Packages have exact versions

Installations you already have keep working. Each one gets its real version from
its node at the next check, without a reinstall or restart, and is **not** held:
an `apt upgrade` on the node can still move it. Only an exact version you
choose from now on is held.

- **Update the agents** to list versions and install exact ones. An older agent
  installs channels only.
- **SQL Server and RustFS** are tracked now and can be updated in place.
  Installing one again keeps its version, where it used to pull the newest
  image.
- Installing another version over a package answers an error. Use **Update**.

## Containers are stopped before they are replaced

Deploys and removals used to kill the old container at once. It now gets its
stop signal and its [stop timeout](/docs/guides/services/#stop-a-container-cleanly),
10 seconds unless the service sets one. A deploy in place of an app that ignores
the signal takes that much longer, and the app is down meanwhile. Update the
agents to get this.

## Rollouts wait less

The defaults of a [deployment document](/docs/reference/deployment-yaml/#spechealth)
changed: `stabilizationPeriod` from 30 to 5 seconds and `drainTimeout` from 30
to 10 seconds. Set them in the document if a program needs longer. Services
that already have a release keep the timings of that release until you apply a
document again or change them under **Settings → Release strategy**.

Update the agents too: the new agent runs the first Docker health checks 2
seconds apart, where Docker waited one whole interval.

## Deploys can follow the release strategy

- **Services you already have deploy as before.** Turn on [Use the release
  strategy](/docs/concepts/deployments/#which-deploys-use-the-strategy) per
  service when you want **Deploy**, webhooks and watched tags to start the new
  copy beside the old one.
- **New services turn it on by themselves** once an endpoint routes to them,
  unless they mount a writable volume. Scripts that create a service and then
  deploy it get one `deploy.rollout` job instead of one job per node.
- **A first side-by-side release can be refused** with `container_name_in_use`
  when another service still uses the container's name. Pipelines confirm it
  with `--allow-name-change`.
- **Update the agents on your edge nodes** before you run a canary behind a
  path rule. An older agent cannot split that traffic, so the release is
  refused before it starts.

## Reading containers creates no job

- `POST /servers/{id}/containers` answers reads (`list`, `inspect`, `logs`,
  `stats` and the like) directly: `job_id` is `null`. Scripts that followed
  that job must use `result` in the answer. Changes still return a job.

## Raw port tunnels need a reason

- **`forge tunnel open --node <node> --port <port>` needs `--reason`.** On a
  terminal the CLI asks for it; scripts must pass it. Update
  the server first, then the CLI:
  - **Older CLI, updated server:** it cannot send a reason, so raw tunnels
    are refused with `reason_required`.
  - **Updated CLI, older server:** the server does not know the field, so raw
    tunnels, and any tunnel opened with `--reason`, are refused with
    ``unknown field `reason` ``.

  Tunnels to services, databases and SSH without `--reason` work in both
  cases.
- **The node page shows the agent's allowlist** once the node's agent is
  updated.

## Sign-in, approvals and the audit log

- **An account with a passkey now needs it to sign in.** A password with an
  authenticator code is refused for it. Before you update, make sure
  everyone with a passkey still has the device, and has a passkey on the
  address they open Forge on: a passkey belongs to one host name. Someone
  locked out is helped by an administrator (**Remove passkeys**) or, on the
  server host, by `forge-server reset-mfa <login>`. See
  [Passkeys](/docs/guides/passkeys/#recover-access).
- **Where MFA is required, privileged services need one more deploy.**
  Approvals from before the update do not say whether a second factor was
  verified, so webhooks and tag watches no longer reuse them. Deploy each
  such service once from an MFA-verified session. Servers that do not
  require MFA are not affected.
- **Forge no longer redeploys unapproved privileged settings by itself.**
  When a container is missing or its node is lost, Forge deploys a service
  with privileged settings only if they were approved as they are now. After
  an edit it audits `service.reconcile.refused` instead. Deploy the service
  once by hand.
- **The server refuses to start without its audit key.** This applies when the
  log has entries or checkpoints and `keys/audit.key` is missing. Before, it made a new key
  silently. Check that your backups contain the key. See
  [When the audit key is missing](/docs/concepts/audit/#when-the-audit-key-is-missing).
- **The audit log gets hourly checkpoints.** Nothing to set up; name a second
  folder to protect them. See [Checkpoints](/docs/concepts/audit/#checkpoints).
- **Alert emails write times differently.** `2026-01-15 09:30:00 UTC` instead
  of `2026-01-15T09:30:00Z` in the plain-text part, preceded by your own
  [time zone](/docs/guides/settings-and-api-keys/#time-zone-of-emails) if you
  set one. Adjust scripts that read these mails.

## Health checks of adopted systemd units

- **Adopted units now get health checks and a live state.** Until now their
  health stayed **Unknown** and their state stayed as it was at adoption.
  Nothing has to be adopted again: checks start a few minutes after you update
  a node's agent at the latest. A unit that is down then raises the alerts you have for it.
- **"Instance failed" also fires for a systemd service that is stopped but
  should run.** `app.instance.state` reads `failed` for it. A service you
  stopped from Forge does not count.
- **A check without a host follows the published address.** If a container
  publishes its port on one address only (`192.0.2.10:8080:80`), the check
  now connects there instead of `127.0.0.1`.

## SQL on the analytics store

- **The Admin and Platform admin roles get the new action
  `analytics.query`.** Its holders can read and delete rows of the analytics
  store, logs included, under **Settings → Analytics**. Check who holds the
  **Admin** role before you update. See
  [See and query the analytics store](/docs/guides/analytics-settings/#see-and-query-the-analytics-store).
- **DuckDB can no longer open files outside its own folder.** Forge itself
  never did.

## Two services with one container name

- **A deploy that used to replace another service's container is now
  refused.** Environment `a-b` with service `c` and environment `a` with
  service `b-c` both use the container name `forge-app-a-b-c`. On one node,
  deploying or removing one deleted the other's container. The node now
  checks whose container it is first. If you have such a pair, rename one of
  the services or run them on different nodes. The fix is in the agent, so
  update it on each node.
- **Compose stacks may not set the labels `forge.slot` and
  `forge.release`.** A stack that sets them is refused at its next deploy;
  remove them. `forge.app` is still allowed.

## forge-dns after a self-update

- **Updates started from 0.0.6 or older leave forge-dns behind.** The
  update runs in the old version, which does not download the new
  `forge-dns-linux-*` files or list them in the agent folder's
  `MANIFEST.json`. The server then logs `agent binary does not match
  MANIFEST.json; not handed out`, and nodes you install get no forge-dns.
  This includes the first update from 0.0.6 to a later version.
- **What to do.** Run the installer of the version you now run, once. It
  replaces the whole agent folder and the server's own forge-dns, and keeps
  the configuration and data:

  ```sh
  curl -fsSLO https://github.com/orbyntech/forge/releases/download/<tag>/get-forge.sh
  sudo sh get-forge.sh --version <tag> -- --yes
  ```

- **Nodes keep their forge-dns until the helper is 0.0.8.** From then on an
  agent update replaces forge-dns too, on nodes that have it. The update that
  installs 0.0.8 is still carried out by the older helper, so it leaves
  forge-dns as it is. To get the new one at once, reinstall the agent on the
  node.

## Ports on one address, and several addresses for one port

- **Update the agent, then redeploy.** A container service that lists
  several addresses or host ports for one container port, such as
  `127.0.0.1:8080:80` and `192.0.2.10:8080:80`, was published only on the
  last one. The fix is in the agent (0.0.6): update it on each node, then
  redeploy the service. Check the result with `docker port <container>`.
  Every port the service lists opens, so review the list first.
- **Swarm services with an address in a port are refused.** Docker Swarm
  cannot publish on one address: the address was ignored, and the port was
  open on every address of the nodes. Saving or deploying such a service
  now fails until you remove the address. Running services are not changed.
  If the port must stay private, block it in the nodes' firewall or remove
  the port.

## The CLI asks for a typed confirmation before every delete

- **Scripts that delete through `forge` stop working.** Commands that
  delete, remove, revoke, purge or prune ask you to type the name of what
  goes (or its id when it has no name), and read the answer from the
  terminal, never from standard input. `--yes` no longer skips this
  question: it is ignored and prints a one-line note. Without a terminal
  (CI, cron, `--non-interactive`) the command exits `2` with the code
  `confirmation_needs_terminal`, and nothing is deleted.
- **What to change.** Remove things in the console, or have a person run
  the command at a terminal. Changes that are not deletes (apply, deploy,
  update, `settings set`, rotate, disable, archive, redeploy) keep `--yes`.
- **Also covered.** `forge stacks down --volumes`, and `forge contexts
  remove` and `forge dns suffix reset`, which did not ask before, now ask
  the same way. `forge api
  request DELETE` and `forge api call` on a `DELETE` operation ask you to
  type the request path.
- **New command.** `forge environments delete` deletes an empty
  environment.

See [Deletes need a typed confirmation](/docs/reference/cli/#deletes-need-a-typed-confirmation).

## Service output is collected only for marked services

- **Nodes stop collecting service output after the update.** Container
  output, systemd journals and listed log files are collected only for
  services marked **Collect output in Forge** (`collect_logs`). Every
  existing service starts unmarked. Mark the services whose output you
  want in Forge, in the service editor or with
  `forge services update <service> --collect-logs true --yes`.
- Containers Forge did not deploy no longer have their output collected.
  Container metrics are unchanged.
- Logs that services send themselves with an ingest key are not affected.
- An agent that is not updated yet keeps collecting everything until it
  is.

See [Container log collection](/docs/concepts/container-logs/#choose-which-services-are-collected).

## Container log lines: messages, exceptions and log signals

- **New container lines are joined differently.** Indented lines that are
  not part of a stack trace, such as a startup banner or a multi-line
  message, now extend the event's message instead of its `exception`. An
  exception name printed on its own line after the message
  (`System.NullReferenceException: …`) joins that event's `exception`.
  Lines left with no text are dropped. A search on `exception` finds fewer
  of these lines than before. Events stored before the update keep their
  form.
- **Migration 0015** adds the `log_signals` table for saved log filters. It
  changes no existing data.

See [Container logs](/docs/concepts/container-logs/#multi-line-events).

## Log ingest: more formats, OpenTelemetry variables, managed keys

- **New variables at the next deploy.** Every container, systemd and
  compose stack service gets `OTEL_EXPORTER_OTLP_LOGS_ENDPOINT` (the node
  listener plus `/v1/logs`) and `OTEL_EXPORTER_OTLP_LOGS_PROTOCOL=http/protobuf`
  next to `FORGE_LOG_URL`. A value the service sets itself wins. An
  OpenTelemetry SDK in a service that already logs elsewhere may start
  exporting to Forge: set these variables on the service to keep its
  current target.
- **Migration 0013** adds `log_ingest_keys.managed` (`0` for every existing
  key). Key objects gain `managed`. Nothing changes until a service turns on
  `inject_log_key`.
- **Update the server before the agents.** An agent of this release accepts
  the new formats and writes them to its spool with a new `fmt` value; an
  older analytics worker does not read those rows.

See [Log ingest formats](/docs/reference/log-ingest-formats/).

## Ingress endpoints: one list and a full editor

Applies to every ingress endpoint (site). Existing endpoints keep working
unchanged: their stored spec is read as before, and an endpoint that uses
none of the new features is sent to the edges in the same form.

| What | After the update |
| --- | --- |
| Where endpoints are listed | One list on **Ingress → Endpoints**, whatever serves them. Each endpoint has a placement: nodes with Nginx, or a cluster's edge group. Stored `edges` and `cluster_id` are still read as the placement |
| Endpoint access and error logs | Each endpoint writes `/var/log/nginx/forge/<name>.access.log` and `/var/log/nginx/forge/<name>.error.log` from its next apply, no longer `/var/log/nginx/access.log`. The Forge traffic log is unchanged. Point any log shipper at the new files |
| New spec fields (`kind`, `rules`, `redirects`, `cache`, `gzip`, `access`, ports, `hsts`, `rate_burst`) | Older agents refuse fields they do not know, so applying an endpoint that uses them fails on an edge that is not updated |
| Basic authentication | A form feature with hashed passwords. `auth_basic_user_file` stays refused in the custom configuration |
| Profile layout **Standalone** | Labelled **Single edge** in the console. The API value stays `standalone` |

:::caution
Update the agent on every edge before you use the new endpoint features.
Then apply each endpoint once so its logs move to the new files.
:::

## Any address: no fixed console URL, agents pin the server key

- **`public_url` is optional.** An existing `forge.toml` keeps it, and it
  stays the pinned address for emails, alerts, SSO and AI connectors. The
  console now also answers on every other name and IP of the server, and
  links built in the console (Add node commands, approval and device links)
  use the address you are on. A `public_url` of `0.0.0.0`, without a scheme,
  or with a path stops the server at start: fix or remove it.
- **Allowed hosts default to `*`.** Nothing is refused after the update.
  Narrow the list in **Settings → Server** if Forge has a domain; see
  [Allowed hosts](/docs/reference/configuration/#allowed-hosts).
- **`trusted_proxies` of `0.0.0.0/0` or `::/0` stops the server at start.**
  List your proxies instead. Trusted proxies now also set the host and scheme
  through `X-Forwarded-Host` and `X-Forwarded-Proto`.
- **Same-origin checks.** WebSocket and `/mcp` requests need a browser
  `Origin` equal to the address the request came in on, or the pinned
  address. A proxy that rewrites `Host` without sending `X-Forwarded-Host`
  from a trusted address breaks live updates on names other than the pinned
  one; see [Reverse proxy headers](/docs/reference/configuration/#reverse-proxy-headers).
- **HSTS** is sent only on HTTPS responses, no longer whenever
  `cookie_secure = true`.
- **Control-plane key.** On first start the server creates a control-plane
  key pair (audited as `agent_key.create`) and serves the agent and
  analytics listeners with a certificate for it. Renewal keeps the key.
- **Existing agents** keep checking the CA and the host name until they
  update. An updated agent receives the key in its next heartbeat reply over
  its existing link and pins it; no re-enrollment is needed. Agents that are
  not updated keep working: their enrolled URL still matches the
  certificate's names.
- **Analytics uploads.** New agents dial the worker on the host of their own
  `server_url`. Older agents keep using `analytics_url`, which the server
  still sends. The worker's upload listener now has its own key: right after
  the update, uploads from pinning agents pause for a few seconds, until
  their next heartbeat pins the worker key. Nothing is lost; the spool keeps
  the data and sends it then.
- **MCP connectors need a pinned address.** MCP OAuth no longer falls back to
  the address an administrator last signed in on. An install without
  `public_url` that used MCP connectors must set a public address, with
  `forge-server public-address set <url>` or in **Settings → Server**, or
  connectors stop authorizing.
- **Loopback is never recorded** as the last administrator address. Signing
  in on `localhost` or `127.0.0.1` still works.
- **After restoring a database backup**, run `forge-server agent-key rotate`
  so the key announcement moves past the one agents last applied; see
  [agent-key rotate](/docs/reference/cli/forge-server/#forge-server-agent-key-rotate).
- **Passkeys** are bound to the name they were registered on, as before when
  that name was `public_url`. On another name, sign in with a password and
  code.

## Agents update to the version in the agent folder's manifest

- **`agent_dist_dir` has a `MANIFEST.json`** with the version of the agent
  binaries there and their SHA-256. Agent updates and rollouts go to that
  version, not to the server's own version. Release packages and the
  self-updater write it; a server update replaces it with the binaries and
  a rollback restores it.
- **A file that does not match the manifest is not handed out.** If you
  copy your own agent builds into the folder, write the manifest again
  (`python3 scripts/dev/dist_manifest.py <dir> <version>`) and restart
  `forge-server`.
- A folder without a manifest works as before: its builds count as the
  server's version.

## Release candidates and dev builds sort below their release

- **Forge orders its own versions like semantic versioning.** A release
  candidate or dev build of `X.Y.Z` (`1.0.0-rc-01`, `1.0.0-dev.<stamp>`) is
  older than `X.Y.Z`. Before, `1.0.0-rc-01` sorted above `1.0.0`, so a
  server on a release candidate was never offered the final release.
  Package versions on nodes keep Debian ordering.
- **An agent is outdated only when it runs an older version** than the
  control plane hands out. An agent on a newer version is listed as
  **ahead** and no rollout, update or automatic update touches it. Before,
  any other version counted as outdated, so a rollout could downgrade an
  agent.
- **Local dev builds are stamped with the next patch version**
  (`0.1.1-dev.<stamp>` while `Cargo.toml` says `0.1.0`), by
  `scripts/dev/local_lab.py`, `scripts/dev/dev.py` and
  `scripts/setup_testing/publish.py`. A dev agent stamped `0.1.0-dev.<stamp>`
  is older than a `0.1.0` server, so a rollout updates it.

## Analytics uploads: current certificates, grouped ClickHouse inserts

- **Update `forge-server` and `forge-analytics-worker` together.** The
  control protocol between them is now version 2. The release package and
  the self-updater ship both; a worker binary left from the older release
  is marked `incompatible` and not started.
- **Only a node's current certificate uploads.** The worker refuses an
  upload whose client certificate is not the node's current one (`403`).
  Agents switch to a renewed certificate on their own; a node that still
  uses a replaced certificate keeps its data in the spool until it
  reconnects.
- **The worker's listener certificate is renewed in place**, at two thirds
  of its 90 days, without a worker restart.
- **ClickHouse and the embedded engine:** a migration sets
  `non_replicated_deduplication_window = 10000` on the six analytics
  tables, so spool files are stored once per table. An insert of rows
  identical to one of the last 10,000 inserts of a table is now dropped as
  a duplicate. Forge never writes such inserts on purpose: log rows carry
  unique ids, and the minute tables already replace duplicate rows.
- **Compose stack services get `FORGE_LOG_URL`** and a
  `forge-node:host-gateway` host entry at their next deploy, unless they
  set them. See
  [Send and search service logs](/docs/guides/application-logs/).

## DuckDB analytics engine

`[analytics] engine = "duckdb"` is new, and it is now the default. It runs
DuckDB inside the analytics worker, so there is no engine process and
nothing to download.

- Existing installs keep their engine: the installer writes `engine` into
  `forge.toml`, and Forge does not change it.
- A `forge.toml` with **no** `engine` key under `[analytics]` used to mean
  `off`; it now means `duckdb`. Set `engine = "off"` to keep analytics off.
- New installs get `duckdb` from `install.sh` unless you pass `--analytics`.
  The Windows installer still defaults to `off`.
- `worker_max_uploads` now defaults to `32` with `duckdb` (`8` otherwise).

- New key: `[analytics] duckdb_memory_mb` (default `256`). With `duckdb`,
  `worker_memory_limit_mb` must be at least `duckdb_memory_mb` plus 256, or
  the server does not start.
- Switching an install to `duckdb` starts with empty history: Forge does not
  copy rows between engines. The old engine's data stays on disk.
- The binary of `forge-analytics-worker` grows by about 50 MB (DuckDB is
  linked in). `forge-agent` does not change.
- `GET /api/v1/analytics/settings` gains a `jobs` list (empty for other
  engines).

## Nodes upload analytics straight to the worker

Agents now keep a disk spool and upload node history, top processes,
container output and application logs to the analytics worker on
`55132/tcp`, not in heartbeats.

- **Open `55132/tcp`** from the nodes to the control plane. Re-running the
  installer opens it in firewalld, ufw or Windows Firewall; open it in any
  network firewall yourself. Until it is open, nodes keep working, but their data
  waits in the spool (512 MiB, 72 hours by default) and the oldest files
  are dropped after that. See [Network ports](/docs/reference/network-ports/).
- New keys: `[analytics] worker_agent_listen`, `worker_agent_url`,
  `worker_max_uploads`, and the sections `[analytics.spool]` and
  `[analytics.listener]`. See [Configuration](/docs/reference/configuration/#analytics).
- If nodes reach the server under a name that is not the host of
  `agent_public_url`, set `worker_agent_url`, and keep its host in
  `agent_hostnames`.
- Services get `FORGE_LOG_URL` at their next deploy. Point their loggers
  at it to log through the node; see
  [Send and search service logs](/docs/guides/application-logs/). The
  server URL keeps working for apps outside the fleet.
- Agents of the previous release keep sending telemetry in heartbeats, and
  the server forwards it, until you [update them](/docs/guides/update-agents/).

## Analytics runs in its own process

Analytics now runs in `forge-analytics-worker`, a child process that
`forge-server` starts and supervises. There is no new service unit.

- The release package and the self-updater install the new binary next to
  `forge-server`. If you update with the self-updater of an older release,
  it does not know the new file: the Analytics settings page then shows the
  worker as not running, and analytics endpoints answer
  `503 analytics_worker_down`. Run the update once more from the new
  release, or install the package with `install.sh`, to add the worker.
- New keys under `[analytics]`: `worker_memory_limit_mb` (default `2048`)
  and `worker_binary`. See
  [Configuration](/docs/reference/configuration/#analytics).
- `GET /api/v1/analytics/status` and `GET /api/v1/analytics/settings` gain a
  `worker` object. While the worker restarts, analytics endpoints answer
  `503 analytics_worker_down`; retry them like `analytics_unavailable`.
- `ingest.max_queued_mb` now counts parsed events in the worker's memory,
  not request bodies. The same value admits less raw data than before.

## Analytics engine limits without cgroups

Forge no longer creates a cgroup for the embedded analytics engine, and
`forge-server` is never limited.

- The CPU cap (`cpu_quota_vcpu`) now pins the engine to whole CPUs, rounded
  up, and sizes its thread pools to match. Restart the engine once after the
  update so the pools follow the cap.
- The hard memory limit is removed. The memory budget
  (`embedded_memory_mb`, setting `memory_budget_mb`) is the engine's own
  cap. A stored `memory_limit_mb` override is dropped on start, and
  `memory_limit_mb` in `forge.toml` is ignored with a warning; delete it.
- `Delegate=cpu memory` is no longer needed. You can remove it from
  `forge-server.service` or its drop-in, then run
  `sudo systemctl daemon-reload && sudo systemctl restart forge-server`.
- With an external ClickHouse, `PUT /api/v1/analytics/settings` now refuses
  `cpu_quota_vcpu` and `memory_budget_mb` with `409 managed_externally`
  instead of reporting them as `external`. The apply status `external`, the
  confirmation `memory_limit_below_usage` and the usage fields
  `hard_memory_limit_bytes` and `cpu_quota_vcpu` are gone; `usage.allowed_cpus`
  is new.

## Projects, environments and services: fresh database required

**Only for installations made before v0.0.1 (November 2026)**, the first public
release; an update from v0.0.1 or later keeps its data. In v0.0.1 the database
schema started again from one baseline migration (`0001_initial.sql`), and
the analytics schema started again at version 1. Forge cannot upgrade a
database or an analytics store made by an earlier build.

:::caution
Install this release on a new, empty data directory. Back up the old data
directory first, then create projects, environments and services again (the
[seed scripts](/docs/development/docker-nodes/) and
`forge services create --file` help). Pointing this release at an old
database is not supported.
:::

The vocabulary is now **Project → Environment → Service** everywhere: the
console, the REST API, the CLI, Cedar and the audit log. There are no
aliases for the old names. See
[Projects, environments and services](/docs/concepts/projects-environments-services/).

| Area | Before | Now |
| --- | --- | --- |
| REST API | `/api/v1/app-groups` | [`/api/v1/projects`](/docs/reference/rest-api/#projects) |
| REST API | `/api/v1/namespaces`, `PUT /namespaces/{id}/app-group` | [`/api/v1/environments`](/docs/reference/rest-api/#environments), `PUT /environments/{id}/project` |
| REST API | `/api/v1/applications/…` (instances, actions, deploy, health, health-summary, storage, releases, deployments, rollback, slots, log-keys) | [`/api/v1/services/…`](/docs/reference/rest-api/#services) |
| Fields and query parameters | `app_group_id`, `namespace_id`, `app_id`, `application_id`, logs `application=` | `project_id`, `environment_id`, `service_id`, logs `service=` |
| Service runtime | `service`, `job`, `container`; `schedule` field; `run` action | `systemd` or `container`. The job runtime, `schedule` and `run` are gone (the durable jobs engine is unchanged) |
| CLI | `forge applications`, `forge namespaces`, `forge apps` | [`forge projects`](/docs/reference/cli/projects/), [`forge environments`](/docs/reference/cli/tenants-environments/), [`forge services`](/docs/reference/cli/services/) |
| CLI flags | `--namespace`, `--app-group`; `--app` on `forge alerts create-rule` and `forge alerts silences create`; `--application` and `--kind application` on `forge nodes files roots add` | `--environment`, `--project`, `--service`, `--service` and `--kind service`. `forge tunnel --app` is unchanged |
| Cedar entity types | `AppGroup`, `Namespace`, `Application` | `Project`, `Environment`, `Service` ([Cedar schema](/docs/reference/cedar-schema/)) |
| Role and access scopes | `app_group:`, `namespace:`, `application:` | `project:`, `environment:`, `service:` |
| Audit actions | `app_group.*`, `namespace.{create,rename,delete,move,set_app_group}`, `application.*` | `project.*`, `environment.{create,rename,delete,move,set_project}`, `service.*` ([Audit](/docs/concepts/audit/)) |
| Alert and silence scopes | `applications`, `namespace` | `services`, `environment` |
| Tag kinds, file root kind | `namespace`, `application` | `environment`, `service` |
| MCP tools | `forge_list_namespaces`, `forge_list_applications`, `forge_get_application` | `forge_list_environments`, `forge_list_services`, `forge_get_service` |
| Console | **Applications**, **Environments**, `/applications`, `/environments`, **Software** | **Projects** (the project explorer), `/projects`, `/services/<service-id>`, **Packages** |

Environment names are now free text (1–100 characters), unique within a
cluster. Unit and container names on the nodes keep the form
`forge-app-<environment>-<service>`.

## Server data is owner-only

Applies to Linux servers. The installer and the server make the data
directory and its database, keys, CA, backups and staged updates readable
by the `forge` service account only (`0700` directories, no group or other
permissions on files). Earlier installs could leave `forge.db` at `0644`
inside a `0700` directory. Nothing to do: re-running the installer or the
next start fixes it. The installer re-owns everything under the data
directory to `forge:forge` (except `initial-admin-password`, which stays
root's) and tightens the modes, so files placed there by hand change owner
too. If the server log says `could not make this file
owner-only`, run the command it names. Tools that read the database or
backups as another user (for example a backup agent) need to run as
`forge` or as root.

## Security review of authorization: what may need attention

- **Automatic package patches** now run as the person who set the policy to
  `auto_patch`, with that person's current roles. Installations set to
  `auto_patch` before this update have no recorded owner and stop patching
  automatically: set the policy again with `forge packages policy
  <installation-id> auto_patch` or in the console. The server log says
  `auto_patch has no recorded owner` for each one.
- **API keys** made before this update keep their expiry. Keys without one
  stay valid; review keys that show **never** under **Expires**. New keys
  expire after 90 days unless you choose **never**.
- **Credential vault**: adding, changing and deleting items needs an
  MFA-verified session (`secret.manage`).
- **Sign-in names**: changing your username or email needs your current
  password, or a step-up if you use MFA.
- **Live events** (`/api/v1/events`) close within 30 seconds when the
  sign-in behind them ends; the console reconnects.

## Container services: mounts outside the service folder need an administrator

Applies to container services with a volume whose host path is outside
`/srv/forge/apps/<environment>/<app>/` and outside the node's
[approved file roots](/docs/guides/approve-file-roots/). Running containers keep
running. The next deploy of such an app needs `stack.privileged` (**Admin**
or **Platform admin**) with an MFA-verified session; for a **Developer**,
an **Operator**, an API key or a connector it returns `403`. To keep deploys
open to them, move the data into the app's folder or approve its folder as a
file root on the node. See [Services](/docs/guides/services/#configuration-sections).

## Object Storage removed

Applies to every install that used **Object Storage**. Forge no longer
installs, connects or manages object stores, buckets, access keys or bucket
grants. The **Object Storage** console pages, the `forge storage` and
`forge services storage` commands, the `/object-stores` and
`/services/{id}/storage` endpoints, the Cedar actions `storage.manage` and
`storage.data`, the `storage.*` audit actions, the agent's object-store
command and the `object_storage` capability are gone. The
`storage_allow_loopback` setting is accepted and ignored with a warning, so
an older `forge.toml` still loads. A new migration drops the object store
tables.

| Store | After the update |
| --- | --- |
| Managed Docker store | Each member's container is adopted as a container service once its node is online, through [container adoption](/docs/guides/adopt-container/). It goes into the store's environment, or the workspace's oldest environment when the store had none; a workspace without any environment keeps the store pending until one exists, and the server logs a warning. The service is named after the store's slug (`<slug>-2`, `-3`… on a clash or for further members of a distributed store), with its `console` link set to the store's console port (`http`, path `/`). The container is not restarted |
| Native (systemd) store | Not adopted. It keeps running untouched on its node, no longer managed by Forge |
| Connected external S3 store | Not adopted. Its record is dropped |

- Root credentials stay in the credential vault as ordinary items, tagged
  `object-storage`. For adopted stores the item is linked to the service.
- Buckets, access keys and grants stay in RustFS; RustFS's own IAM still
  holds the keys. Manage them in the RustFS console.
- Deleting a service never deletes volumes or host paths.
- Distributed RustFS is no longer set up by Forge. Run it as one service per
  node with the peer list in the environment.

## WireGuard remote access removed

Applies to every install that used **Network ▸ Remote access**. Access
gateways, device profiles and the `forge remote-access` commands are gone:
the API port is the only way in. Port tunnels take over, now pointed at a
service (Forge service, stack service, database or SSH) instead of a bare
port, opened by a role on the environment or by an explicit grant under
**Administration ▸ Tunnels ▸ Grants**. The migration drops the
`remote_access` and `access_profiles` tables, removes the Cedar actions
`network.connect`, `network.access` and `network.manage`, and replaces the
`tunnel.ports` allow-lists with the service catalogue. After the agents
update, the `forge-access-watchdog` timer is removed from gateway nodes.
Devices still holding a WireGuard configuration cannot connect: hand out
`forge tunnel open` lines instead. See
[Open a port tunnel](/docs/guides/port-tunnels/).

## Cluster network: routed mode removed

Applies to clusters whose network was saved with **Routed (no encryption)**.
Forge never applied routed mode to nodes, so nothing changes on them. The
network now shows as **encrypted mesh**, and the next **Apply network** sets
up the WireGuard mesh on its members and saves the mode as `mesh`. Saving a
network with `"mode": "routed"` through the API returns `400`. See
[Cluster network](/docs/guides/cluster-network/).

## Terminal certificates bound to one node

Applies to Linux nodes with the browser terminal enabled. After its agent
update, each node accepts only certificates whose principal is
`forge.<server-id>.<login>`; Forge issues those as soon as the node reports
the new setup.

:::caution
If a node also trusts your own SSH user CA, its certificates stop working on
that node after the update, because the principals command applies to every
CA. See [Terminal](/docs/guides/terminal/#what-the-installer-changes-on-a-linux-node).
:::

## Root helper verifies Forge's signature

Applies to Linux nodes. Nothing changes on the server or in the database.

| What | After the update |
| --- | --- |
| Nodes enrolled with this release or later | The installer pins Forge's command key as root. The helper runs only commands Forge signed for this node |
| Nodes enrolled earlier | After their agent update, the new helper pins the key from the agent's `identity.json` the first time it starts, then enforces signatures |
| Scripts that talk to `/run/forge-agent-helper.sock` directly | Refused once the helper has a pin. Use Forge's API instead |

:::caution
First-use pinning trusts a file the unprivileged agent user owns. If a node
might have been compromised before this update, revoke it on the node page
and add it again with a new token, so the installer pins a fresh enrollment
as root.
:::

## Agent command allowlist: removals stay removed

Applies to nodes where you removed names from `allowed_commands` in
`agent.toml`. From this update on, re-running the node installer adds only
command names that are new in that release, and remembers what it offered in
`offered_commands`.

:::caution
The first update after this change cannot tell your earlier removals apart
from names that were never offered, so it adds every missing name once.
After updating, open `/var/lib/forge-agent/agent.toml` on each restricted
node, remove the names again and restart the agent. Later updates keep them
removed.
:::

## Sign-in hardening

Applies to every installation. The only database change is one new column
(`users.totp_last_step`, the last used authenticator code), but some sign-ins
behave differently after the update.

| What | After the update |
| --- | --- |
| Changing your password | Ends every other sign-in of your account: browser sessions, app tokens and AI connector tokens. The browser that made the change stays signed in. API keys keep working |
| Authenticator codes | Each code works once, including the one you type to set up the authenticator. Wait for the next code to sign in again or to verify a second time. A scripted enrollment that reuses its setup code to sign in or step up gets `invalid_mfa` |
| App refresh tokens | Expire 30 days after the original sign-in (`[security] refresh_token_days`), however often they are refreshed. Apps then ask you to sign in again |
| Failed sign-ins | Counted per account and address (10), per address (50) and per account (100) in 15 minutes. An IPv6 address counts as its /64 network. Behind a reverse proxy, list it in `[security] trusted_proxies` so Forge sees the client address |
| Single sign-on | The callback must reach the browser that started the sign-in. A sign-in started in one browser and finished in another fails; start it again |

:::caution
If Forge runs behind a reverse proxy on another host, set `trusted_proxies`
before updating. Otherwise all failed sign-ins count against the proxy's
address, and 50 failures in 15 minutes block sign-in through that proxy for
everyone for a while. A proxy on the same host (loopback) gets no limit by
address, because every visitor shares it. Sign-in then keeps only the
per-account limit of 100 until you list the proxy.
:::

## Custom Nginx blocks: supported directives only

Applies to sites and cluster proxy profiles that have a custom block. Nginx
reads these blocks as root on the edge, so Forge now accepts only directives
from the [supported list](/docs/guides/ingress/#custom-configuration). Directives
that take a file path, change the Nginx process or load code are refused,
for example `root`, `alias`, `try_files`, `auth_basic_user_file`, `access_log`,
`include` and every `*_by_lua*` form. Unix sockets (`unix:`) are refused too.

| What | After the update |
| --- | --- |
| Saved block with a directive outside the list | Stays saved, but **Apply** (and saving it again) fails with `400` and names the directive |
| Saving or applying a non-empty block | Needs `server.command` (MFA) on every edge of the site or cluster |
| Let's Encrypt renewal of a site with a custom block | Runs as the person who last applied the site, who now also needs `server.command` on the edges |

:::caution
Review custom blocks before the next apply. Open each site and each
cluster's proxy profile, remove refused directives, and apply again as a
user with `server.command`. Serve static files with a **Static** rule
instead of `root` or `alias`, and use the endpoint's **Access** section for
basic authentication.
:::

## Compose stacks and containers: stricter host checks

Applies to compose stacks, containers made with **Create container**, and
container services with volumes. Saved definitions stay, but the next check,
**Deploy** or redeploy refuses them until you change them.

| What | After the update |
| --- | --- |
| Read-write bind that contains the stack folder, such as `.:/app` | Refused, because it exposes `compose.yaml` and `.env`. Mount it read-only (`.:/app:ro`) or mount a subfolder |
| Bind, `env_file`, `label_file` or config/secret `file` inside another read-write bind of the same stack | Refused |
| A bind path with a symbolic link in it | Refused on the node, except root-owned system links such as `/var/run` |
| Network named `host` (also as an external network), `container:` or another stack's `service:` mode, `pid`/`ipc`/`uts`/`userns`/`cgroup` set to `container:`, hooks with `privileged: true`, `use_api_socket` | Needs `stack.privileged` |
| Unknown service keys and `provider:` services | Refused. `x-*` extension keys still work |
| **Create container** with network `host` | Needs `stack.privileged`; `none` and `host` become `network_mode` |
| Container app volume on a Docker socket, a system path or Forge's own folders | Refused |

See [Compose stacks](/docs/concepts/compose-stacks/) and the
[compose extensions reference](/docs/reference/compose-extensions/).
