---
title: Run Forge in production
description: Put TLS in front of Forge, require MFA, choose PostgreSQL and back up the data directory of a production control plane.
sidebar:
  order: 5
---

This guide takes a control plane installed with the defaults and makes it
ready for production: public TLS, required MFA, the right databases and
backups. For the trade-offs behind these settings, see the
[Security model](/docs/concepts/security-model/).

## Before you begin

- Forge is installed. See [Installation](/docs/getting-started/installation/).
- You have root on the server (Administrator on Windows) and a DNS name for
  it, for example `forge.example.com`.
- You have a TLS reverse proxy you can run on the server, such as Caddy or
  Nginx (IIS on Windows).

## 1. Put a TLS proxy in front of the console

```diagram
alt: Forge behind Caddy
flow:
  direction: column
  steps:
    - { label: Internet, tone: muted, edge: "443" }
    - { label: Caddy, note: "public TLS, HTTP/2", edge: "`127.0.0.1:3880`" }
    - { label: forge-server, note: "+ SQLite · agents dial in on `:3843` and `:3832` (mTLS)", tone: accent }
```

1. Set these keys in `/etc/forge/forge.toml`
   (`C:\ProgramData\Orbyn Forge\forge.toml` on Windows):

   ```toml
   api_listen = "127.0.0.1:3880"
   public_url = "https://forge.example.com"
   cookie_secure = true

   [security]
   trusted_proxies = ["127.0.0.1"]
   ```

   `public_url` pins the address that emails, alerts, SSO and AI connectors
   use. Without it Forge still answers on any address, and those links use
   the address an administrator last signed in on.

   `trusted_proxies` makes Forge trust the `X-Forwarded-For` and
   `X-Forwarded-Proto` headers of the proxy on this machine. Forge then sees
   each client's own address (for sign-in limits, rate limits and the audit
   log) and that the browser used HTTPS. Without it every client looks like
   `127.0.0.1`, and Forge logs a warning at start and at the first proxied
   request. If `[security]` is already in the file, add the line there.

2. Point the proxy at `127.0.0.1:3880`. With Caddy:

   ```text
   forge.example.com {
     reverse_proxy 127.0.0.1:3880
   }
   ```

3. Restart Forge, then check it answers on the loopback address only and
   through the proxy:

   ```sh
   sudo systemctl restart forge-server
   curl -sS http://127.0.0.1:3880/api/health
   curl -sS https://forge.example.com/api/health
   ```

   Both answer. From another machine, `http://<server-ip>:3880` no longer
   connects, because `api_listen` is now `127.0.0.1`: browsers can reach
   the console only through TLS.

4. Narrow the names the console answers on to the domain, plus the local
   names you use on the server host:

   ```sh
   sudo runuser -u forge -- /opt/forge/forge-server --config /etc/forge/forge.toml allowed-hosts set forge.example.com localhost 127.0.0.1
   sudo systemctl restart forge-server
   ```

   Any other name now gets `421`, which protects against DNS rebinding:
   a web page on another name cannot make browsers talk to your console.
   As a platform admin you can make the same change in the console under
   **Settings → Server → Allowed hosts**, where it applies without a
   restart. See [Allowed hosts](/docs/reference/configuration/#allowed-hosts).

You can add the proxy at any time after the install: nodes already enrolled
keep their address and pinned key, and nothing needs to be re-enrolled.

`agent_listen` (`3843`) and the analytics upload port (`3832`) stay as they
are: they use Forge's internal CA and need no public certificate. Agents
check the server's pinned key, not its name, so any address of the server
works for them. To restrict who may connect at all, see
[Restrict access](/docs/reference/network-ports/#restrict-access). To publish Forge
through a cluster ingress edge instead, see
[Publish Forge on a domain](/docs/guides/publish-forge-on-a-domain/).

## 2. Require MFA for guarded actions

By default MFA is each user's choice: a user who enrolls a factor is asked
for it at sign-in, and no action asks for MFA. Requiring it also makes
sensitive actions, such as opening a terminal, running a command on a node,
granting a role or revealing a vault password, ask for an MFA-verified
session. That way one stolen password is not enough to act on your nodes.

You can switch it in the console, which applies at once, or on the server
host, which also works when nobody can sign in with MFA.

### In the console

You need the **Platform admin** role (`system.update` on the platform) and
an authenticator app or passkey of your own. Forge refuses to turn the
requirement on for someone without a factor, so you cannot lock yourself
out.

1. If you have no factor yet, set one up under **Profile → Password &
   security** (see [Multi-factor authentication](/docs/guides/mfa/)).
2. Open the account menu at the top right, select **Profile**, then the
   **Sign-in & MFA policy** tab.
3. Turn on the **MFA on this server** switch. The badge next to it says
   whether the value comes from `forge.toml` or was **set here**.
4. Read **Require MFA for sensitive actions?** and select **Require MFA**.

The switch is audited as `server.mfa_required.update`. While it is set, it
overrides `[security] require_mfa` in `forge.toml` and the
`FORGE_REQUIRE_MFA` environment variable.

![The Sign-in & MFA policy tab with the MFA on this server switch and the badge that shows where the setting comes from](../../../assets/screenshots/production-setup-mfa-policy.webp)

From the CLI, as a platform admin with an MFA-verified session:

```sh
echo '{"required": true}' | forge api request PUT /api/v1/server/mfa --body @- --yes
```

### On the server host

```sh
sudo /opt/forge/forge-server --config /etc/forge/forge.toml mfa on
sudo systemctl restart forge-server
```

```text
MFA is now required in /etc/forge/forge.toml.
Any MFA setting made in the console is cleared when forge-server starts.
Restart forge-server to apply it: systemctl restart forge-server
```

On Windows, in an elevated PowerShell:

```powershell
& "C:\Program Files\Orbyn Forge\forge-server.exe" --config "C:\ProgramData\Orbyn Forge\forge.toml" mfa on
Stop-ScheduledTask -TaskName "Orbyn Forge"; Start-ScheduledTask -TaskName "Orbyn Forge"
```

The command edits `forge.toml` in place and keeps its comments, owner and
mode. It also clears any console setting at the next start, so a root
user on the host always has the last word. `mfa status` shows the file,
the console setting and the effective value; `mfa off` turns it off. On
Linux you can also choose it at install time with `--mfa required`. See
[MFA is your choice](/docs/security/#mfa-is-your-choice).

:::caution
With MFA off, one stolen password gives root on every node that user can
reach, unless that user enrolled MFA for sign-in. Require MFA on any Forge
that clients or production systems depend on.
:::

## 3. Choose the databases

- **Operational database:** SQLite is built in and suits most installs. For
  large installs, choose PostgreSQL when you install: `--db-local` installs
  PostgreSQL on the same machine, and `--db-url postgres://forge@<db-host>:5432`
  with the password in `FORGE_DATABASE_PASSWORD` uses an existing server.
- **Analytics database:** see
  [Choose an analytics engine](/docs/getting-started/installation/#choose-an-analytics-engine).

Both are covered in [Choose and connect databases](/docs/guides/databases/).

## 4. Back up the data directory

Everything stateful lives in `data_dir` (`/var/lib/forge`, or
`C:\ProgramData\Orbyn Forge\data`):

| Path | Contents | Sensitivity |
| --- | --- | --- |
| `forge.db` (+ `-wal`, `-shm`) | SQLite database | High |
| `keys/master.key` | Key-encryption key for secrets | **Critical** |
| `keys/audit.key` | Audit signing key | **Critical** |
| `audit/` | Signed [checkpoints](/docs/concepts/audit/#checkpoints) of the audit log | Medium |
| `keys/command.key` | Agent command signing key | **Critical** |
| `keys/ssh_user_ca`, `keys/sftp_host_ed25519` | Terminal certificate authority and SFTP gateway host key | **Critical** |
| `pki/ca.key`, `pki/ca.crt` | Internal CA | **Critical** (key) |
| `plugins/` | Verified plugin artifacts | Medium |
| `recordings/` | [Recordings of terminals](/docs/guides/watch-terminals/#watch-a-recording), encrypted | High |
| `backups/` | Database copies taken before each update | High |

The keys matter as much as the database. Secrets in the database are
sealed with `keys/master.key`, the audit chain is signed with
`keys/audit.key`, and agents trust the CA and the command key. A database
without its keys restores rows you cannot use.

1. Take a consistent copy of the database. Either stop the server for the
   copy:

   ```sh
   sudo systemctl stop forge-server
   sudo tar -C /var/lib -czf /root/forge-data-backup.tar.gz forge
   sudo systemctl start forge-server
   ```

   or, to keep Forge running, use SQLite's online backup (needs the
   `sqlite3` tool) and copy the rest of the directory next to it:

   ```sh
   sudo sqlite3 /var/lib/forge/forge.db ".backup '/root/forge.db.backup'"
   sudo tar -C /var/lib -czf /root/forge-data-backup.tar.gz --exclude='forge/forge.db*' forge
   ```

   With PostgreSQL, back up the database with your usual `pg_dump` routine
   and still copy `data_dir` for the keys.
2. Store copies of `keys/` and `pki/` separately and encrypted, for example
   in your password manager's file store or an encrypted bucket. The
   archives above contain them: protect them the same way.
3. Restore on a test machine now and then: install the same Forge version,
   stop it, replace `data_dir` with the backup, fix the owner
   (`sudo chown -R forge:forge /var/lib/forge`) and start it. If the audit
   log then fails verification because the backup is older than the newest
   checkpoint, see
   [After restoring a backup](/docs/concepts/audit/#after-restoring-a-backup).

:::caution
Without `keys/master.key` the secrets in a restored database cannot be read.
Without `keys/audit.key` the server refuses to start.
:::

The Linux installer creates `/var/lib/forge` with mode `0700`, owned by
`forge`. On Windows the folder allows only SYSTEM and Administrators.

## Verify

- `https://forge.example.com` opens the console with a valid certificate.
- `sudo /opt/forge/forge-server --config /etc/forge/forge.toml mfa status`
  ends with `Effective: MFA is required for protected actions`.
- In the console, the account menu shows **MFA-verified session** after you
  sign in with your second factor, and opening a node terminal without it
  asks **Verify it's you**.
- **Observe → Audit log** shows the client's own address in the
  **Source IP** column, not `127.0.0.1`, which proves `trusted_proxies` works.
- A restore of your backup on a test machine starts and shows your nodes.

## Common mistakes

- **Leaving `api_listen` on `0.0.0.0:3880` behind the proxy.** The console
  stays reachable over plain HTTP. Bind it to `127.0.0.1:3880`, unless
  ingress edges on other nodes must reach it (see
  [Publish Forge on a domain](/docs/guides/publish-forge-on-a-domain/)).
- **Forgetting `trusted_proxies`.** Every client looks like `127.0.0.1`,
  so sign-in limits lock everyone out together and the audit log loses
  client addresses.
- **Narrowing allowed hosts without `localhost`.** Local tools on the
  server host then get `421`.
- **Requiring MFA before admins have a factor.** The console refuses for
  you, but other admins without a factor cannot run guarded actions until
  they enrol one.
- **Backing up `forge.db` without `keys/`.**

## Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| `502` from the proxy | Forge is not running, or `api_listen` and the proxy target differ | `sudo systemctl status forge-server`; make both `127.0.0.1:3880` |
| `421 Misdirected Request` | The name you opened is not in the allowed hosts | Run `forge-server … allowed-hosts set` with that name too, then restart, or use **Settings → Server** |
| Forge logs a proxy warning at start or at the first proxied request | `trusted_proxies` is empty while a proxy sends `X-Forwarded-For` | Add `127.0.0.1` (or the proxy's address) to `[security] trusted_proxies` and restart |
| Turning on **MFA on this server** fails with `mfa_not_enrolled` (`409`) | You have no authenticator app or passkey | Set one up under **Profile → Password & security**, then try again |
| The switch is back to the file's value after a restart | Someone ran `forge-server mfa on\|off`, which clears the console setting at the next start | Expected: the file decides. Use the switch again, or the command |
| `mfa status` shows `Environment: FORGE_REQUIRE_MFA … is set` | An environment variable overrides the file | Remove it from the service's environment, or set it to the value you want |
| Nobody can run guarded actions after MFA is on | They have no factor | Each person enrols one under **Profile → Password & security**; to undo, run `forge-server mfa off` on the host and restart |

## Next steps

- [Hardening](/docs/security/hardening/)
- [Multi-factor authentication](/docs/guides/mfa/)
- [Update Forge](/docs/guides/update-forge/)
- [Network ports](/docs/reference/network-ports/)
