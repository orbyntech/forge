---
title: Deploy from CI with a webhook
description: Create a secret deploy URL for a service or stack, sign deliveries, and call it from GitHub Actions, GitLab CI or curl.
sidebar:
  order: 9
---

This guide shows you how to let CI deploy a service or a compose stack by
calling a secret URL. It works for Default and Docker Swarm clusters.

## Before you begin

- You need `webhook.manage` on the workspace (MFA-guarded) and the right to
  deploy the target: `deploy` on the service, or `stack.manage` on the
  stack's environment.
- By default a delivery runs with **your** permissions, checked again every
  time. If you lose the right to deploy, the webhook stops working. To keep
  it independent of a person, let it run as a service account (see
  [Who a delivery runs as](#who-a-delivery-runs-as)).

## Steps

1. Open the service (or stack) and select the **Webhooks** tab, then
   **Create webhook**.
2. Choose a **Signature**:
   - **GitHub**: GitHub signs each delivery (`X-Hub-Signature-256`).
   - **GitLab**: GitLab sends the secret in `X-Gitlab-Token` and a unique
     `X-Gitlab-Event-UUID`; both are required.
   - **Forge**: sign with an HMAC and a timestamp (best for any CI).
   - **None**: the URL alone. Use it only on a trusted network.
3. Optionally set a **Tag pattern** such as `v*`. A delivery can then deploy
   a matching image tag, sent as `{"tag": "…"}` in the JSON body. Without a
   pattern, the tag cannot be changed. A signed webhook refuses `?tag=` in
   the URL, because the signature does not cover the query. For a stack,
   reference the tag in the compose file first (see
   [Deploy a tag to a stack](#deploy-a-tag-to-a-stack)).
4. Optionally choose **Run as**: **You**, an existing service account, or
   **New service account for this webhook** (see
   [Who a delivery runs as](#who-a-delivery-runs-as)).

   ![The Create webhook dialog for the orders stack with a GitHub signature, the tag pattern v* and the Run as list open, offering You, the existing service accounts and New service account for this webhook](../../../assets/screenshots/deploy-webhooks-run-as.webp)

5. Select **Create**. Copy the **URL** and the **Secret** now: they are shown
   only once.

:::caution
Treat the URL as a password. Anyone with it (and the secret, when set) can
deploy the target. If it leaks, select **Rotate**: the old URL stops working
at once.
:::

## Who a delivery runs as

A delivery deploys as one user, whose permissions are checked again every
time:

- **You** (the default): the person who created the webhook or last changed
  or rotated it. If that person leaves or loses the right to deploy, the
  webhook stops working.
- **An existing service account**: pick one under **Run as**, or pass
  `--run-as <service-account>` to `forge webhooks create`. It needs its own
  access to the target (see [Run automation as a service account](/docs/guides/access-profiles/#run-automation-as-a-service-account)).
- **A new service account for this webhook**: **Run as → New service account
  for this webhook**, or `--run-as new`. Forge creates
  `svc-wh-<webhook name>-<6 hex>`, owned by you, and gives it the built-in
  **Developer** profile only at the target: the service itself, or, for a
  stack, the stack's environment. A stack has no permission scope of its
  own, so the account can also deploy the environment's other services and
  stacks; give a stack its own environment when that matters.

Choosing a service account needs `access.manage`. Making a new one also
needs `user.manage` on the target and every Developer action there, since
you can only hand out what you hold. After that, changing or rotating the
webhook needs `access.manage` too: whoever holds the URL acts as the account.

The audit log records each delivery with the service account as the actor;
its details keep the webhook (`via.webhook`) and the person who answers for
it (`via.created_by`). The new account and its assignment are audited as
`service_account.create` and `access.assign`.

## Call it from CI

**GitHub Actions** (Forge signature, deploy the pushed tag):

```yaml
- name: Deploy
  env:
    URL: ${{ secrets.FORGE_WEBHOOK_URL }}
    SECRET: ${{ secrets.FORGE_WEBHOOK_SECRET }}
  run: |
    body="{\"tag\":\"${GITHUB_REF_NAME}\"}"
    ts=$(date +%s)
    sig=$(printf '%s.%s' "$ts" "$body" | openssl dgst -sha256 -hmac "$SECRET" -hex | sed 's/^.* //')
    curl -fsS -X POST "$URL" -H "X-Forge-Timestamp: $ts" -H "X-Forge-Signature: sha256=$sig" -d "$body"
```

**GitLab CI** (GitLab signature):

```yaml
deploy:
  script:
    - 'curl -fsS -X POST "$FORGE_WEBHOOK_URL" -H "X-Gitlab-Token: $FORGE_WEBHOOK_SECRET" -H "X-Gitlab-Event-UUID: $(cat /proc/sys/kernel/random/uuid)" -H "Content-Type: application/json" -d "{\"tag\":\"$CI_COMMIT_TAG\"}"'
```

**curl** (no signature; only an unsigned webhook takes `?tag=`):

```sh
curl -fsS -X POST "https://<forge-host>/hooks/<token>?tag=v1.4.0"
```

**Forge CLI**: `forge webhooks create` takes the name as a positional
argument or as `--name`:

```sh
forge webhooks create --name ci --service <service> --signature forge --tag-pattern 'v*'
```

The answer is `202` with the jobs started and a `status_url`. To wait in CI,
poll it until `status` is `succeeded` or `failed`:

```sh
curl -fsS "https://<forge-host>/hooks/<token>/jobs/<job-id>"
```

Poll every few seconds. Forge accepts 60 webhook requests a minute from one
address, deliveries and status checks together, and answers `429` above that.

When the service [uses its release
strategy](/docs/concepts/deployments/#which-deploys-use-the-strategy), a
delivery changes only the image tag and keeps the rest of the definition. The
`status_url` then follows the whole rollout: it stays `running` until the new
version has all the traffic, and reports `failed` when the rollout fails or
is rolled back. The delivery is refused, and nothing changes, when:

| Status | Reason |
| --- | --- |
| `409` | A rollout of the service is still running, or [other services use the container name](/docs/concepts/deployments/#the-container-name-changes-once) that the first release takes away |
| `422` | The strategy cannot run, for example because no endpoint routes to the service |

## Deploy a tag to a stack

A stack has no single image, so a stack webhook writes the delivery's tag
into the stack's sealed `.env` as `FORGE_TAG`, as a new revision, and then
deploys the stack. Use the variable where an image should follow the tag:

```yaml
services:
  api:
    image: ghcr.io/<org>/<app>:${FORGE_TAG}
  worker:
    image: ghcr.io/<org>/<app>-worker:${FORGE_TAG:-latest}
```

- A compose file that does not reference `FORGE_TAG` (`${FORGE_TAG}`,
  `${FORGE_TAG:-…}` or `$FORGE_TAG`) refuses a delivery with a tag (`422`)
  and nothing changes.
- When the deploy is refused, the previous `FORGE_TAG` is put back, so the
  stack runs as before.
- A delivery without a tag deploys the current revision.

## Privileged settings

A deploy needs `stack.privileged` with MFA when the service has a host
folder outside its own folder and the node's approved read-write directory
roots, a read-only mount inside `/etc`, or an added capability, device or
sysctl. A webhook delivery never carries MFA, so for a single-container
service (not Swarm, not a stack) it can reuse an earlier approval:

1. An administrator deploys the service once with an MFA-verified session.
   That deploy approves the service's definition on each node, except for
   the image tag.
2. Later deliveries deploy without MFA while the definition is unchanged
   apart from the tag they set. Each such job runs as the approving
   deploy's principal and context, and the job engine re-checks
   `stack.privileged` at every step. The `service.deploy` audit record lists
   the reused approvals in `approved_by_jobs`.
3. Any other change to the service (another image repository, port, volume,
   variable or privileged setting), or a new node, voids the approval.
   Until an administrator deploys again with MFA, the delivery answers
   `403`, and the message lists the service's privileged settings.
4. Where the operator set [`[security]
   privileged_approval_days`](/docs/reference/configuration/), an approval
   also stops counting for deliveries after that many days. Deploy the
   service again to renew it. By default approvals do not expire.

To see whether an approval still holds, open
`GET /api/v1/services/{id}/privileged-approvals`: `current` is `true` per
node while the approval counts. `proof` says what it rests on: `factor` (a
person verified a second factor) or `elevated_token` (an elevated API key,
without a person), and `expires_at` when it ends.

```sh
forge api get /api/v1/services/<service-id>/privileged-approvals
```

:::note
Only read-write **directory** file roots approve bind mounts. A read-only
root, and the whole-node root (`/`), approve none: a mount there stays
privileged. See [Approve file roots](/docs/guides/approve-file-roots/).
:::

## Replays

Forge accepts each signed delivery once. It keeps a marker per delivery in
its database for 30 days, so a restart does not forget it:

- **GitHub**: the body signature. `X-GitHub-Delivery` is not signed, so it is
  not used; GitHub's **Redeliver** of the same payload is refused as a replay.
- **Forge**: the signature, which covers the timestamp. A delivery older than
  5 minutes is refused as stale anyway.
- **GitLab**: `X-Gitlab-Event-UUID`. GitLab signs nothing, so anyone who sees
  one delivery's token can send new ones; prefer **Forge** or **GitHub**.

A GitHub signature has no timestamp: a captured delivery becomes acceptable
again after 30 days. Rotate the secret if one may have leaked.

A replayed delivery answers `409` with a message that says how to send a new
one for the webhook's signature. See
[REST API: deploy webhooks](/docs/reference/rest-api/#deploy-webhooks).

### Redeploy the same tag

With the **Forge** signature, sign the same body again with the current
time. The new `X-Forge-Timestamp` makes the delivery new:

```sh
body='{"tag":"v1.4.0"}'
ts=$(date +%s)
sig=$(printf '%s.%s' "$ts" "$body" | openssl dgst -sha256 -hmac "$FORGE_WEBHOOK_SECRET" -hex | sed 's/^.* //')
curl -fsS -X POST "$FORGE_WEBHOOK_URL" -H "X-Forge-Timestamp: $ts" -H "X-Forge-Signature: sha256=$sig" -d "$body"
```

A **GitHub** signature covers only the body, so the same body is always the
same delivery. To redeploy a tag, change the body, for example by adding the
CI run id (`{"tag":"v1.4.0","run":"<run-id>"}`); Forge reads only `tag`. Or
switch the webhook to the **Forge** signature.

With **GitLab**, send a new `X-Gitlab-Event-UUID`.

## Verify

- The webhook's **Deliveries** list shows the call as **accepted** with its
  job.
- The service's deployment history shows the deploy, made through the
  webhook by you or by the service account it runs as.

## Troubleshooting

| Answer | Cause | Fix |
| --- | --- | --- |
| `400` | A GitLab delivery without `X-Gitlab-Event-UUID` | Send a unique id with each call |
| `409` `this delivery was already received: …` | The same signed delivery was already received | Follow the message: sign again with a new `X-Forge-Timestamp`, change the body for GitHub, or send a new `X-Gitlab-Event-UUID` (see [Redeploy the same tag](#redeploy-the-same-tag)) |
| `401` | Signature missing or wrong, or the timestamp is more than 5 minutes off | Sign the exact body; sync the CI clock |
| `404` | Wrong or rotated URL | Use the current URL |
| `422` | A tag was sent but the webhook has no pattern, the tag does not match, or a signed webhook got `?tag=` | Set a tag pattern, send a matching tag, and put it in the JSON body |
| `503` | Forge could not record the replay marker | Try again; check the server log and database |
| `403` | The webhook is disabled, or the user it runs as (its creator or its service account) is gone, disabled or can no longer deploy | Enable it, give that user access again, or change **Run as** |
| `403` `…; privileged settings of this service: …` | The service needs `stack.privileged` and no MFA-approved deploy of the current definition exists on that node (the service changed since, or was never deployed with MFA) | Have an administrator deploy the service once with MFA (see [Privileged settings](#privileged-settings)) |
| `422` `the stack's compose file does not use ${FORGE_TAG}` | A stack delivery sent a tag, and no image uses it | Write the images as `image: <repo>:${FORGE_TAG}` (see [Deploy a tag to a stack](#deploy-a-tag-to-a-stack)) |
| `429` | Too many calls | Slow down; at most 10 per minute per webhook |

## Next steps

- [Run a Docker Swarm cluster](/docs/guides/docker-swarm/)
- [Redeploy when an image tag moves](/docs/guides/services/#redeploy-when-an-image-tag-moves),
  when the registry, not CI, should trigger the deploy
- [REST API: deploy webhooks](/docs/reference/rest-api/#deploy-webhooks)
