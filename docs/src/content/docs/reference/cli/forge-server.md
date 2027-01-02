---
title: forge-server
description: Every forge-server command and flag, with types, defaults, examples, sample output and exit codes.
sidebar:
  order: 90
---

`forge-server` is the Orbyn Forge control plane. One binary runs the server
(`serve`), creates the first administrator (`init`), recovers access
(`reset-mfa`, `reset-password`), sets the account mail server (`system-email`), switches MFA on or off (`mfa`), sets the elevated-token policy
(`elevated-tokens`), checks the database schema (`check-migrations`), makes an
enrollment token for a node on this host (`enroll-token`), prints the
configuration (`config`) and signs releases in CI (`release`).

On a Linux package install the binary is `/opt/forge/forge-server`, the
configuration is `/etc/forge/forge.toml` and the service runs as the `forge`
user. On Windows it is `C:\Program Files\Orbyn Forge\forge-server.exe` with
`C:\ProgramData\Orbyn Forge\forge.toml`, and the server runs as SYSTEM (a
scheduled task). Run maintenance commands as the service user (Linux) or from
an elevated prompt (Windows), so files in the data directory keep their owner.

## Synopsis

```text
Usage: forge-server [OPTIONS] [COMMAND]

Commands:
  serve      Runs the control plane (default)
  init       Creates the first platform administrator. The password is read from FORGE_ADMIN_PASSWORD or, if unset, from the first line of stdin
  reset-mfa  Recovery on the server host: removes a user's passkeys and authenticator app, revokes their API keys and signs out all their sessions, so they can sign in with their password and enroll again. Audited
  reset-password    Recovery on the server host: sets a new password for a user who lost theirs, under the normal password policy, and signs out all their sessions. The password never comes from an argument: `--generate` prints a new one once, `--password-stdin` reads the first line of stdin. Works whether or not the server is running. Audited
  config     Prints the effective configuration
  mfa               Whether MFA is required on this server: `status`, `on` or `off`. Edits `[security] require_mfa` in forge.toml; restart to apply
  elevated-tokens   Whether API keys and service-account tokens marked elevated may run MFA-guarded actions: `status`, `on` or `off`. Edits `[security] allow_elevated_tokens` in forge.toml; restart to apply
  public-address    The public address people use in links (alert emails, webhooks, approvals): `get`, `set <url>` or `clear`. Stored in the database, like the console's Settings page; `clear` falls back to `public_url`. Audited as system:forge. Restart a running server to apply it there
  system-email      The SMTP server Forge sends account mail through (password reset links and notices): `get`, `set`, `clear` or `test --to <address>`. Stored in the database, like the console's Settings page; a running server uses a change at once. Audited as system:forge
  allowed-hosts     The hosts the console answers on: `get`, `set <pattern>...` or `clear` (back to `*`, any host). Patterns: `*`, a host name or IP, or `*.example.com`. Other hosts get 421. Audited as system:forge. Restart a running server to apply it there
  agent-key         The control-plane key agents pin: `show` the current and next fingerprints, `list` the keys and which agents have them, or `rotate` (once agents have the next key; `--now` at once). Audited as system:forge. A running server applies a rotation within a minute
  check-migrations  Exits non-zero when the database has applied migrations this binary does not know (it is older than the database). Used by the self-update dry run; never changes the database
  analytics         The embedded analytics engine: install its binary
  db                The operational database: test it, create it, show the configuration
  audit             The audit log's key and checkpoints: `accept` or `new-key`
  enroll-token      Creates an enrollment token for a node on this host (installer use). Creates the cluster if it is missing. Prints only the token on stdout. Run as root on the server host; audited as system:forge
  release    Release signing (CI): `keygen` prints a new key pair; `sign <file>` prints the base64 signature of a file (key in FORGE_RELEASE_KEY)
  help       Print this message or the help of the given subcommand(s)

Options:
  -c, --config <CONFIG>  Path to forge.toml [env: FORGE_CONFIG=]
      --json-logs        Log as JSON lines
  -h, --help             Print help
  -V, --version          Print version
```

## Global options

Every command accepts these options, before or after the command name.

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `-c`, `--config <CONFIG>` | path | none: built-in defaults plus `FORGE_*` variables | No (`mfa` needs it) | Path to `forge.toml`. A path that does not exist stops the command with `config file <path> not found`. See [Configuration](/docs/reference/configuration/) for every key and its `FORGE_*` variable | `--config /etc/forge/forge.toml` |
| `--json-logs` | flag | off | No | Write log lines as JSON instead of text | `--json-logs` |
| `-h`, `--help` | flag | | No | Print the help of the command | `forge-server mfa --help` |
| `-V`, `--version` | flag | | No | Print the version | `forge-server --version` |

| Environment variable | Used by | Description |
| --- | --- | --- |
| `FORGE_CONFIG` | all | Same as `--config` |
| `RUST_LOG` | all | Log filter, such as `info` or `forge_server=debug`. Default `info,sqlx=warn` |
| `FORGE_*` keys | all | Override single configuration keys; see [Configuration](/docs/reference/configuration/) |
| `FORGE_ADMIN_PASSWORD` | `init` | The administrator's password; without it, `init` reads the first line of stdin |
| `FORGE_RELEASE_KEY` | `release sign`, `release pubkey` | The release-signing private key |

Log lines go to standard output, mixed with a command's own output. Filter
them with `RUST_LOG=error` when you script a command.

**Exit codes**

| Code | Meaning |
| --- | --- |
| `0` | Success |
| `1` | The command failed. The reason follows `Error:` on standard error |
| `2` | A usage error: an unknown command or flag, a missing or invalid argument |

## forge-server serve

Runs the control plane: the API and console listener, the agent listener and
the background work (jobs, reconcilers, updates). It is the default when no
command is given. Runs as the service user under systemd or as a Windows
service.

```text
Usage: forge-server serve [OPTIONS]
```

No options besides the [global options](#global-options).

**Examples**

```sh
# What the systemd unit runs
/opt/forge/forge-server --config /etc/forge/forge.toml serve

# Run in the foreground for a quick test, with debug logs
RUST_LOG=forge_server=debug ./forge-server --config ./forge.toml
```

**Sample output** (log lines at start):

```text
INFO forge_server: Orbyn Forge control plane started api=0.0.0.0:3880 agents=0.0.0.0:3843 version="<version>"
```

An info line follows at every start:
`MFA policy required_for_guarded_actions=<true|false>`. After
the MFA setting changes, the next start logs `MFA setting old=… new=…` and
records `config.mfa` in the audit log. It stops on `SIGTERM` or Ctrl+C
(`shutting down restart=false`) and restarts itself after a console update.

## forge-server init

Creates the first platform administrator and the default workspace. It
refuses when any user exists. The installer runs it once; run it yourself only
for a manual install.

```text
Usage: forge-server init [OPTIONS]

Options:
  -c, --config <CONFIG>      Path to forge.toml [env: FORGE_CONFIG=]
      --username <USERNAME>  Sign-in name (default `admin` when no email is given either)
      --email <EMAIL>        Optional email; it can also be added later in the console
      --json-logs            Log as JSON lines
      --name <NAME>          [default: Administrator]
      --generated-password   The installer generated the password and saved it to `<data_dir>/initial-admin-password`; Forge deletes that file when the administrator changes their password
  -h, --help                 Print help
```

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `--username <USERNAME>` | string | `admin` when `--email` is not given either | No | Sign-in name: letters, digits, `.`, `_` or `-`, 3 to 64 characters | `--username ops-admin` |
| `--email <EMAIL>` | string | none | No | Email to sign in with as well | `--email <admin-email>` |
| `--name <NAME>` | string | `Administrator` | No | Display name | `--name "Platform admin"` |
| `--generated-password` | flag | off | No | Marks the password as the one saved in `<data_dir>/initial-admin-password`; Forge deletes that file when the administrator changes the password | `--generated-password` |
| `FORGE_ADMIN_PASSWORD` | env | stdin | No | The password, at least 12 characters. Without it, `init` reads the first line of stdin | |

The sign-in name and password are checked before the database is created, so
a rejected password leaves nothing behind.

**Examples**

```sh
# Password from the environment (Linux package install)
sudo -u forge env FORGE_ADMIN_PASSWORD='<password>' \
  /opt/forge/forge-server --config /etc/forge/forge.toml init --username admin

# Password from stdin, with an email as a second sign-in name
printf '%s\n' '<password>' | sudo -u forge \
  /opt/forge/forge-server --config /etc/forge/forge.toml init --username admin --email <admin-email>
```

**Sample output**

```text
created platform admin admin (<user-id>) and default org <workspace-id>
```

A second run fails with exit code `1`:

```text
Error: already initialised: users exist
```

## forge-server reset-mfa

Recovery on the server host when a person has lost every MFA method. It
removes all of the user's passkeys and their authenticator app (TOTP),
revokes their API keys and signs out every session of that user, so they can
sign in with their password and enroll again. Audited as `auth.mfa.reset` (actor `system:forge`).

```text
Usage: forge-server reset-mfa [OPTIONS] <LOGIN>

Arguments:
  <LOGIN>  Username or email
```

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<LOGIN>` | string | | Yes | Username, or email when it contains `@`. Case-insensitive | `alice` |

**Examples**

```sh
sudo -u forge /opt/forge/forge-server --config /etc/forge/forge.toml reset-mfa <username-or-email>
```

**Sample output**

```text
alice: removed 1 passkey(s) and the authenticator app, revoked 0 API key(s); all sessions signed out. Sign in with the password and enroll MFA again.
```

No match fails with exit code `1`: ``Error: no user `<login>` ``. See
[Passkeys](/docs/guides/passkeys/#recover-access).

## forge-server reset-password

Recovery on the server host when a person, often the only administrator, has
lost their password. It sets a new password under the normal password policy
(at least 12 characters), signs out every session of the user (web, app and
connector tokens), voids any emailed reset links and, with
`--revoke-api-keys`, deletes their API keys. It works whether or not the
server is running. Audited as `auth.password.reset` (actor `system:forge`,
`via: "forge-server reset-password"`).

The password never comes from an argument, where it would land in the shell
history and the process list: choose `--generate` or `--password-stdin`.
The user's authenticator app and passkeys stay; an account with an
authenticator app still needs its code to sign in (use `reset-mfa` for a lost
device).

```text
Usage: forge-server reset-password [OPTIONS] <--generate|--password-stdin> <LOGIN>

Arguments:
  <LOGIN>  Username or email

Options:
      --generate         Generate a strong random password and print it once
      --password-stdin   Read the new password from the first line of stdin
      --revoke-api-keys  Also delete the user's API keys (for a compromised account)
```

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<LOGIN>` | string | | Yes | Username, or email when it contains `@`. Case-insensitive | `alice` |
| `--generate` | flag | off | One of the two | Makes a random 24-character password, prints it on stdout once (the notes go to stderr) | `--generate` |
| `--password-stdin` | flag | off | One of the two | Reads the new password from the first line of stdin; a trailing newline is dropped | `--password-stdin` |
| `--revoke-api-keys` | flag | off | No | Also deletes every API key of the user. Use it when the account may be compromised | `--revoke-api-keys` |

**Examples**

```sh
# Linux: print a new password once
sudo -u forge /opt/forge/forge-server --config /etc/forge/forge.toml reset-password <username-or-email> --generate

# Linux: set a password you choose, without it touching the command line
read -rs NEWPW && printf '%s\n' "$NEWPW" | sudo -u forge /opt/forge/forge-server --config /etc/forge/forge.toml reset-password <username-or-email> --password-stdin
```

```powershell
# Windows, PowerShell as Administrator
& "C:\Program Files\Orbyn Forge\forge-server.exe" --config "C:\ProgramData\Orbyn Forge\forge.toml" reset-password <username-or-email> --generate
```

**Sample output** (`--generate`; the first line is stdout)

```text
mJ0q3vX9bT2kR7wLc4sY8pZn
alice: new password set (printed above, shown only once); all sessions signed out.
```

With `--password-stdin` it prints `alice: new password set; all sessions
signed out.` With `--revoke-api-keys` it adds `revoked 2 API key(s).` It also
notes when the account is disabled (the password is set, but an administrator
must enable the account) and when it used only single sign-on (it can now
sign in with the password too).

Errors exit with code `1`: ``Error: no user `<login>` ``, ``Error: `<login>`
is a service account: it has no password (it signs in with tokens)``, or
`Error: password must be at least 12 characters` (checked before the
database is opened). See [Recover account access](/docs/guides/recover-access/).

## forge-server system-email

The SMTP server Forge sends account mail through (password reset links and
"password was changed" notices), on the server host: for setting it up before
anyone can sign in, or fixing it when nobody can. It changes the same stored
settings as **Settings → System email** and
[`forge settings system-email`](/docs/reference/cli/settings/#forge-settings-system-email-set).
A running server uses a change at once. Audited as
`server.system_email.update`, `.clear` and `.test` by `system:forge` (never
the password). See [Set up system email](/docs/guides/system-email/).

```text
Usage: forge-server system-email [OPTIONS] <COMMAND>

Commands:
  get    Prints the SMTP settings (never the password)
  set    Sets the SMTP server. With `--username`, give the password with `--password-stdin`; without it, the stored password is kept for the same server, port, TLS mode and user
  clear  Removes the settings: no account mail, no password reset by email
  test   Sends a test message now and prints the SMTP result
```

### forge-server system-email get

Prints the SMTP settings, never the password.

```text
Usage: forge-server system-email get [OPTIONS]
```

**Examples**

```sh
sudo -u forge /opt/forge/forge-server --config /etc/forge/forge.toml system-email get
```

```powershell
& "C:\Program Files\Orbyn Forge\forge-server.exe" --config "C:\ProgramData\Orbyn Forge\forge.toml" system-email get
```

**Sample output**

```text
smtp.example.com:587 (starttls), user forge, from Forge <forge@example.com>
```

Without settings it prints `not set: Forge sends no account mail`.

### forge-server system-email set

Sets the SMTP server, replacing the stored settings. With `--username`, pipe
the password with `--password-stdin`; without it, the stored password is
kept, but only for the same server, port, TLS mode and user.

```text
Usage: forge-server system-email set [OPTIONS] --host <HOST> --from <FROM>
```

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `--host <HOST>` | string | | Yes | SMTP server host name or IP address | `--host smtp.example.com` |
| `--port <PORT>` | integer | `587` for starttls, `465` for tls, `25` for none | No | SMTP port | `--port 2525` |
| `--tls <TLS>` | `starttls`, `tls`, `none` | `starttls` | No | Encryption. `none` only where `[alerts]` allows unencrypted targets, and never with `--username` | `--tls tls` |
| `--username <USERNAME>` | string | none | No | SMTP user name; leave it out for a relay without authentication | `--username forge` |
| `--password-stdin` | flag | off | No | Read the SMTP password from the first line of stdin | `--password-stdin` |
| `--from <FROM>` | string | | Yes | Sender | `--from 'Forge <forge@example.com>'` |
| `--subject-prefix <SUBJECT_PREFIX>` | string | none | No | Put before every subject, up to 40 characters | `--subject-prefix '[forge]'` |

**Examples**

```sh
printf '%s\n' "$SMTP_PASSWORD" | sudo -u forge /opt/forge/forge-server --config /etc/forge/forge.toml \
  system-email set --host smtp.example.com --username forge --password-stdin --from 'Forge <forge@example.com>'
```

**Sample output**

```text
System email set. Check it with: forge-server system-email test --to <address>
```

A refused field fails with exit code `1` and names it, for example
`invalid input: password: required with a new username, or when the SMTP
host, port or TLS mode changes`.

### forge-server system-email clear

Removes the settings: Forge sends no account mail, and the sign-in page no
longer offers a reset link.

```text
Usage: forge-server system-email clear [OPTIONS]
```

**Examples**

```sh
sudo -u forge /opt/forge/forge-server --config /etc/forge/forge.toml system-email clear
```

**Sample output**

```text
System email cleared: Forge sends no account mail.
```

### forge-server system-email test

Sends a test message now with the stored settings and prints the SMTP
result.

```text
Usage: forge-server system-email test [OPTIONS] --to <TO>
```

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `--to <TO>` | string | | Yes | Recipient | `--to ops@example.com` |

**Examples**

```sh
sudo -u forge /opt/forge/forge-server --config /etc/forge/forge.toml system-email test --to <address>
```

**Sample output**

```text
sent to ops@example.com (smtp:250)
```

A message the SMTP server refused fails with exit code `1`:
`Error: not sent to <address>: smtp:550`. Without settings:
`Error: no system email server is set`.

## forge-server config

Prints the effective configuration: `forge.toml` with every `FORGE_*`
override applied and every default filled in. Use it to check what the server
will run with. It prints no secrets: the configuration holds none (the OIDC
secret is read from the environment variable named in `oidc.client_secret_env`).

```text
Usage: forge-server config [OPTIONS]
```

**Examples**

```sh
sudo -u forge /opt/forge/forge-server --config /etc/forge/forge.toml config
```

**Sample output** (shortened):

```text
ServerConfig {
    data_dir: "/var/lib/forge",
    database_url: None,
    api_listen: 0.0.0.0:3880,
    agent_listen: 0.0.0.0:3843,
    public_url: "https://<forge-host>",
    agent_public_url: "https://<forge-host>:3843",
    cookie_secure: true,
    environment: Production,
    security: SecuritySettings {
        require_mfa: false,
        login_challenge: true,
        captcha_after_failures: 2,
        refresh_token_days: 30,
        privileged_approval_days: 0,
        trusted_proxies: [],
    },
    ...
}
```

## forge-server mfa

Shows or changes whether MFA-guarded actions need an MFA-verified session
(`[security] require_mfa`, off by default). Users who enrolled MFA are asked
for it at sign-in either way. `on` and `off` edit `forge.toml` in place:
comments, owner and mode are kept, the file is replaced atomically, and a
deprecated `dev_skip_mfa` line is set to `false`. They also ask the server to
clear the [runtime setting](/docs/reference/configuration/#mfa-policy-at-runtime)
a platform admin made in the console (a file in the data directory), so the
file decides again: this is the way back in when nobody can pass the MFA check.
Restart the server to apply a change; the start clears the setting and audits
it as `server.mfa_required.clear`. Run it as root or the service user, with
write access to the file. The command never writes the database; `status`
reads it read-only.

```text
Usage: forge-server mfa [OPTIONS] [ACTION]

Arguments:
  [ACTION]  [default: status] [possible values: status, on, off]
```

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `[ACTION]` | `status`, `on` or `off` | `status` | No | `status` prints the current state; `on` requires MFA; `off` stops requiring it | `off` |
| `--config` | path | | **Yes** | The `forge.toml` to read or edit (or `FORGE_CONFIG`) | `--config /etc/forge/forge.toml` |

**Examples**

```sh
sudo /opt/forge/forge-server --config /etc/forge/forge.toml mfa
sudo /opt/forge/forge-server --config /etc/forge/forge.toml mfa on
sudo systemctl restart forge-server
```

**Sample output**

```text
$ forge-server --config /etc/forge/forge.toml mfa status
forge.toml (/etc/forge/forge.toml): not required
Console setting: required
Effective: MFA is required for protected actions (from the console setting).

$ forge-server --config /etc/forge/forge.toml mfa on
MFA is now required in /etc/forge/forge.toml.
Any MFA setting made in the console is cleared when forge-server starts.
Restart forge-server to apply it: systemctl restart forge-server
```

`status` prints one line each for the file, the environment (only when
`FORGE_REQUIRE_MFA` or `FORGE_DEV_SKIP_MFA` is set), the console setting
(`not set`, `required`, `not required`, or `unknown` when the database cannot
be read) and the effective value. While a clear waits for the next start it
adds `The console setting is cleared at the next start of forge-server`, and
the effective value is the file's. `on`/`off` add `Note: FORGE_REQUIRE_MFA or
FORGE_DEV_SKIP_MFA is set and overrides the file.` when one is set. Running
it again with the same value prints `MFA is already … in <path>.` and still
asks for the clear.

Without `--config` it fails with exit code `1`:

```text
Error: pass --config /etc/forge/forge.toml (or set FORGE_CONFIG): the setting lives there
```

An action other than `status`, `on` or `off` is a usage error (exit code
`2`): ``error: invalid value 'maybe' for '[ACTION]'``. See
[MFA is your choice](/docs/security/#mfa-is-your-choice).

## forge-server elevated-tokens

Shows or changes whether API keys and service-account tokens marked elevated
may run MFA-guarded actions (`[security] allow_elevated_tokens`). `on` and
`off` edit `forge.toml` in place, like [`mfa`](#forge-server-mfa). Restart the
server to apply a change. With `off`, nobody can create an elevated token and
existing ones act as normal tokens.

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `[ACTION]` | `status`, `on` or `off` | `status` | No | `status` prints the current state; `on` allows elevated tokens; `off` turns them off | `off` |
| `--config` | path | | **Yes** | The `forge.toml` to read or edit (or `FORGE_CONFIG`) | `--config /etc/forge/forge.toml` |

**Examples**

```sh
sudo /opt/forge/forge-server --config /etc/forge/forge.toml elevated-tokens off
sudo systemctl restart forge-server
```

**Sample output**

```text
$ forge-server --config /etc/forge/forge.toml elevated-tokens off
Elevated tokens are now not allowed in /etc/forge/forge.toml.
Restart forge-server to apply it: systemctl restart forge-server
```

## forge-server public-address

Shows, sets or clears the [public address](/docs/reference/configuration/#public-address):
the URL Forge puts in links people follow. It writes the database directly,
so it works without a signed-in session. Run it on the server host as the
service user. A running server reads the setting at start: restart it after
a change. The console and `forge settings public-address` apply at once.
Forge audits a change as `server.public_address.update` or
`server.public_address.clear`, actor `system:forge`.

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `get` | subcommand | | One of the three | Prints the address links use and where it comes from | `get` |
| `set <URL>` | subcommand, string | | One of the three | Sets it. An `http` or `https` origin: host and optional port, no path, query or user name | `set https://forge.example.com` |
| `clear` | subcommand | | One of the three | Removes the setting; links use `public_url` from `forge.toml` | `clear` |
| `--config` | path | built-in defaults | No | The `forge.toml` whose database to change (or `FORGE_CONFIG`) | `--config /etc/forge/forge.toml` |

**Examples**

```sh
sudo runuser -u forge -- /opt/forge/forge-server --config /etc/forge/forge.toml public-address set https://forge.example.com
sudo systemctl restart forge-server
```

**Sample output**

```text
$ forge-server --config /etc/forge/forge.toml public-address get
http://192.0.2.10:3880 (public_url in forge.toml; no setting)

$ forge-server --config /etc/forge/forge.toml public-address set https://forge.example.com
Links now use https://forge.example.com. Restart forge-server to apply it to a running server: systemctl restart forge-server

$ forge-server --config /etc/forge/forge.toml public-address set https://forge.example.com/forge
Error: https://forge.example.com/forge: use the origin only (scheme, host and port): no path, query or fragment
```

The last command exits with `1` and changes nothing.

### forge-server public-address get

Prints the address background links use and where it comes from: the
setting, `public_url` from `forge.toml`, or, when neither is set, the
address an administrator last signed in on. Takes no arguments.

```text
$ forge-server --config /etc/forge/forge.toml public-address get
http://192.0.2.10:3880 (not pinned: the address an administrator last signed in on)
```

**Examples**

```sh
# Show the address links use and where it comes from
sudo runuser -u forge -- /opt/forge/forge-server --config /etc/forge/forge.toml public-address get
```

### forge-server public-address set

Sets the public address to `<URL>` after checking it. Exits with `1` when the
URL is refused.

**Examples**

```sh
# Set the public address, then restart to apply it
sudo runuser -u forge -- /opt/forge/forge-server --config /etc/forge/forge.toml public-address set https://forge.example.com
sudo systemctl restart forge-server
```

### forge-server public-address clear

Removes the setting; links use `public_url`, or the last administrator address when
`public_url` is not set. Takes no arguments.

**Examples**

```sh
# Go back to public_url from forge.toml, then restart
sudo runuser -u forge -- /opt/forge/forge-server --config /etc/forge/forge.toml public-address clear
sudo systemctl restart forge-server
```

## forge-server allowed-hosts

Shows, sets or clears the [allowed hosts](/docs/reference/configuration/#allowed-hosts):
the host names and IPs the console and API answer on. A request for any
other host gets `421 Misdirected Request` with no body. `/api/health` answers
on every host. The command writes the database directly, so it works without
a signed-in session. Run it on the server host as the service user. A running
server reads the setting at start: restart it after a change. The console
(**Settings → Server**) applies a change at once. Forge audits a change as
`server.allowed_hosts.update` or `server.allowed_hosts.clear`, actor
`system:forge`.

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `get` | subcommand | | One of the three | Prints the patterns, separated by spaces | `get` |
| `set <HOSTS>...` | subcommand, one or more strings | | One of the three | Replaces the list. Each pattern is `*`, a host name, an IP, or `*.<domain>` | `set forge.example.com 192.0.2.10` |
| `clear` | subcommand | | One of the three | Removes the setting: any host is allowed (`*`) | `clear` |
| `--config` | path | built-in defaults | No | The `forge.toml` whose database to change (or `FORGE_CONFIG`) | `--config /etc/forge/forge.toml` |

`*.example.com` matches one or more labels under `example.com`
(`forge.example.com`, `a.b.example.com`), not `example.com` itself and not
`example.com.evil.test`. The list holds at most 64 patterns.

:::caution
Include every name and IP people and tools use, including `localhost` if
you run commands on the server host against `http://localhost:3880`. A
name left out gets `421` until you run `allowed-hosts clear` or `set` again.
:::

**Examples**

```sh
sudo runuser -u forge -- /opt/forge/forge-server --config /etc/forge/forge.toml allowed-hosts set forge.example.com localhost 127.0.0.1
sudo systemctl restart forge-server
```

**Sample output**

```text
$ forge-server --config /etc/forge/forge.toml allowed-hosts get
*

$ forge-server --config /etc/forge/forge.toml allowed-hosts set forge.example.com localhost 127.0.0.1
Allowed hosts: forge.example.com localhost 127.0.0.1. Restart forge-server to apply it to a running server: systemctl restart forge-server
```

A pattern that is not a host name, IP or `*.<domain>` is refused: the command
exits with `1` and changes nothing.

### forge-server allowed-hosts get

Prints the allowed host patterns. Takes no arguments.

**Examples**

```sh
# Show the allowed host patterns
sudo runuser -u forge -- /opt/forge/forge-server --config /etc/forge/forge.toml allowed-hosts get
```

### forge-server allowed-hosts set

Replaces the list with `<HOSTS>`, one or more patterns. Duplicates are
dropped. Exits with `1` when a pattern is refused.

**Examples**

```sh
# Allow a name, a wildcard domain and an IP, then restart
sudo runuser -u forge -- /opt/forge/forge-server --config /etc/forge/forge.toml allowed-hosts set forge.example.com '*.example.com' 192.0.2.10 localhost
sudo systemctl restart forge-server
```

### forge-server allowed-hosts clear

Removes the setting, so any host is allowed (`*`). Takes no arguments.

**Examples**

```sh
# Allow any host again, then restart
sudo runuser -u forge -- /opt/forge/forge-server --config /etc/forge/forge.toml allowed-hosts clear
sudo systemctl restart forge-server
```

## forge-server agent-key

Shows and rotates the control-plane key that agents pin. The agent listener
(port 3843) and the analytics upload listener (port 3832) present
certificates for this key, and each agent accepts the control plane only if
its key fingerprint is in the agent's pin set. See
[Pinned server key](/docs/concepts/security-model/#pinned-server-key).

The command reads and writes the database directly. Run it on the server host
as the service user. A running server picks up a rotation within a minute,
without a restart. Forge audits a switch as `agent_key.rotate` and a rotation
request as `agent_key.rotate_request`, actor `system:forge`, with the
counts of online and acknowledging agents. Only fingerprints are printed,
never key material.

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `show` | subcommand | | One of the three | Prints the current and next fingerprints and the rotation status | `show` |
| `list` | subcommand | | One of the three | Prints every kept key, then each agent and which of the keys it pins | `list` |
| `rotate` | subcommand | | One of the three | Asks for a switch to the next key | `rotate` |
| `rotate --now` | flag | off | No | Switches at once, without waiting for the grace period or acknowledgements | `rotate --now` |
| `rotate --now --revoke` | flag | off | No | Switches at once and revokes every key that does not survive the switch (the old current, analytics and previous keys): they are not kept as `previous`, agents unpin them at their next heartbeat and never pin them again from an announcement. Audited as `agent_key.revoke`. Requires `--now` | `rotate --now --revoke` |
| `rotate --now --revoke --fresh` | flag | off | No | Makes brand-new current, next and analytics keys that were never announced, revokes every old key and prints the new fingerprints. No agent has them: pin them on every node by hand. For a compromise of the key store or database. Requires `--revoke` | `rotate --now --revoke --fresh` |
| `--config` | path | built-in defaults | No | The `forge.toml` whose database to use (or `FORGE_CONFIG`) | `--config /etc/forge/forge.toml` |

### forge-server agent-key show

Prints the `current` key (the one the listeners serve) and the `next` key
(announced to agents ahead of the switch), then the rotation status as JSON.
`waiting_for` is one of:

| Value | Meaning |
| --- | --- |
| `manual` | `[agent_tls] rotate_days` is `0` and nobody asked for a rotation |
| `scheduled` | Not due before `at` (epoch ms) |
| `grace` | Due, but the next key has been announced for less than `grace_days`; switches after `until` |
| `acknowledgements` | Due, waiting until every online agent that pins keys has the next key (`acknowledged` of `online`) |
| `ready` | Every condition holds; the next tick (within a minute) switches |

**Examples**

```sh
# Show the current and next key and the rotation status
sudo runuser -u forge -- /opt/forge/forge-server --config /etc/forge/forge.toml agent-key show
```

```text
$ forge-server --config /etc/forge/forge.toml agent-key show
current  sha256:<current-fingerprint>
next     sha256:<next-fingerprint>
rotation {"waiting_for":"scheduled","at":<epoch-ms>}
```

Give the `current` fingerprint to `forge-agent pins add` on a node that
reports a key mismatch.

### forge-server agent-key list

Prints each key with its label (`current`, `next`, `analytics` and
`analytics-next` for the analytics worker's upload listener, or `previous` for
the key kept for one more rotation so you can roll back) and creation time, then one
line per agent with the keys it pins.

```text
$ forge-server --config /etc/forge/forge.toml agent-key list
current  sha256:<current-fingerprint>  created <epoch-ms>
next     sha256:<next-fingerprint>  created <epoch-ms>
analytics sha256:<analytics-fingerprint>  created <epoch-ms>
analytics-next sha256:<analytics-next-fingerprint>  created <epoch-ms>

<server-id>  pins current, next  since <epoch-ms>
```

**Examples**

```sh
# Show every kept key and the keys each agent pins
sudo runuser -u forge -- /opt/forge/forge-server --config /etc/forge/forge.toml agent-key list
```

### forge-server agent-key rotate

Without `--now`, records a rotation request: Forge switches to the next key
once the next key has been announced for `grace_days` and every online agent
has acknowledged it. With `--now`, it switches at once. Agents that did not
have the next key then fail to connect until you run
`forge-agent pins add <fingerprint>` on them. Add `--revoke` when a key may
have leaked: every old key that does not survive the switch (old current,
analytics and previous keys) is dropped instead of kept, and agents remove
them from their pins at once. The `next` key, already announced, becomes
current.

`--revoke` protects against **one leaked key**. It does not help after a
compromise of the key store or the database: the `next` key is stored right
beside the current one, so an attacker who read one has both. Then run
`rotate --now --revoke --fresh`: Forge makes brand-new keys that were never
announced, revokes every old one, and prints the new fingerprints. Agents
cannot reach the server until you pin the new keys on each node by hand,
with `forge-agent pins add <fingerprint>` (and `--label analytics` for the
analytics key) or `forge-agent pins fetch`, comparing the key it shows with
the printed one.

```text
$ forge-server --config /etc/forge/forge.toml agent-key rotate
Rotation requested: Forge switches to sha256:<next-fingerprint> once the grace period has passed and every online agent has it (3 of 4 now).

$ forge-server --config /etc/forge/forge.toml agent-key rotate --now
Switched to sha256:<next-fingerprint> (3 of 4 agents that pin had it). A running server serves it within a minute. Agents without it: run 'forge-agent pins add <next-fingerprint>' on them.

$ forge-server --config /etc/forge/forge.toml agent-key rotate --now --revoke --fresh
Revoked sha256:<old-fingerprint>: agents unpin it at their next heartbeat.
New keys, never announced: no agent has them. On every node run, as root:
  forge-agent pins add <new-fingerprint>
  forge-agent pins add <new-analytics-fingerprint> --label analytics
or 'forge-agent pins fetch' and compare the key with sha256:<new-fingerprint>.
```

**After restoring a backup** of the database, run
`forge-server agent-key rotate` (or any other key change). The restored key
state carries an older sequence than the one agents last applied, and they
refuse older announcements. Every change sets the sequence to at least the
current time in milliseconds, so the next announcement moves past it again.

**Examples**

```sh
# Ask for a rotation once every online agent has the next key
sudo runuser -u forge -- /opt/forge/forge-server --config /etc/forge/forge.toml agent-key rotate
# Switch at once and revoke the old keys after a key leak
sudo runuser -u forge -- /opt/forge/forge-server --config /etc/forge/forge.toml agent-key rotate --now --revoke
# Make brand-new keys after a key store or database compromise
sudo runuser -u forge -- /opt/forge/forge-server --config /etc/forge/forge.toml agent-key rotate --now --revoke --fresh
```

## forge-server check-migrations

Checks that this binary knows every migration the database has applied. It
exits with `3` when the database is newer than the binary, for example after
someone restored an old binary over a newer database. It never changes the
database. The self-update dry run calls it on the new binary before it swaps
any file.

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `--config` | path | built-in defaults | No | The `forge.toml` whose database to read | `--config /etc/forge/forge.toml` |

**Sample output**

```text
$ forge-server --config /etc/forge/forge.toml check-migrations
every applied migration is known to forge-server <version>

$ forge-server --config /etc/forge/forge.toml check-migrations; echo $?
the database has migrations this forge-server <version> does not know: 20261201000000; it is older than the database
3
```

## forge-server analytics

Manages the embedded analytics engine. See
[Choose and connect databases](/docs/guides/databases/).

### forge-server analytics install

Copies the engine binary into `<data_dir>/analytics/bin/clickhouse` after
it checks the SHA-256. It refuses a file whose hash differs. Restart
`forge-server` afterwards; it then starts the engine on `127.0.0.1`.

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `--binary` | path | none | Yes | The downloaded engine binary | `--binary /tmp/clickhouse` |
| `--sha256` | hex | none | Yes | Its expected SHA-256 | `--sha256 3f1c…` |

**Examples**

```sh
# Install the engine, checking its hash, then restart
sudo runuser -u forge -- /opt/forge/forge-server --config /etc/forge/forge.toml analytics install --binary /tmp/clickhouse --sha256 <sha256>
sudo systemctl restart forge-server
```

**Sample output**

```text
$ sudo -u forge /opt/forge/forge-server --config /etc/forge/forge.toml analytics install --binary /tmp/clickhouse --sha256 <sha256>
installed the analytics engine at /var/lib/forge/analytics/bin/clickhouse
set [analytics] engine = "embedded" and restart forge-server: systemctl restart forge-server
```

## forge-server db

Tests, creates and shows the databases Forge uses. The commands never print
passwords. See [Databases](/docs/guides/databases/) for the full setup.

### forge-server db check

Connects to the operational database and reports what it holds. It changes
nothing unless you pass `--create`. It exits `0` when Forge can use the
database and `4` when it cannot.

| Contents | Meaning | Usable |
| --- | --- | --- |
| `missing` | The database does not exist yet | Yes, when the role may create databases |
| `empty` | It exists and has no tables | Yes |
| `forge` | Forge tables this build knows; migrations update them | Yes |
| `forge_newer` | Forge tables from a newer Forge build | No: upgrade this server first |
| `foreign` | Tables that are not Forge's | Only with `--allow-shared` |

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `--create` | flag | off | No | Create the PostgreSQL database when it is missing. An existing database is never recreated | `--create` |
| `--allow-shared` | flag | off | No | Accept a database that also holds tables that are not Forge's | `--allow-shared` |
| `--json` | flag | off | No | Print the report as one JSON object | `--json` |

**Examples**

```sh
# Check that Forge can use the operational database
sudo runuser -u forge -- /opt/forge/forge-server --config /etc/forge/forge.toml db check
# Create the PostgreSQL database when it is missing
sudo runuser -u forge -- /opt/forge/forge-server --config /etc/forge/forge.toml db check --create
# Print the report as JSON for a script
sudo runuser -u forge -- /opt/forge/forge-server --config /etc/forge/forge.toml db check --json
```

**Sample output**

`server` is the full answer of PostgreSQL's `SELECT version()`; SQLite
databases have no `server` line. `contents` is one of these sentences:

| Contents | Line printed |
| --- | --- |
| `missing` | ``missing; `--create` (or the first start) creates it``, or, when the role may not create databases, `missing, and this role may not create databases. Ask an administrator to run: CREATE DATABASE <name> OWNER <role>;` |
| `empty` | `empty; Forge will create its tables` |
| `forge` | `Forge database with <n> tables; migrations bring it up to date` |
| `forge_newer` | `Forge tables from a newer Forge build; upgrade this server first` |
| `foreign` | `<n> tables that are not Forge's; pass --allow-shared to put Forge's tables next to them` |

```text
$ forge-server --config /etc/forge/forge.toml db check --create
database: postgres://forge:***@db1:5432/forge_op
server:   PostgreSQL 16.4 on x86_64-pc-linux-gnu, compiled by gcc (GCC) 12.2.0, 64-bit
created:  forge_op
contents: empty; Forge will create its tables
usable:   yes

$ forge-server --config /etc/forge/forge.toml db check --json
{"created":false,"report":{"can_create":null,"contents":"forge","engine":"postgres","server_version":"PostgreSQL 16.4 on x86_64-pc-linux-gnu, compiled by gcc (GCC) 12.2.0, 64-bit","tables":96},"usable":true}
```

### forge-server db show

Prints the operational database and the analytics settings, with any password
replaced by `***`. It takes no options.

**Examples**

```sh
# Show the operational database and analytics settings
sudo runuser -u forge -- /opt/forge/forge-server --config /etc/forge/forge.toml db show
```

**Sample output**

```text
$ forge-server --config /etc/forge/forge.toml db show
operational: postgres://forge:***@db1:5432/forge_op
analytics:   engine=Off database=forge_op_analytics
```

### forge-server db compact

Rewrites the SQLite database without its free room, which gives that room back
to the disk. Stop Forge first: nothing else can use the database meanwhile. The
disk needs room for two more copies of the data. It takes no options and
refuses a PostgreSQL database, which reuses its room by itself. See
[Check and clear the data store](/docs/guides/data-store/).

**Examples**

```sh
# Make the database file smaller while Forge is stopped
sudo runuser -u forge -- /opt/forge/forge-server --config /etc/forge/forge.toml db compact
```

**Sample output**

```text
$ forge-server --config /etc/forge/forge.toml db compact
compacted: 1840 MiB -> 612 MiB
```

## forge-server audit

Recovery of the [audit log](/docs/concepts/audit/)'s key and checkpoints on
the server host.

```text
Usage: forge-server audit [OPTIONS] <COMMAND>
```

### forge-server audit accept

Accepts the audit log as it is now, after you restored the database from a
backup. It adds a checkpoint marked `restart` to the checkpoint files; the
earlier ones stay there but no longer count. Audited as
`audit.checkpoint.accept` with what verification said before (actor
`system:forge`). If a checkpoint file cannot be written, it changes nothing.
It can be run again.

:::caution
Use it only when you know why the log does not match. Verification no longer
reports it afterwards.
:::

```sh
sudo -u forge /opt/forge/forge-server --config /etc/forge/forge.toml audit accept
```

### forge-server audit new-key

Makes a new audit key when `keys/audit.key` is lost and no backup has it. The
server does not start without the key. Entries signed with the old key can no
longer be verified; the command prints up to which one, and audits
`audit.key.new`. Checkpoints start over as with `audit accept`. It refuses
while a key exists, or when a checkpoint file cannot be written. Stop the
server first if it is still running.

```sh
sudo -u forge /opt/forge/forge-server --config /etc/forge/forge.toml audit new-key
```

## forge-server enroll-token

Creates a node enrollment token on the server host, for the installer's
"agent on this host" option. It creates the cluster if the workspace has none
of that name. It prints only the token on standard output (logs go to
standard error), so a script can capture it. The token is filed under the
first platform administrator, and the audit log records
`server.enrollment_token.create` (and `cluster.create` when it made one) as
`system:forge`. Run it as root or the service user.

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `--cluster <CLUSTER>` | string, 1-63 letters, digits, space, `-` `_` `.` | | **Yes** | Cluster the node joins; created if missing | `--cluster default` |
| `--hostname <HOSTNAME>` | string | | **Yes** | Expected host name, shown in the onboarding list until the node enrolls | `--hostname "$(hostname)"` |
| `--ttl-minutes <TTL_MINUTES>` | integer, minutes, 1-1440 | `15` | No | How long the token is valid | `--ttl-minutes 15` |

**Examples**

```sh
FORGE_ENROLL_TOKEN="$(sudo /opt/forge/forge-server --config /etc/forge/forge.toml \
  enroll-token --cluster default --hostname "$(hostname)" --ttl-minutes 15)"
```

:::caution
The token lets one node join the cluster. Pass it through the environment,
never on a command line, and unset it once the node has enrolled.
:::

## forge-server release

Release signing, for CI and maintainers. The private key never lives on a
Forge server; servers keep only the public key (`[update] public_key`).

```text
Usage: forge-server release [OPTIONS] <COMMAND>

Commands:
  keygen  New Ed25519 key: the private key (keep secret) and the public key
  sign    Signs a file (e.g. SHA256SUMS) with FORGE_RELEASE_KEY
  pubkey  Prints the public key of FORGE_RELEASE_KEY
```

### forge-server release keygen

Prints a new Ed25519 key pair. Store the private key as a CI secret.

```text
Usage: forge-server release keygen [OPTIONS]
```

```text
$ forge-server release keygen
private (FORGE_RELEASE_KEY, keep secret): <private-key>
public  (update::RELEASE_PUBLIC_KEY):     <public-key>
```

**Examples**

```sh
# Make a new release signing key pair
forge-server release keygen
```

### forge-server release sign

Prints the base64 signature of `<FILE>` with the key in `FORGE_RELEASE_KEY`.

```text
Usage: forge-server release sign [OPTIONS] <FILE>
```

| Name | Type | Default | Required | Description | Example |
| --- | --- | --- | --- | --- | --- |
| `<FILE>` | path | | Yes | The file to sign, normally `SHA256SUMS` | `dist/SHA256SUMS` |
| `FORGE_RELEASE_KEY` | env | | Yes | The private key from `keygen` | |

```sh
FORGE_RELEASE_KEY="$RELEASE_KEY" forge-server release sign dist/SHA256SUMS > dist/SHA256SUMS.sig
```

### forge-server release pubkey

Prints the public key of `FORGE_RELEASE_KEY`, to check which key CI signs
with.

```text
Usage: forge-server release pubkey [OPTIONS]
```

Without the key, `sign` and `pubkey` fail with exit code `1`:
`Error: set FORGE_RELEASE_KEY`.

**Examples**

```sh
# Print the public key of the signing key CI uses
FORGE_RELEASE_KEY="$RELEASE_KEY" forge-server release pubkey
```

## See also

- [Configuration](/docs/reference/configuration/): every `forge.toml` key and its `FORGE_*` variable
- [Server installer](/docs/reference/cli/server-installer/): installs, upgrades and runs `init`
- [Releases](/docs/development/releases/): how releases are built and signed
- [Security overview](/docs/security/)
