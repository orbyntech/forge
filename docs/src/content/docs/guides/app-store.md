---
title: App Store
description: Install runtimes, databases, web servers and platform plugins on one or many nodes, manage them and keep them updated, from the console or the forge CLI.
sidebar:
  order: 4
---

This guide shows you how to install a package from the App Store on one or
many nodes, start, stop and remove it, and keep it updated. Forge installs
from the operating system's package manager and runs one durable job per
node, so an install on ten nodes is ten jobs you can follow side by side. In
the console the catalogue is the **Catalogue** section of
**Workloads → Templates**.

## Before you begin

- **Permissions:**

  | Task | Cedar action | Roles |
  | --- | --- | --- |
  | Browse the catalogue and the installed packages | `view` | Every role |
  | Install, remove, start, stop, restart and update packages | `package.manage` on the node, with an MFA-verified session when MFA is required | **Operator**, **Admin**, **Platform admin** |

  Every action is audited.
- **A supported OS** on each node. See
  [Where packages come from](#where-packages-come-from); Windows nodes take
  only a few packages.
- **Docker Engine first** for container packages (SQL Server, RustFS). A Docker
  Engine that was on the node before Forge counts too.

## Steps

### 1. Find the package

**In the console**

1. Open **Workloads → Templates** and scroll to **Catalogue**.
2. Narrow the list with **Search templates**, a category, or **Any type**
   (**Container**, **Native install**, **Plugin**). Cards show the default
   version, how many nodes have the package, and **Windows too** when it
   installs on Windows.
3. Select a package's name to read its page: what Forge uses it for, its
   settings, the variables it gives services and where it is installed.

The full App Store page is at `/app-store`. The command palette action
**Install a package** (<kbd>Ctrl</kbd>+<kbd>K</kbd>), **Add package** on a
node's **Packages** tab and the **Install** links on its **Docker** tab open
it too.

![The Templates page with the Catalogue section filtered to Databases, showing database templates as cards](../../../assets/screenshots/app-store-catalogue-databases.webp)

**With the CLI**

```sh
forge packages catalog
```

```text
ID          NAME           CATEGORY    KIND       OS              SUMMARY
postgresql  PostgreSQL     databases   native     linux, windows  The PostgreSQL server from the official PGDG repository.
docker      Docker Engine  containers  native     linux           Container runtime. Forge manages containers on nodes that h…
sqlserver   SQL Server     databases   container  linux           Microsoft SQL Server for Linux, run as a container.
```

Cells longer than 60 characters are cut with `…`.

The `ID` column is what you pass to `--package`. Use `-o json` to see each
package's `versions` and `params` (setting keys, defaults and choices).

### 2. Install it

**In the console**

1. Select **Install** on the package's page, or **Deploy** on its card. The
   installer has four steps: **Nodes**, **Version**, **Settings** and
   **Review**.
2. **Nodes:** tick one or more nodes. A node is greyed out with
   **OS not supported**, or **needs … first** when a required package (such
   as Docker Engine) is missing; a node that already has the package says
   **<version> installed — reinstall**. For Docker Engine, **Docker <version> found**
   marks a node that already has it from elsewhere. Forge uses that engine, so
   you do not need to install it. If you still do, the installer replaces the
   distribution's Docker packages with Docker CE, and containers on that node can
   restart. Nodes report their Docker version once a day and after an agent
   update, so a new one can take a day to show.
3. **Version:** choose the version. The list shows what your nodes can install,
   newest first, and starts on the recommended one; see
   [Choose a version](#choose-a-version).
4. **Settings:** packages with a **Listen on** setting default it to
   `localhost`, so a database is not reachable from the network until you choose
   `all`. Licences that need acceptance, such as the SQL Server EULA, must be
   ticked.
5. **Review:** check the package, version, settings and nodes, then select
   **Install on <n> nodes**.
6. Follow the install: each node gets a tab with its live install log. You
   can close the window; the installs continue and the output stays in
   **Observe → Jobs**.

Forge checks every node before it starts, so an install starts everywhere
or nowhere. Before a first install, it also checks that the package's port is
free on the node, and stops with the name of the program using it.

![The install wizard's Review step listing the template, the environment and two selected nodes](../../../assets/screenshots/app-store-install-review.webp)

**With the CLI**

```sh
# Docker Engine on two nodes, default version
forge packages install --package docker --node lab-b --node lab-c

# The versions of PostgreSQL 17 that lab-c offers
forge packages versions postgresql --node lab-c --search 17.

# Exactly PostgreSQL 17.10 on one node, listening on every interface
forge packages install postgresql --version 17.10 --node lab-c \
  --param port=5432 --param bind=all
```

`--version` takes an exact version, or a channel such as `17` for the newest
version the node knows. Without it, the CLI takes the package's first channel. Missing `--param` keys take their defaults. The command returns once
the `package.action` jobs are queued, one per node; with `-o json` each
element holds the `installation` and its `job`. Wait for a job with
`forge jobs wait <job-id>`.

#### Choose a version

The list is what the package repositories of the chosen nodes offer, including
the vendor's repository that the install would add. For container packages it
is the tags of the image. Forge reads it again once a day; **Refresh** reads it
now, for this package only and at most every five minutes. The time of the last
read is shown next to it.

- **Recommended** marks the newest version with long-term support, or the
  newest release where the vendor has none. **End of life** marks a line that
  gets no more fixes.
- Previews, betas and release candidates are hidden until you turn on
  **Show pre-releases**.
- Nodes with different systems can offer different versions. The installer
  names the nodes that cannot install the one you chose.
- When a node or registry cannot be reached, the last list stays, marked as
  old. Without any list you can still install the newest version of a channel,
  such as **Newest of 17**.

An exact version stays where it is: Forge holds the package, so an
`apt upgrade` or `dnf upgrade` on the node does not move it, and only an update
from Forge does. A channel install is not held. Container packages always run
the exact tag, never `latest`.

![The version list of the PostgreSQL installer: versions grouped by release line, newest first, with recommended, latest and end of life badges, light theme](../../../assets/screenshots/app-store-version-picker.webp)

![The version list of the PostgreSQL installer: versions grouped by release line, newest first, with recommended, latest and end of life badges, dark theme](../../../assets/screenshots/app-store-version-picker-dark.webp)

:::note
Listing versions needs a current agent on the node. Older agents install
channels only.
:::

### 3. Check what is installed

**In the console:** **Installed packages** (`/apps-installed`, a tile on
**Applications**) and the **Packages** tab of each node show what runs
where. Expand a row for its variables, error and last job.

**With the CLI:**

```sh
forge packages installed
forge packages installed --node lab-c
```

```text
ID                                    PACKAGE     NODE   VERSION           STATUS      STATE    POLICY
01900000-0000-7000-8000-000000000041  docker      lab-c  29.10.2 (stable)  installed   running  notify
01900000-0000-7000-8000-000000000045  postgresql  lab-c  16                installing  -        notify
```

`VERSION` is the version that runs, then the channel it was installed from. It
is the channel alone until the node reports a version.

`STATUS` is the installation's lifecycle in Forge (`installed`, `failed`, or
a busy state such as `installing`). `STATE` is the service state the last job
reported (`running`, `stopped`, or `-` until one has).

### 4. Start, stop, restart or uninstall it

**In the console:** open an installation's row menu on **Installed
packages** or the node's **Packages** tab and select **Start** or **Stop**,
**Restart** or **Uninstall**.

**With the CLI:** use the installation id from `forge packages installed`:

```sh
forge packages action <installation-id> restart
forge packages action <installation-id> status --yes     # refresh STATE
forge packages action <installation-id> uninstall
```

The command asks ``Run `restart` on installation <id>?``; type `yes`, or pass
`--yes`. `uninstall` asks you to type the package's name instead, and `--yes`
cannot skip that. `status` and `versions` only read state; `install` runs the
install again to repair it.

:::caution
`stop`, `restart` and `uninstall` interrupt the service and every service on
the node that uses it. Uninstalling a database package does not keep a
backup.
:::

### 5. Use what it gives your services

Each package writes its connection details to `/etc/forge/pkgs/<package>.env`
(mode `0600`), as `FORGE_PKG_<PACKAGE>_*` variables. For example PostgreSQL
writes `FORGE_PKG_POSTGRESQL_HOST`, `_PORT`, `_USER`, `_PASSWORD` and
`_URL`. Generated passwords and keys are created on the node and stay there;
the console shows the variable names with secret values redacted. Services
on the node can load the file as an `EnvironmentFile`; see
[Services](/docs/guides/services/).

### 6. Keep it updated

**In the console**

1. Open **Package updates** at `/apps-updates` (the sidebar has no entry; use
   the address or the command palette).
2. Read each row:
   - the installed build (for example `17.6-1.pgdg24.04+1`) and the version
     the running service reports;
   - the available build that the node's own repositories offer, and the
     size of the update: security / packaging (same version, new package
     revision), patch, minor or major;
   - the vendor's release line: LTS, latest, and how long until end of life.
     When the vendor has a newer build than your node's repositories, the
     row says **released upstream · not on this node yet**.
3. Select **Check now** to ask the nodes straight away. Forge also asks every
   node every six hours, each at its own moment within 15 minutes, so the
   nodes do not all refresh their package lists at once.
4. Select **Update**. The dialog lists the services on that node that use the
   package, because the service restarts and there is a short outage.
   A new major version of a package with data, such as a database, also needs
   you to confirm that you made a backup: Forge takes none, and there is no way
   back.
5. Not now? **Skip this version** hides it until a newer one is out, and
   **Remind me in 7 days** hides the installation's updates for a week.
6. Optional: set the row's update policy to **Notify me** (the default) or
   **Auto-apply patches**. With auto-apply, security, packaging and patch
   updates are applied on the next six-hourly check; minor and major updates
   still wait for you.

Forge installs exactly the build shown, keeps your configuration files, and
checks that the service reports the new version. If it does not, the update
is marked failed and tells you what to do. For packages without data (runtimes,
web servers, tools), **Go back** installs the version from before the last
update. Databases and storage never go back over existing data. When the new
image of a container package does not stay up, the container from before the
update runs again.

A newer version also shows on the dashboard, on the package and node pages, and
once per version under the bell. To get it by email, Slack or webhook, create an
alert from the template **Package update available**; see
[Alert templates](/docs/guides/alert-templates/).

![The dashboard card listing three package updates with their size, light theme](../../../assets/screenshots/dashboard-updates-card.webp)

![The dashboard card listing three package updates with their size, dark theme](../../../assets/screenshots/dashboard-updates-card-dark.webp)

**With the CLI**

```sh
forge packages check                                     # ask the nodes now
forge packages updates                                   # only packages with a newer build; --current adds the rest
forge packages update <installation-id>                  # install the candidate build
forge packages skip <installation-id>                    # hide this version
forge packages remind <installation-id> --days 7         # hide its updates for a week
forge packages rollback <installation-id>                # back to the version before
forge packages policy <installation-id> auto_patch --yes # or notify
forge packages releases                                  # vendor release lines and end-of-life dates
```

Packages that move together (for example `postgresql-17` and
`postgresql-client-17`, or every `php8.3-*` package) update to the same
build in one step. Because packages come from the distribution's package
manager, you can still update a package that is not held by hand on the node
(`apt-get upgrade`); Forge picks up the new build on its next check.

## Catalog

| Category | Packages |
| --- | --- |
| Runtimes | PHP-FPM 7.4–8.4 (side by side, extension picker), Python 3, Node.js 20/22/24, Java (Temurin 17/21/25), .NET 8/9/10, Go |
| Web | Nginx, Apache HTTP Server, HAProxy, Caddy, Tomcat |
| Databases | PostgreSQL 15–18, MySQL 8.4/8.0, MariaDB, Redis, Valkey, Memcached, MongoDB 7/8, ClickHouse, InfluxDB 2, Elasticsearch 8/9, OpenSearch 2/3, SQL Server (container) |
| Messaging | RabbitMQ (with management UI), Mosquitto (MQTT) |
| Monitoring | Grafana, Loki, Prometheus, node exporter, Zabbix agent 2 |
| DevOps | Jenkins LTS, GitLab CE |
| Storage | RustFS (S3-compatible, container). To run RustFS as a service with a services file instead, see [Run RustFS as a service](/docs/guides/run-rustfs-service/) |
| Containers | Docker Engine |
| DNS | PowerDNS (authoritative, HTTP API) |
| Tools | Certbot (Let's Encrypt for Ingress, renewals reload Nginx), Keepalived (virtual IP for edges on one LAN) |

More packages and integrations are planned; see the [roadmap](/docs/roadmap/).

### Where packages come from

Forge installs from the operating system's package manager, so packages run
as the distribution's services and can still be updated by hand on the node:

| Node | Package manager | Supported |
| --- | --- | --- |
| Debian 12, Ubuntu 22.04/24.04 | apt | every package |
| RHEL, Rocky, Alma 9 | dnf (EPEL, Remi, PGDG or the vendor's repository where needed) | every package except where noted on its card (Prometheus depends on EPEL) |
| Windows 11, Windows Server 2025 | winget | PostgreSQL, Node.js, Java (Eclipse Temurin), .NET |

Vendor repositories are added with their signing keys (for example PGDG for
PostgreSQL, NodeSource, Adoptium, MongoDB, Docker, Grafana, Elastic,
OpenSearch, ClickHouse, InfluxData, Team RabbitMQ, Jenkins, GitLab, Zabbix).

When a package's port is bound to all interfaces, Forge opens it in the
first host firewall that applies, and closes it again when you remove the
package:

| Firewall on the node | What Forge does |
| --- | --- |
| firewalld, running | Adds the port permanently and reloads |
| ufw, active | `ufw allow <port>/tcp` |
| Raw `iptables` whose `INPUT` chain refuses by default (a `DROP` policy, or a final `REJECT` or `DROP` rule, as on some cloud Ubuntu images) | Inserts `-p tcp --dport <port> -m comment --comment forge-package -j ACCEPT` at the top of `INPUT` and saves the rules: with `netfilter-persistent save`, else to `/etc/iptables/rules.v4`, else to `/etc/sysconfig/iptables`. When none exists, the install log warns that the rule is lost on reboot |
| An nftables `input` chain that drops or rejects | Nothing. The install log warns that the chain may block the port; Forge does not edit nftables rules, so open the port yourself |
| None of these | Nothing |

On RHEL, Forge also sets the SELinux port label or boolean a package needs
(for example `httpd_can_network_connect` for Nginx).

Go comes from go.dev, in one folder per release line. SQL Server and RustFS run as containers and need **Docker Engine** on
the same node; Forge refuses to start them otherwise. Deploying a container
service is different: it installs Docker Engine on a node that has none (see
[`forge services deploy`](/docs/reference/cli/services/#forge-services-deploy)).
Docker is a package too: nothing is installed by default.

On Windows, winget must be present (it ships with Windows 11 and Windows
Server 2025; install App Installer on Server 2022). The agent service runs the
install itself, keeps generated secrets in `C:\ProgramData\OrbynForge\pkgs`
(readable by SYSTEM and Administrators only) and installs exactly the build
shown, like on Linux.

### Where things go

Every Linux node uses the same layout:

| Path | Contents |
| --- | --- |
| `/opt/forge/pkgs/<package>/<version>/` | Files a package brings itself (.NET, Go…) |
| `/var/lib/forge/pkgs/<package>/` | Package data |
| `/etc/forge/pkgs/<package>.env` | `FORGE_PKG_<PACKAGE>_*` variables (mode 0600) |
| `/srv/forge/apps/<environment>/<app>/` | Your services (see [Services](/docs/guides/services/)) |

### Example: a three-node layout

1. *lab-a*: install **PostgreSQL** (or SQL Server after Docker) and **Redis**.
2. *lab-b* and *lab-c*: install **Docker Engine**, or a runtime such as
   **Python** or **.NET** for apps run as system services.
3. Two edge nodes: **Nginx** plus **Keepalived** (one MASTER, one BACKUP).

### Security

- No scripts over the wire. Recipes are compiled into the node's
  `forge-agent-helper`. Forge sends only *package, version, action* and typed
  parameters (ports, fixed choices, identifier lists, addresses), which the
  helper validates again before running anything.
- Root only through the helper. The agent stays unprivileged; the helper
  runs as root and serves a socket only root and the `forge-agent` user can
  use.
- Passwords stay on the node, in its env file.

## Verify

- **Installed packages** lists the package on each node with status
  `installed` and state `running` (packages without a service have no
  state).
- `forge packages installed --node <node-name>` shows the same.
- For packages that give services variables,
  `/etc/forge/pkgs/<package>.env` exists on the node.
- **Observe → Audit log** lists `package.install` with the nodes.

## Troubleshooting

### Common mistakes

- **Expecting a database to be reachable from other nodes.** **Listen on**
  defaults to `localhost`. Reinstall with `all` (`--param bind=all`), and
  check the firewall messages in the install log.
- **Installing SQL Server or RustFS before Docker.** Install **Docker
  Engine** on the node first.
- **Using a package id that does not exist.** IDs are the catalog's, for
  example `postgresql`, not `postgres`. Check `forge packages catalog`.
- **Updating during business hours.** An update restarts the service; plan a
  short outage.

### Error messages

| Symptom | Cause | Fix |
| --- | --- | --- |
| The install stops with the name of a program | The package's port is already in use | Stop or move that program, or choose another port |
| SQL Server or RustFS refuses to start | **Docker Engine** is not on the node | Install **Docker Engine** first |
| A package is not offered for a Windows node | Only PostgreSQL, Node.js, Java and .NET install through winget | Use a Linux node |
| winget is missing on Windows Server 2022 | winget does not ship with it | Install App Installer |
| The package runs but other machines cannot reach its port | It listens on `localhost`, an nftables `input` chain blocks it, or an iptables rule was not saved and the node rebooted | Read the install log for a firewall warning. Choose `all` for **Listen on**, open the port in nftables yourself, or install `netfilter-persistent` (Debian, Ubuntu) and reinstall |
| An update is marked failed | The service did not report the new version | Restart the service on the node, then **Check now** |
| ``no update candidate for installation …: run `forge packages check` first`` | Forge has no candidate build yet | Run `forge packages check`, then try again |
| A Prometheus install fails on RHEL | It depends on EPEL | Enable EPEL on the node |
| `… is not offered on <node>` | That node's repositories do not have the version | Choose a version the node lists, or refresh the list |
| `the agent on … is too old to install an exact version` | The agent predates version lists | [Update the agent](/docs/guides/update-agents/), or install a channel |
| `… is installed; use Update to move it to …` | The package is on the node at another version | Update it instead of installing it |
| CLI exit `7` | A required package is missing on a node, or the installation is busy | Install the requirement first, or wait for the running action |

## Next steps

- [Services](/docs/guides/services/) to use runtimes and package
  variables.
- [Run RustFS as a service](/docs/guides/run-rustfs-service/).
- [Containers](/docs/guides/containers/)
- [`forge packages` reference](/docs/reference/cli/packages/)
