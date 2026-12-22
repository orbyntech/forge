---
title: Publish Forge on a domain
description: Reach the Forge console at a domain such as https://forge.example.com through an ingress route on one node or a cluster's edges, while the direct IP address keeps working.
sidebar:
  order: 31
---

This guide publishes the Forge console on a domain through an
[ingress route](/docs/guides/ingress/). The route runs on one node with
Nginx, often the Forge server itself, or on the edges of a cluster's
ingress. Nginx terminates TLS and proxies plain HTTP to the Forge server.
The direct address (`http://<forge-ip>:3880`) keeps working, and every
link Forge sends, in alert emails, webhooks and approvals, uses the domain.

```diagram
alt: Reaching Forge through an edge node or directly
flow:
  rows:
    - title: Through the edge
      steps:
        - { label: browser, edge: HTTPS }
        - { label: edge node, note: "Nginx, certificate", edge: HTTP }
        - { label: "forge-server `:3880`", tone: accent }
    - title: Direct (still works)
      steps:
        - { label: browser, edge: HTTP }
        - { label: "forge-server `:3880`", tone: accent }
```

Forge needs no certificate of its own. The ingress route handles TLS, with
Let's Encrypt or an uploaded certificate, like for any other portal on the same
edge.

## Before you begin

- **Nginx** on the node that serves the domain, or a cluster with an
  [ingress profile](/docs/guides/ingress/#set-up-a-cluster-edge-group). For
  Let's Encrypt, **Certbot** on every edge.
- A DNS record for the domain that points at the edges (yours, or
  Forge-managed through the profile).
- The edges can reach the Forge server's API port (`api_listen`, `3880` by
  default). The installer listens on `0.0.0.0:3880`.
- Creating and applying the route needs `workspace.manage` and
  `proxy.manage` on each edge with an MFA-verified session (**Admin** or
  **Platform admin**).
- Changing the public address needs `system.update` on the platform
  (**Platform admin**) with an MFA-verified session.
- Editing `forge.toml` needs root on the Forge server.

## Steps

1. **Trust the edges.** On the Forge server, add the edge nodes' addresses to
   `[security] trusted_proxies` in `/etc/forge/forge.toml`, then restart:

   ```toml
   [security]
   trusted_proxies = ["<edge-ip>"]
   ```

   When Nginx runs on the Forge server itself, use `127.0.0.1`.

   ```sh
   sudo systemctl restart forge-server
   ```

   Why: the edge terminates TLS and talks plain HTTP to Forge. Forge then
   takes the client address from `X-Forwarded-For` and the browser's scheme
   and host from `X-Forwarded-Proto` and `X-Forwarded-Host`. With `https`,
   it marks session cookies `Secure` and accepts the browser's `https`
   origin for live updates. From any other address Forge ignores these
   headers, so nobody else can fake them.

   To find an edge's address, run `forge nodes get <edge-node-name>` and
   use the address it shows, or the address the edge uses to reach the
   Forge server.

2. **Open the ingress that serves the domain.** Open **Ingress** (under
   **Traffic**) and pick the controller in the rail on the left:
   - Under **Clusters**, the cluster whose edges serve the domain. The
     route is placed on the cluster and reaches every edge of its ingress
     profile.
   - Under **Single nodes**, the node with Nginx, often the Forge server
     itself.

   Why: the controller you pick decides where the route runs. The drawer
   in the next step has no placement choice; it uses the selected
   controller.

   :::note
   **Single nodes** lists every node with Nginx installed from the
   [App Store](/docs/guides/app-store/) that is not an edge of a cluster's
   ingress. A node with no route yet shows **no routes yet** and `0`
   routes; select it and use **+ Route** to add its first route. A node
   without Nginx is not listed: install Nginx on it first. A cluster's
   header shows a **<node> only** filter for an edge once that edge has a
   route of its own; with the filter on, **+ Route** places the new route
   on that edge only.
   :::

3. **Fill in the new route.** Select **+ Route** in the page header. The
   **New route** drawer opens; its subtitle names the controller you picked.
   - **Hostnames:** `forge.example.com`. The line under it shows the name
     Forge saves the route as, `forge-example-com`.
   - **TLS:** **Automatic (Let's Encrypt)**, and your address in
     **Let's Encrypt contact email**. To use a certificate from the store,
     pick **Uploaded certificate** and the **Certificate** instead (see
     [Choose certificates](/docs/guides/ingress/#choose-certificates)).
     Leave **Redirect HTTP → HTTPS** on.
   - Card 1, the default route (`/`), answers with **Proxy**. Under
     **Endpoints**, select **Add endpoint** if no row is shown. Set
     **Target** to **Raw endpoint (ip:port)…** and enter the Forge server
     as the edge reaches it under **Port / address**: `127.0.0.1:3880` when
     Nginx runs on the Forge server, `<forge-ip>:3880` on any other edge.
   - Under **Options**, leave **websockets** on (the default).

   Why: the edge terminates TLS and proxies plain HTTP to the API port.
   The console's live updates, terminals and tunnels use WebSockets, so
   they stop working without the **websockets** chip.

   ![The New route drawer for lab-a with the hostname forge.example.com, Automatic (Let's Encrypt) TLS, and card 1 proxying to the raw endpoint 127.0.0.1:3880 with websockets on](../../../assets/screenshots/publish-forge-on-a-domain-new-route.webp)

4. **Save and apply.** Select **Save & reload**. Forge saves the route,
   checks the Nginx configuration on each edge with `nginx -t` and reloads
   Nginx without dropping connections. On success the drawer closes with
   "Route saved; Nginx reloaded on 1 edge without dropping connections"
   (the count is the number of edges). If an edge fails, the message names it
   with the error, the drawer stays open and the previous configuration
   stays live on that edge; the certificate request (Let's Encrypt) is the
   usual cause, see [Troubleshooting](#troubleshooting). To apply again
   later, select **Apply to edges** in the route's **⋯** menu on
   **Routes**.

   From the CLI, find the node id first (`forge nodes list` shows it in
   the `ID` column), then write `site.json`. For a cluster, use
   `{ "kind": "cluster", "cluster_id": "<cluster-id>" }` as the placement:

   ```json
   {
     "name": "forge-example-com",
     "domains": ["forge.example.com"],
     "placement": { "kind": "nodes", "server_ids": ["<forge-node-id>"] },
     "targets": [{ "kind": "external", "address": "127.0.0.1:3880" }],
     "tls": "acme",
     "acme_email": "<admin-email>",
     "websockets": true
   }
   ```

   Preview the Nginx configuration the edge will run, create the site and
   push it. `forge sites apply` asks `yes` first, because it reloads Nginx
   on each edge; pass `--yes` in scripts:

   ```sh
   forge sites preview --file site.json
   forge sites create --file site.json
   forge sites apply forge-example-com
   ```

   ```text
   Push site forge-example-com to its ingress nodes (https://<forge-host>)? Nginx reloads on each edge.
   Type `yes` to continue:
   ```

   The apply prints the result per edge. If an edge fails, the command
   names it with the error and exits with code `10`.

5. **Pin the public address.** The console already works on the domain
   without this step. Pinning makes emails, alerts, SSO and AI connector
   links use the domain, because those are built without a browser request
   to copy the address from. Open **Settings → Server**. In the
   **Public address** card, enter `https://forge.example.com` in
   **Pinned public address (optional)** and select **Save**. The line under
   the field shows **Links use HTTPS.** From the CLI (asks `yes` first):

   ```sh
   forge settings public-address set https://forge.example.com
   ```

   ```text
   EFFECTIVE                  SOURCE   SETTING                    CONFIGURED
   https://forge.example.com  setting  https://forge.example.com  -
   ```

   On the server host, without signing in (restart to apply):

   ```sh
   sudo runuser -u forge -- /opt/forge/forge-server --config /etc/forge/forge.toml public-address set https://forge.example.com
   sudo systemctl restart forge-server
   ```

   On a new install, pass `--public-address https://forge.example.com
   --trusted-proxies <edge-ip>` to `install.sh` instead of steps 1 and 5.

6. **Narrow the allowed hosts.** With `*`, the console answers on any name
   that points at the machine, which leaves room for DNS rebinding. In
   **Settings → Server**, under **Allowed hosts**, remove `*` and add
   `forge.example.com` plus any direct address you still use, for example
   `192.0.2.10` and `localhost` (type a host and press <kbd>Enter</kbd>),
   then select **Save**. It applies at once. Keep the address you are on in
   the list, or your next request gets `421`. From the server host (applies
   after a restart):

   ```sh
   sudo runuser -u forge -- /opt/forge/forge-server --config /etc/forge/forge.toml allowed-hosts set forge.example.com 192.0.2.10 localhost 127.0.0.1
   sudo systemctl restart forge-server
   ```

7. **If you use single sign-on,** register
   `https://forge.example.com/api/v1/auth/oidc/callback` as a redirect URI
   at your identity provider and restart `forge-server`. Forge reads the
   OIDC redirect URL at start.

## Verify

- Open `https://forge.example.com` and sign in. The browser shows a valid
  certificate.
- Open a node's terminal or watch a job. Live updates work, so the WebSocket
  origin check accepts the domain.
- Open `http://<forge-ip>:3880`. The direct address still works when it is
  in the allowed hosts; otherwise it returns `421`.
- When the next alarm fires, the **Open the alarm** link in the email, and
  `links.alarm` in a webhook payload, start with `https://forge.example.com`.
  A **Send test** message carries no alarm link.
- `forge settings public-address get` shows `SOURCE` `setting`.

## Common mistakes

- **Targeting `127.0.0.1:3880` from an edge that is not the Forge server.**
  `127.0.0.1` is the edge itself. Use `<forge-ip>:3880`.
- **Binding `api_listen` to `127.0.0.1` while a remote edge proxies to
  it.** The edge cannot connect; you get `502`.
- **Turning off the websockets chip on the route.** Terminals, tunnels and live
  updates stop working.
- **Narrowing allowed hosts before the domain works.** Add the domain
  first, check it, then remove `*`.
- **Listing a whole network in `trusted_proxies`.** Any machine in it can
  then fake client addresses. List only the edges.

## Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| The node is not listed under **Single nodes** on **Ingress** | Nginx is not installed on it, or the node is an edge of a cluster's ingress | Install **Nginx** from the App Store, or pick the cluster under **Clusters** |
| **+ Route** is disabled | The selected cluster has no ingress yet | Set it up on the cluster's **Settings** tab, or pick another controller |
| `502 Bad Gateway` on the domain | The edge cannot reach the target | On the Forge server itself, target `127.0.0.1:3880`. On another edge, target `<forge-ip>:3880`, check `api_listen` is not `127.0.0.1`, and that a firewall allows the edge |
| Terminal or live updates fail on the domain with `origin not allowed` | The edge is not in `trusted_proxies`, so Forge sees `http` while the browser uses `https` | Add the edge to `trusted_proxies` and restart, or pin the public address to exactly the origin you open |
| `421 Misdirected Request` | The domain or address is not in **Allowed hosts** | Add it in **Settings → Server**, or run `forge-server allowed-hosts clear` on the server host and restart |
| `value: use the origin only…` when you save | The address has a path, query or user name | Enter only `https://` and the host, with a port only when it is not 443 |
| Sign-in on the domain works but you are signed out on the next page | `cookie_secure = true` is fine; with `false`, the edge is not in `trusted_proxies`, so cookies lack `Secure` and the browser may drop them | Add the edge's address to `[security] trusted_proxies` and restart |
| Sign-in limits hit everyone at once | Forge sees every request as coming from the edge | Add the edge to `trusted_proxies` so Forge uses `X-Forwarded-For` |
| A passkey does not work on the domain | A passkey belongs to the name it was registered on | Sign in with password and code on the domain and register a passkey there |
| SSO returns `redirect_uri mismatch` | The IdP does not know the domain's callback, or the server was not restarted | Register the callback URL from step 7 and restart `forge-server` |
| `forge-server public-address set` changed nothing in the running console | The server reads the setting at start | Restart `forge-server`, or set it in the console or with `forge settings` |

:::caution
Only list your own edge nodes in `trusted_proxies`. A trusted address can set
the client address, host and scheme Forge sees. Emails, alerts and SSO never
use a request's host: they use the pinned public address.
:::

## Next steps

- [Ingress](/docs/guides/ingress/): placements, edges and certificates.
- [Configuration: public address](/docs/reference/configuration/#public-address)
  and [`trusted_proxies`](/docs/reference/configuration/#security).
- [`forge settings public-address`](/docs/reference/cli/settings/#forge-settings-public-address-set).
- [Email alerts](/docs/guides/email-alerts/).
