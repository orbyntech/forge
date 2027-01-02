---
title: Deploy from CI
description: Roll out a service or a compose stack from GitHub Actions or GitLab CI with a service account limited to it.
sidebar:
  order: 8
---

This guide shows you how to let a CI pipeline deploy one service with
`forge deploy apply --wait`, or one compose stack with
`forge stacks apply --wait`, using a service account whose access is limited
to that target. A service account keeps deploys working when the person who
set them up leaves, and the audit log shows the pipeline, not a person. For
the deployment document, see
[Deploy a service from YAML](/docs/guides/deploy-with-yaml/). To trigger
deploys with a URL instead of the CLI, see
[Deploy from CI with a webhook](/docs/guides/deploy-webhooks/).

## Before you begin

- **Permissions to set it up.** Creating the service account and issuing its
  token needs `access.manage`; giving it a profile needs `user.manage` on the
  scope, and you can only hand out actions you hold yourself. **Admin** and
  **Platform admin** have these. When MFA is required on the server, verify
  your session first (`forge auth step-up`).
- **A service that has been deployed once**, so it exists with its nodes and
  secrets. A first apply that creates the service needs `deploy` on the
  environment instead of on the service.
- **A `forge.deploy.yaml`** in the repository. See
  [Deployment YAML](/docs/reference/deployment-yaml/).
- **The CLI** on the runner: the static Linux build from the release assets.
  See [Install](/docs/reference/cli/#install).
- **Network.** The runner reaches the Forge server over HTTPS.

## Steps

### 1. Create an access profile with only what a deploy needs

```sh
forge access profiles create "CI deployer" --action view --action deploy --action job.create
```

- `view` lets the pipeline read the service and follow the rollout.
- `deploy` lets it start, pause, abort and roll back deployments.
- `job.create` lets the deploy start jobs on the nodes.

Nothing else: the account cannot change access, approve its own deployments
or open a shell.

### 2. Create the service account and assign the profile

```sh
forge service-accounts create ci-web --description "Deploys web from CI"
forge services show web --environment prod -o json | jq -r '.result.id'
forge access assignments add svc-ci-web "CI deployer" service:<service-id> --yes
```

The account is named `svc-ci-web`. Assigning the profile on
`service:<service-id>` limits it to that one service. It cannot approve:
approvals need `deploy.approve` and a person.

In the console, you can do the same on **Admin → Team & access**; see
[Run automation as a service account](/docs/guides/access-profiles/#run-automation-as-a-service-account).

### 3. Issue a token and store it as a CI secret

```sh
(umask 077; forge -o json service-accounts token-create ci-web gha --expires-days 90 \
  --allow service:<service-id>=view,deploy,job.create \
  | jq -r '.result.secret' > ci-web.token)
```

- `--allow` restricts the token further than the account, so a leaked token
  can do even less. Without it, the token acts with all of the account's
  access.
- `umask 077` keeps the file readable by you only.

Save the file's content as the secret `FORGE_TOKEN` in your CI system, then
delete the file. Save the server URL as `FORGE_SERVER`. The CLI reads both
from the environment, so the token never appears on a command line.

### 4. Add the pipeline

Pin the image by digest, or let Forge pin the tag on the first pull.

**GitHub Actions**

```yaml
# .github/workflows/deploy.yml
name: deploy
on:
  push:
    branches: [main]
jobs:
  deploy:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - name: Install the Forge CLI
        run: |
          curl -fsSL -o forge "<forge-cli-download-url>/forge-cli-x86_64-unknown-linux-musl"
          chmod +x forge
      - name: Deploy
        env:
          FORGE_SERVER: ${{ secrets.FORGE_SERVER }}
          FORGE_TOKEN: ${{ secrets.FORGE_TOKEN }}
        run: ./forge --non-interactive deploy apply -f forge.deploy.yaml --image "ghcr.io/<org>/web:${GITHUB_SHA}" --environment prod --wait --timeout 30
```

**GitLab CI**

```yaml
# .gitlab-ci.yml
deploy:
  stage: deploy
  image: alpine:3
  rules:
    - if: $CI_COMMIT_BRANCH == "main"
  script:
    - apk add --no-cache curl
    - curl -fsSL -o forge "<forge-cli-download-url>/forge-cli-x86_64-unknown-linux-musl"
    - chmod +x forge
    - ./forge --non-interactive deploy apply -f forge.deploy.yaml --image "registry.gitlab.com/<group>/web:${CI_COMMIT_SHA}" --environment prod --wait --timeout 30
```

In GitLab, set `FORGE_SERVER` and `FORGE_TOKEN` as masked, protected CI/CD
variables.

`--image` releases that image instead of the one in the document, so the file
in the repository stays unchanged. `--non-interactive` makes the CLI fail with
a typed error instead of waiting for input. `--timeout 30` stops waiting after 30 minutes; the rollout goes on
in Forge.

:::caution
Pass the token only through the `FORGE_TOKEN` environment variable. Never
put it in the YAML, a command line or a URL. Rotate it before it expires,
and revoke it with `forge service-accounts token-revoke` when you stop using
it. The revoke asks you to retype the token id at a terminal, so run it by
hand, not from a pipeline.
:::

### 5. Read the result in the pipeline

The step's log shows the plan and the rollout's events, ending with:

```text
· release 12 is live
ID               RELEASE  FROM  KIND  STRATEGY  STATE      STEP  ERROR
<deployment-id>  12       -     -     -         succeeded  -     -
```

The exit status tells the pipeline what happened:

| Exit | Meaning |
| --- | --- |
| `0` | The release is live |
| `10` | The rollout failed, was aborted or was rolled back |
| `8` | `--timeout` passed; the rollout goes on in Forge |
| `7` | The service already has a deployment running, or other services use the [container name that goes away](/docs/concepts/deployments/#the-container-name-changes-once) (`--allow-name-change` confirms it) |
| `5` | An MFA-guarded action was needed and the token is not elevated |
| `4` | The token may not deploy this service |
| `3` | `FORGE_TOKEN` or `FORGE_SERVER` is missing, or the token expired |
| `2` | The document or the plan was refused |

The deploy appears in the deployments feed with the source **Release**: on
**Overview → Recent deployments**, and on the environment's **Deployments**
tab, where the row also says who it ran as (`by <principal>`, the service
account). Select it to follow the rollout live while the pipeline runs.

![The Overview page's Recent deployments card, with the newest storefront release started by a service account at the top](../../../assets/screenshots/deploy-from-ci-recent-deployments.webp)

## Deploy a compose stack

A pipeline can roll out a compose stack from a
[`forge.stack.yaml`](/docs/reference/stack-yaml/) the same way.

1. Give the service account `view`, `stack.manage` and `job.create` on the
   environment, and `server.manage` on each of the stack's nodes:

   ```sh
   forge access profiles create "CI stacks" --action view --action stack.manage --action job.create --action server.manage
   forge access assignments add svc-ci-web "CI stacks" environment:<environment-id> --yes
   forge access assignments add svc-ci-web "CI stacks" server:<node-id> --yes
   ```

   A stack has no permission scope of its own, so the account can manage
   every stack in that environment.

2. Run the apply step instead of `forge deploy apply`:

   ```sh
   ./forge --non-interactive stacks apply -f forge.stack.yaml --environment prod --wait --timeout 30
   ```

   `--non-interactive` also answers the apply's confirmation, so no `--yes`
   is needed.

| Exit | Meaning |
| --- | --- |
| `0` | The stack is live on every node |
| `1` | The document or the plan was refused |
| `2` | A node failed; later nodes were not deployed |
| `7` | A rollout of the stack is already running |
| `8` | `--timeout` passed; the rollout goes on in Forge |

A stack apply runs as one `stack.rollout` job; follow it in **Observe →
Jobs**. It is not recorded in the deployments feed. A stack deploy webhook
is, with the source **Webhook**.

Stacks with host-access settings need `stack.privileged`. When MFA is
required on the server, a token holds MFA only when it is elevated
(`token-create --elevated`, which needs `[security] allow_elevated_tokens`).
Keep such settings out of stacks you deploy from CI where you can.

## Verify

- The pipeline step ends with `· release <n> is live` and exit `0`.
- `forge deploy history web -n prod` shows the deployment as `succeeded`.
- `forge deployments list --service <service-id>` shows it with `SOURCE`
  `release` and `BY` the service account.
- **Observe → Audit log** lists `deployment.apply` and `deployment.succeeded`
  for the service account.

## Troubleshooting

### Common mistakes

- **Assigning the profile at the wrong scope.** A profile on another
  service, or on a project the service is not in, gives exit `4`.
- **Forgetting `job.create`.** The deploy cannot start jobs on the nodes and
  is refused.
- **Running deletes in CI.** Every CLI delete, remove, revoke and prune asks
  a person to type a name at a terminal; in a pipeline it exits `2` with
  `confirmation_needs_terminal`. Do clean-up by hand.
- **A strategy with an approval step.** The pipeline waits until someone
  approves, and exits `8` when `--timeout` passes first.
- **A token printed in the log.** Never `echo` it or pass it as a flag; use
  the masked variable.

### Error messages

| Symptom | Cause | Fix |
| --- | --- | --- |
| Exit `4`, permission denied | The profile is assigned at another scope, or lacks `job.create` | Assign the profile on `service:<service-id>` with `view`, `deploy` and `job.create` |
| Exit `4` on a new service | Creating a service needs `deploy` on the environment | Deploy the service once by hand, or assign the profile on `environment:<environment-id>` |
| Exit `5` | MFA is required and the document needs an MFA-guarded action, such as container volumes outside the app folder (`stack.privileged`) | Keep volumes inside the app folder, or use an elevated token |
| Exit `8` with a manual or approval strategy | The rollout waits for a person | Approve it in the console or with `forge deploy approve`, or raise `--timeout` |
| Exit `3` | `FORGE_TOKEN` or `FORGE_SERVER` is missing, or the token expired | Check the CI variables; issue a new token |
| Exit `2`, `confirmation_needs_terminal` | The pipeline ran a delete | Run deletes by hand at a terminal |

## Next steps

- [Deploy a service from YAML](/docs/guides/deploy-with-yaml/)
- [Deploy from CI with a webhook](/docs/guides/deploy-webhooks/)
- [`forge deploy`](/docs/reference/cli/deploy/)
- [`forge service-accounts`](/docs/reference/cli/service-accounts/)
- [Access profiles](/docs/guides/access-profiles/)
