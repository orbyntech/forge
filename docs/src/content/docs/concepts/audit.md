---
title: Audit log
description: Append-only, hash-chained, signed record of every mutating action.
sidebar:
  order: 4
---

Every mutating action — and every denied attempt — is recorded.

To find entries by time, action type, actor or outcome, see
[Search the audit log](/docs/guides/search-audit-log/). Searches run in the
database with a sequence-number cursor, so paging stays stable while new
entries arrive and reaches the oldest entry.

## Entry format

| Field | Meaning |
| --- | --- |
| `seq` | 1, 2, 3, … (unique; keeps the chain linear) |
| `at` | Time (epoch ms) |
| `actor` | `user:<id>`, `agent:<id>`, `system` or `system:forge` (Forge acting on its own, or a `forge-server` command run on the host) |
| `action` | e.g. `workspace.create`, `role.grant`, `server.enroll`, `plugin.quarantine` |
| `resource` | e.g. `server:<id>` |
| `outcome` | `success`, `denied` or `failure` |
| `details` | JSON (canonicalised before hashing) |
| `source_ip` | The client address of the API request behind the entry: the TCP peer, or behind a [trusted proxy](/docs/reference/configuration/) the forwarded client. Absent on entries Forge writes on its own (jobs, loops, host commands) and on entries written before the field existed |
| `prev_hash` | Hash of the previous entry (genesis is 64 zeros) |
| `hash` | SHA-256 of the canonical JSON of all fields above. An entry without `source_ip` hashes as if the field did not exist, so older entries still verify |
| `signature` | Ed25519 signature of `hash` with the control plane's audit key |

Sign-in and second factors record these actions. Entries never contain
passwords, codes, challenges or key material.

| Action | Actor | Resource | Details |
| --- | --- | --- | --- |
| `auth.login` with `"method": "passkey"` | `user:<id>` on success; `passkey` on a refused sign-in, because the user is not known yet | `platform:root` | `method`; on `denied`, also `reason` |
| `auth.step_up` with `"method": "passkey"` | `user:<id>` | `user:<id>` | `method` on success. A refused step-up is `denied` with `reason` only, for passkeys and codes alike |
| `auth.passkey.add` | `user:<id>` | `user:<id>` | `passkey` (id), `name`; `denied` with `reason` when verification fails |
| `auth.passkey.remove` | `user:<id>` | `user:<id>` | `passkey` (id); `denied` with `reason` when the session did not verify a factor |
| `auth.passkey.remove_all` | the administrator, `user:<id>` | the affected `user:<id>` | `removed` (count), `sessions_revoked`, `api_keys_revoked` |
| `auth.totp.enroll` | `user:<id>` | `user:<id>` | `replaced`; `denied` with `reason` when proof of identity is missing |
| `apikey.revoke` / `apikey.revoke_all` | the key owner or an administrator | the owner's `user:<id>` | `id` and `by_admin`, or `revoked` (count) |
| `user.create` / `role.grant` | the administrator | the new user, or the binding's scope | `denied` with `reason` when the session is not MFA-verified |
| `auth.mfa.reset` | `system:forge` | `platform:root` | `user` (id), `passkeys_removed`, `api_keys_revoked`, `via: "forge-server reset-mfa"` |
| `auth.password.reset` | `system:forge` on the server host; `user:<id>` with a reset link (`anonymous` for a refused unknown link) | `user:<id>`, or `platform:root` when unknown | `via` (`"forge-server reset-password"` or `"email"`); on the host also `user`, `sessions_revoked`, `api_keys_revoked`; `denied` with `reason` for a refused link or code |
| `auth.password.reset_requested` | `login:<name>` as typed | `user:<id>`, or `platform:root` when no account got a link | `sent` and `result` (`smtp:<code>` or a failure class); `denied` with `reason` when nothing was sent. Never the link |
| `server.system_email.update` / `.clear` / `.test` | the administrator, or `system:forge` from `forge-server system-email` | `platform:root` | the SMTP host (`from` and `to`), port, TLS mode, `username_set` and `password_changed` (never the password); for a test, `sent` and the SMTP result |

Adopting a running container as a service records `service.adopt` with the
node, the container name and the new service.

The file explorer records one event per call: `file.list` (with the entry
count), `file.stat`, `file.read` (path, offset and length), `file.hash`,
`file.download` (one event per download, with the size), `file.mkdir`,
`file.upload` (at commit), `file.upload.abort`, `file.move`, `file.copy`,
`file.delete`, `file.delete.permanent`, `file.trash.list`,
`file.trash.restore`, `file.trash.purge`, `file.revision.read`,
`file.search` (whether a name or content pattern was given, never the
patterns themselves), `file.root.create`, `file.root.delete`,
`file.chmod` and `file.chown` (mode or owner, counts and a before/after
sample), `file.acl`, `file.compress`, `file.extract`, `file.archive`,
`file.grant.create` (with `never_expires`), `file.grant.update` (the
changed fields with `before` and `after`, and `sessions_closed`),
`file.grant.reset_password`, `file.grant.revoke`, `file.sftp.connect` (also when a
session limit refuses a login), `file.sftp.disconnect`, `file.sftp.upload`
and `file.sftp.download`. SFTP events name the access (`grant:<id>`) as
the actor. Refusals
are recorded with outcome `denied` and the reason; failed changes with
outcome `failure`. File contents are never recorded.

Exporting the log (`GET /api/v1/audit/export`, `forge audit export`) records
`audit.export` with the format and the filters, a refused export included.

## What verification detects

`GET /api/v1/audit/verify` (or **Verify chain** in the UI) walks the chain and
reports the first invalid entry:

| Tampering | Detected as |
| --- | --- |
| Editing any field | content does not match hash |
| Editing and re-hashing | invalid signature |
| Deleting an entry | sequence gap |
| Reordering or splicing | prev_hash mismatch |
| Deleting the newest entries | the entry of the newest checkpoint is missing or different |

Re-signing a forged chain requires the private audit key.

## Checkpoints

A chain that lost its newest entries is still a valid chain. To notice that,
Forge writes a signed checkpoint: the number and hash of the newest entry and
the time. The first is written 5 minutes after the server starts, then one
every hour if there are new entries. Entries newer than the last checkpoint
are not covered yet.

Checkpoints are kept in `<data_dir>/audit/checkpoints.jsonl`. To protect them
from someone who controls the server, name a second folder:

```toml
[audit]
checkpoint_dir = "/mnt/audit-vault/forge"
```

Forge appends the same checkpoints to `forge-audit-checkpoints.jsonl` there.
Forge only ever appends to these files. Use storage where the server can add
data but not change or remove it, such as a share with snapshots or an
append-only folder. Someone who controls the server also has the audit key and
can add lines, but the earlier ones on such storage stay as evidence.

:::tip
Name a folder inside the mount (`/mnt/audit-vault/forge`), not the mount
point itself, and do not let Forge create it. When the share is not mounted the
folder is missing, and Forge reports it instead of writing to the local disk.
:::

When something is wrong, Forge tells the platform administrators once, and
again after a restart if it still is: by
[system email](/docs/guides/system-email/) if it is set up, as an
`audit.checkpoint` entry with outcome `failure`, and in the server log.
**Verify chain** also shows it.

| Problem | What Forge does | What to do |
| --- | --- | --- |
| The log does not contain the entry of the newest checkpoint | Verification fails. No new checkpoint is written, so the old one stays as proof | If you did not restore a backup, treat it as tampering |
| A checkpoint file has a line that the audit key did not sign, or only lines that are not checkpoints | Verification fails and no new checkpoint is written | The key or the file was replaced. If that was not you, treat it as tampering |
| The main file cannot be written or read | Checkpoints are still written to the copy, if you set one up. Without a copy, nothing outside the database protects the newest entries meanwhile | Check the free disk space, and the permissions of `<data_dir>/audit` for the user `forge` runs as |
| The copy cannot be written or read | Checkpoints continue on the server. The newest one is copied as soon as the folder works again | Mount the folder, or check its permissions for the user `forge` runs as |

### After restoring a backup

A restored database is older than the newest checkpoint, so verification
fails. Check that the restore explains it, then start over on the server host:

```sh
sudo -u forge /opt/forge/forge-server --config /etc/forge/forge.toml audit accept
```

This is audited as `audit.checkpoint.accept` and adds a checkpoint marked
`restart` to both files. The earlier ones stay there but no longer count. If a
file cannot be written, such as on a share that is not mounted, the command
changes nothing.

### When the audit key is missing

Forge makes `keys/audit.key` on the first start only. If the log has entries
or checkpoints and the key is gone, the server refuses to start, because a new key would hide
that the old entries can no longer be verified. Restore the key from your
backup. If it is lost, make a new one with
[`forge-server audit new-key`](/docs/reference/cli/forge-server/#forge-server-audit-new-key).

## Concurrency

Appends are serialised in-process, and a `UNIQUE(seq)` constraint makes a
second writer retry instead of forking the chain.
