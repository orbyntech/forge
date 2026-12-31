---
title: Add a container registry
description: Store credentials for a private registry once, so nodes, services, stacks and Docker Swarm can pull and push its images.
sidebar:
  order: 8
---

This guide shows you how to add a private container registry to Forge, test
its login and keep its token current. Forge then uses the credentials
whenever a node pulls or pushes one of its images, a container service or
stack is deployed from it, a Swarm service is deployed from it, or a tag
watch checks it for a new digest. Nobody types registry passwords on a node,
and the token never reaches a browser.

## Before you begin

- **Permissions.** `registry.manage` on the workspace: **Admin** or
  **Platform admin**. It is MFA-guarded, so verify your session when MFA is
  required on the server.
- **A token with the least rights you need**, for example a GitHub token
  with `read:packages` only, or `write:packages` if Forge should push. A
  robot or deploy account is better than a person's account, because it
  survives that person leaving.
- **The image host**, exactly as it appears in image references, such as
  `ghcr.io` or `registry.example.com:5000`.

## Steps

### 1. Open the registry list

1. Go to **Admin → Secrets & registries** and select the **Registries** tab.
   The old `/settings/registries` link opens this tab too.
2. The table lists each registry's host, name, user, **Status** (the last
   test) and **Checked** (when it ran).

### 2. Add the registry

1. Select **Registry** in the table bar (or **Add registry** when the list is
   empty). The form opens in a drawer.
2. Choose the **Provider**: **Docker Hub**, **GitHub (GHCR)**, **GitLab**,
   **Amazon ECR** or **Other (v2 API)**. Forge fills in the host for Docker
   Hub, GitHub and GitLab.
3. Check the **Registry host**: host name, with a port if it is not 443, no
   scheme or path. Docker Hub is always `docker.io`.
4. Enter a **Name** you will recognise, the **Username** and the **Password
   or token**.
5. Turn on **Allow push** if Forge should push images to it (see [Allow pushes](#4-allow-pushes-optional)).
6. Select **Add registry**.

![The Add registry drawer with GitHub (GHCR) selected, the ghcr.io host filled in and Allow push switched on](../../../assets/screenshots/registries-add-ghcr.webp)

Forge picks the registry by the image's host: `ghcr.io/<org>/app:1` uses the
`ghcr.io` registry, and `nginx:1.27` uses Docker Hub. One registry per host
per workspace.

**With the CLI**

The CLI reads the secret from standard input, never from a flag, so it does
not end up in your shell history:

```sh
printf '%s' "$GHCR_TOKEN" | forge registries add "Company GHCR" \
  --kind ghcr --host ghcr.io --username <robot-user> --secret-stdin
```

`--kind` is `docker-hub`, `ghcr`, `gitlab`, `ecr` or `custom`. Add
`--allow-push` to allow pushes to this registry (see step 4).

### 3. Test the login

Select **Test** on the registry's row (or **Test login** in its row menu).
Forge logs in to the registry from the server with the stored token, so the
token never reaches your browser. A token can be good for signing in and still
not be allowed to read an image, so Forge then asks the registry for up to
three images that your services and stacks use from it. It downloads nothing.
A toast says what Forge found, or the registry's reason. The row shows the result in **Status** and the time in
**Checked**. The test is audited.

```sh
forge registries test "Company GHCR"
```

```text
checked_at  2026-11-16 10:31:05 UTC
message     ghcr.io accepted the credential, and it may pull ghcr.io/<org>/app:1
ok          yes
status      ok
```

`status` is `ok`, `unauthorized` (the registry refused the user or token, or
does not let it pull an image you use; the message names the image),
`unreachable` (DNS, TCP, TLS or a timeout) or `error`. A failed test exits
`1` with the code `registry_check_failed`, so you can use it in a script.
When no service or stack uses an image from the registry yet, or the registry
does not find the image, the status is `ok` and the message says that pulling
was not tested.

```sh
forge registries list
```

```text
ID                                    NAME          KIND  HOST     USER          PUSH  LAST CHECK  CHECKED
01900000-0000-7000-8000-000000000081  Company GHCR  ghcr  ghcr.io  <robot-user>  no    ok          2026-11-16 10:31:05 UTC
```

### 4. Allow pushes (optional)

Pushes from Forge go only to registries that allow them. In the console,
turn on **Allow push** when you add the registry, or later from its row menu
with **Edit…**; the **Push** column shows which registries allow it. With the
CLI:

```sh
forge registries update "Company GHCR" --allow-push
```

`forge registries update` changes only what you pass; every other setting,
the stored token and **Allow push** included, stays as it is. Turn pushes
off again with `--allow-push false`.

### 5. Rotate the token

Tokens expire; ECR tokens after 12 hours. To replace one:

1. Open the registry's row menu and select **Edit…**.
2. Enter the new token in **Password or token**. Leave it empty to keep the
   stored one.
3. Select **Save**, then **Test**.

```sh
printf '%s' "$NEW_TOKEN" | forge registries update "Company GHCR" --secret-stdin
forge registries test "Company GHCR"
```

Changing the host, provider or user name needs the token again.

### 6. Remove a registry

Select **Delete…** in the row menu, or:

```sh
forge registries remove "Company GHCR"
```

The CLI asks you to retype the registry as you gave it; `--yes` does not skip
this:

```text
Remove registry Company GHCR and its stored credentials?
Type `Company GHCR` to confirm: Company GHCR
```

After removal, private images from that host fail to pull until you add it
again.

:::caution
The secret is stored encrypted and never shown again. To change it, enter a
new one.
:::

:::caution[Who uses the credentials]
- Anyone who may deploy a service or manage images on a node can pull with
  the workspace's registry credentials. Give the registry a read-only token
  unless you push from Forge.
- Pushes need pushes allowed on the registry and `registry.manage` (an
  administrator).
- Docker Swarm keeps the credentials of a deployed service on every manager
  (`--with-registry-auth`). After you change a token, deploy the service
  again so the managers drop the old one.
:::

## Verify

- **Status** on the registry's row is `ok` after **Test**, and
  `forge registries test <name>` exits `0`.
- On a node, open **Docker** → **Images** → **Pull image** and pull a
  private image from the registry, or run
  `forge docker image pull <node-name> ghcr.io/<org>/<repo>:<tag> --wait`.
  The job succeeds.
- Deploy a container service with a private image, for example
  `ghcr.io/<org>/<repo>/api:<tag>`. Each node's deploy job succeeds and the
  instance shows **State** `running`.
- In a Swarm cluster, deploy a container service that uses a private image.
  Its tasks start on every node.

## Troubleshooting

### Common mistakes

- **A host with a scheme or path.** `https://ghcr.io/acme` never matches an
  image's host. Enter `ghcr.io`.
- **A personal token.** It stops working when the person leaves or the token
  is revoked. Use a robot or deploy token.
- **A token with write rights for pulls only.** Anyone who may deploy can
  pull with it; give read-only rights unless Forge pushes.

### Error messages

| Symptom | Cause | Fix |
| --- | --- | --- |
| `pull access denied` or `unauthorized`, or **Status** `unauthorized` after **Test** | Wrong user name or token, or the token lacks read rights | Update the registry with a new token, then **Test** again |
| **Status** `unreachable` | The Forge server cannot reach the registry (DNS, firewall, TLS) | Check outbound HTTPS from the Forge server to the host |
| "This Forge server cannot test registries yet. Update Forge." | The Forge server is older than the console | Update Forge |
| A service deploy fails with "the registry `<host>` refused to pull … without credentials" | No registry in Forge for the image's host, or its host is spelled differently | Add a registry whose **Registry host** is exactly the image's host, then deploy again |
| A service deploy fails with "the registry `<host>` refused the credentials Forge has for it" | The token expired or cannot read this image (for GitHub, `read:packages` and access to the package) | Update the registry with a token that can read the image, then deploy again |
| A service deploy fails with `unauthorized` although pulling the same image on the node's **Docker** page works | The node's agent is older than the server and pulls without credentials | Update the agent on the node, then deploy again |
| `push only to a registry added in Forge with pushes allowed …` | The image's host has no registry in Forge, or it does not allow pushes | Add the registry, or set `--allow-push` |
| `--secret-stdin: stdin was empty` | Nothing was piped into the command | Pipe the token with `printf '%s' "$TOKEN" \|` |
| ECR pulls fail after a few hours | ECR tokens expire after 12 hours | Update the secret, or use a long-lived credential |

## Next steps

- [Docker images, volumes and networks](/docs/guides/docker-resources/)
- [Run a Docker Swarm cluster](/docs/guides/docker-swarm/)
- [`forge registries` reference](/docs/reference/cli/registries/)
- [REST API: Container registries](/docs/reference/rest-api/#container-registries)
