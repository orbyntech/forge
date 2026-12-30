---
title: Choose and connect databases
description: Pick SQLite or PostgreSQL for the operational database and an engine for analytics, at install time or later, and check that Forge can use them.
sidebar:
  order: 60
---

This guide shows you how to choose where Forge keeps its data and how to
check that it can use it. Forge has two databases:

- The **operational** database holds users, access, nodes, services, jobs
  and the audit log. It is SQLite (the default) or PostgreSQL.
- The **analytics** database holds node history and logs. It is DuckDB
  inside Forge's analytics worker (the default), the embedded ClickHouse
  engine that Forge runs on the same machine, a ClickHouse server, or off.

For why there are two and how to choose, see
[Analytics](/docs/concepts/analytics/#choosing-engines). For every key, see
[Configuration](/docs/reference/configuration/#databases).

## Before you begin

- **Root access.** You run the installer as `root` (Linux) or as
  Administrator (Windows).
- **For a PostgreSQL server you run yourself:** PostgreSQL 13 or later, and a
  login role for Forge. To let Forge create the database, the role needs
  `CREATEDB`. Otherwise an administrator creates the database first.
- **Platforms:** the embedded ClickHouse engine runs on Linux `x86_64` and
  `aarch64` only. On Windows, the installer defaults analytics to `off` and
  accepts `clickhouse` or `duckdb`; DuckDB on Windows is not verified yet.
- **When to decide:** choose at the first install. `--db` and `--analytics`
  write a new configuration; an upgrade keeps the existing one. Moving data
  between operational databases is not supported.

Pick a setup:

| Setup | Operational | Analytics | Use it for |
| --- | --- | --- | --- |
| Single box | SQLite | DuckDB | Labs and small fleets; nothing else to install |
| Typical | PostgreSQL | DuckDB | Teams that already run PostgreSQL, up to about 100 nodes with moderate logging |
| Large | PostgreSQL | ClickHouse | Large fleets and high log volume |

## Steps

### 1. Choose the operational database

**SQLite (default).** Run the installer without database options. Forge
keeps `forge.db` in its data folder. Nothing else to do.

**PostgreSQL on this machine.** Run the installer with `--db-local`. It
installs PostgreSQL from the system packages (`apt-get` or `dnf`), creates a
login role `forge` with `CREATEDB` and a generated password, and stores that
password in `/etc/forge/db-password` (mode `0600`):

```sh
sudo ./install.sh --db-local --db-name forge_op
```

On RHEL-likes it also initialises the cluster and switches local TCP logins
in `pg_hba.conf` from `ident` to `scram-sha-256`.

**An existing PostgreSQL server.** Put the password in the environment and
give the installer the server address without the password and without the
database name:

```sh
export FORGE_DATABASE_PASSWORD='<password>'
sudo -E ./install.sh --db-url postgres://forge@<db-host>:5432 --db-name forge_op
```

`sudo -E` passes the variable through to the installer. Why not in the URL:
URLs end up in logs and process lists, so Forge refuses a URL that holds a
password. The installer stores the password in `/etc/forge/db-password`
(mode `0600`).

On a Windows control plane you built from source:

```powershell
$env:FORGE_DATABASE_PASSWORD = '<password>'
.\install.ps1 -DbUrl postgres://forge@<db-host>:5432 -DbName forge_op
```

In both cases the installer runs `forge-server db check --create`:

- A missing database is created.
- An existing empty database, or one that already holds Forge, is reused.
  Forge never drops or recreates a database.
- A database with other tables is refused unless you pass
  `--allow-shared-db` (`-AllowSharedDb` on Windows).

### 2. Choose the analytics database

Pass `--analytics` with `duckdb` (the default), `chdb` (the embedded
ClickHouse engine; `embedded` is accepted as the older name), `clickhouse`
or `off`:

- `duckdb` needs no download and no server. It suits installs up to about 100
  nodes with moderate logging; see
  [The DuckDB store](/docs/concepts/analytics/#the-duckdb-store) and the
  [benchmark](/docs/development/benchmarks/#analytics-duckdb-against-chdb).
- `chdb` runs a ClickHouse engine on `127.0.0.1`. You install the engine
  binary separately (step 3).
- `clickhouse` uses your ClickHouse server or ClickHouse Cloud. Add
  `--analytics-url` and put the password in `FORGE_ANALYTICS_PASSWORD`:

  ```sh
  export FORGE_ANALYTICS_PASSWORD='<password>'
  sudo -E ./install.sh --db-local --analytics clickhouse \
    --analytics-url https://default@<clickhouse-host>:8443
  ```

- `off` keeps only live views: no node history, no stored container logs.

The analytics database is named after the operational one with `_analytics`
added (`forge_op_analytics`), unless you pass `--analytics-name`.

The interactive installer asks the same questions when you run it on a
terminal without options.

### 3. Install the embedded engine (only for `chdb`)

The engine is a separate download, so `forge-server` stays small.

1. Download the ClickHouse engine binary for your architecture and note its
   SHA-256 from the same source.
2. Install it. Forge checks the hash before it copies the file, and refuses a
   file whose hash differs:

   ```sh
   sudo -u forge /opt/forge/forge-server --config /etc/forge/forge.toml \
     analytics install --binary /tmp/clickhouse --sha256 <sha256>
   ```

   ```text
   installed the analytics engine at /var/lib/forge/analytics/bin/clickhouse
   set [analytics] engine = "embedded" and restart forge-server: systemctl restart forge-server
   ```

3. Make sure `forge.toml` has `[analytics] engine = "embedded"`, then restart
   Forge:

   ```sh
   sudo systemctl restart forge-server
   ```

Forge starts the engine on `127.0.0.1` with a generated password and a 1 GiB
memory budget (`[analytics] embedded_memory_mb`). You can change the budget
and a CPU cap later without editing `forge.toml`; see
[Configure analytics retention and limits](/docs/guides/analytics-settings/).

## Verify

1. Check the operational database. It changes nothing without `--create`:

   ```sh
   sudo -u forge /opt/forge/forge-server --config /etc/forge/forge.toml db check
   ```

   ```text
   database: postgres://forge:***@<db-host>:5432/forge_op
   server:   PostgreSQL <version> on x86_64-pc-linux-gnu, compiled by …
   contents: Forge database with <n> tables; migrations bring it up to date
   usable:   yes
   ```

   The `server:` line appears only for PostgreSQL, and a `created:` line
   appears when `--create` made the database. The command exits `0` when
   Forge can use the database and `4` when it cannot.
   `--json` prints the same report as one JSON object for scripts.

2. Show the settings. Passwords appear as `***`:

   ```sh
   sudo -u forge /opt/forge/forge-server --config /etc/forge/forge.toml db show
   ```

   ```text
   operational: postgres://forge:***@<db-host>:5432/forge_op
   analytics:   engine=Duckdb database=forge_op_analytics
   ```

3. Check the analytics database from the CLI. `ready` is `yes` once the
   schema is in place, about a minute after start:

   ```sh
   forge nodes analytics
   ```

   The answer also shows the `engine`, the `last_error`, the rows waiting
   for the next write (`pending_rows`) and the worker's state.

4. In the console, open **Settings → Analytics**. The panel names the engine
   (for example **DuckDB (recommended for small installs)** or **Embedded
   ClickHouse**) and the analytics worker's state. With analytics off, it
   shows **Analytics is off**.

![Settings, Analytics tab: the DuckDB engine panel and the running analytics worker](../../../assets/screenshots/databases-analytics-engine.webp)

## Troubleshooting

### Common mistakes

- **A password in `--db-url`.** The installer stops. Use
  `FORGE_DATABASE_PASSWORD`.
- **Forgetting `sudo -E`.** Plain `sudo` drops `FORGE_DATABASE_PASSWORD`, so
  the installer has no password.
- **Pointing Forge at a database another application uses.** Forge refuses
  it. Give Forge its own database; `--allow-shared-db` is for the rare case
  where a database must be shared.
- **Choosing `chdb` without installing the engine.** Analytics stays not
  ready until you run `forge-server analytics install` and restart.
- **Choosing ClickHouse for a small fleet.** DuckDB needs nothing to run and
  is enough up to about 100 nodes.

### Error messages

| Symptom | Cause | Fix |
| --- | --- | --- |
| `missing, and this role may not create databases. Ask an administrator to run: CREATE DATABASE forge_op OWNER <role>;` | The role lacks `CREATEDB` | Ask an administrator to run that statement, then run the installer again |
| `… tables that are not Forge's; pass --allow-shared …` | The database holds another application | Use another `--db-name`, or pass `--allow-shared-db` |
| `Forge tables from a newer Forge build; upgrade this server first` | The database was used by a newer Forge | Install that Forge version or newer |
| `put the database password in password_file or the environment, not in the url` | The URL contains a password | Remove it from the URL and use `FORGE_DATABASE_PASSWORD` |
| `cannot reach …` | Network, firewall or `pg_hba.conf` | Allow the Forge server's address in `pg_hba.conf` and the firewall |
| ``the embedded analytics engine is not installed; run `forge-server analytics install` `` in the log | No engine binary | Run `forge-server analytics install`, then restart |
| `forge nodes analytics` shows `ready` `no` | The engine is starting, or the ClickHouse server cannot be reached | Wait a minute; then read `last_error` and check the URL, password and firewall |

## Next steps

- [Check and clear the data store](/docs/guides/data-store/): sizes, old history
  and free room
- [Configuration reference](/docs/reference/configuration/#databases)
- [`forge-server db`](/docs/reference/cli/forge-server/#forge-server-db)
- [Configure analytics retention and limits](/docs/guides/analytics-settings/)
- [Analytics concepts](/docs/concepts/analytics/)
