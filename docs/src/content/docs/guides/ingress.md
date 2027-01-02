---
title: Ingress
description: Publish domains through Nginx on one node or a cluster's edge group, with proxy, load-balancer, redirect and static rules, certificates, caching, access control, custom configuration and per-endpoint logs.
sidebar:
  order: 7
---

This guide shows you how to publish domains through Nginx. Each set of
hostnames with its path rules is a *route*; the full editor, the API and the
CLI call it an *endpoint* or a *site*. You serve it from one node with
Nginx, or from a cluster's edge group, which an ingress profile defines.

**Traffic → Ingress** lists the Nginx *controllers* in a rail on the left,
one entry for each Nginx installation:

- **Clusters** lists every cluster with an ingress. A route placed directly
  on one of its edge nodes is listed under the cluster too, marked
  **<node> only**. That route stays on that edge and doesn't follow the
  cluster to its other edges. The note in the header filters the routes to
  one edge.
- **Single nodes** lists nodes with Nginx installed, or serving routes of
  their own, that aren't an edge of any cluster's ingress. A node with Nginx
  and no route yet shows **no routes yet**; select it and use **+ Route** to
  add its first route. If the node belongs to a cluster that has no ingress,
  the entry names that cluster. Nginx on an edge counts once, as part of its
  cluster.
- **No ingress yet** lists clusters without an ingress profile, so you can
  set one up. They don't count as ingresses. A cluster is left out while one of
  its nodes serves routes as a single node, unless the cluster has routes of
  its own or you have it open. To set it up, select **+ Ingress**, then
  **Set up Nginx on \<cluster\>**.

![The Ingress page with the controllers rail listing cluster lab-a with an ingress and lab-b under No ingress yet; lab-a's header notes one route placed on a single edge, and the status.example.com route is marked lab-c only](../../../assets/screenshots/ingress-controllers-rail.webp)

The **Ingresses** figure, the rail's count and the **Routes per ingress**
bars count the same entries. Each entry shows a status dot, its edges, its
route count and its requests per second. Pick one to see its tabs:

| Tab | Shown for | What it holds |
| --- | --- | --- |
| **Routes** | Every controller | The routes it serves, one row per path rule, grouped by host |
| **Upstreams** | A cluster with an ingress | Each route's edges, targets and the node addresses Nginx forwards to (see [Check routing and traffic](#check-routing-and-traffic)) |
| **Settings** | Clusters | The cluster's ingress profile (see [Set up a cluster edge group](#set-up-a-cluster-edge-group)) |
| **Health** | A cluster with an ingress | Load through the edges, each edge's state and the DNS records |
| **Certificates** | Every controller | Let's Encrypt and uploaded certificates (see [Choose certificates](#choose-certificates)) |
| **Nginx config** | Every controller | The generated, read-only Nginx configuration of one route |

A cluster without an ingress opens on **Settings**. The page remembers the
last controller and tab you picked.

## Before you begin

| Task | Cedar action | Resource | Roles |
| --- | --- | --- | --- |
| Create, edit, delete a route | `workspace.manage` | Workspace | **Platform admin**, **Admin** |
| Save or apply a non-empty custom configuration | `server.command` (MFA) | Each edge | **Platform admin**, **Admin**, **Operator** |
| Save a route with a static directory | `file.read` | Each edge | **Platform admin**, **Admin**, **Operator** |
| Apply, remove, renew, clear the cache | `proxy.manage` (MFA) | Each edge | **Platform admin**, **Admin**, **Operator** |
| Apply with an uploaded certificate | `certificate.use` (MFA) | Workspace | **Platform admin**, **Admin** |
| Read a route's logs | `server.manage` | That edge | **Platform admin**, **Admin**, **Operator** |
| Edit a cluster's ingress profile | `workspace.manage` on the cluster, and `proxy.manage` (MFA) on each edge to apply it | Cluster, edges | **Platform admin**, **Admin** |

- Edge nodes run Linux. Windows nodes cannot be edges.
- Install **Nginx** from the [App Store](/docs/guides/app-store/) on every
  edge. The App Store installs the distribution's package. Generated
  configs work on Nginx 1.18 and newer: HTTP/2 is turned on with
  `listen 443 ssl http2`, which Nginx 1.25.1 and newer accept with a
  deprecation warning.
- For Let's Encrypt, install **Certbot** on every edge. For Forge-managed DNS,
  install **PowerDNS** on a node.
- To use the newer endpoint features (path rules, redirects, static files,
  cache, compression, access control, per-endpoint logs), update the agent
  on every edge first. See the
  [upgrade note](/docs/reference/upgrade-notes/#ingress-endpoints-one-list-and-a-full-editor).

Proxied requests carry `Host`, `X-Real-IP`, `X-Forwarded-For`,
`X-Forwarded-Proto` and `X-Forwarded-Host`. Edges reach services over the
[cluster network](/docs/guides/cluster-network/), so services need no public
address.

## Choose a placement

Each endpoint has one placement:

| Placement | Edges | Use it for |
| --- | --- | --- |
| **A node with Nginx** | The nodes you tick. Each gets the same config | A single public node, or a few nodes behind DNS or Keepalived that you manage yourself |
| **A cluster's edge group** | The edges of the cluster's [ingress profile](#set-up-a-cluster-edge-group) | Several edges with Forge-managed DNS and failover |

A placement on a cluster needs an ingress profile on that cluster. The
endpoint then follows the profile: add an edge to the profile and the next
apply reaches it.

## Set up a cluster edge group

Skip this section when you serve endpoints from single nodes.

1. Open **Ingress**, pick the cluster in the controllers rail and select
   the **Settings** tab. For a cluster without an ingress you can also
   select **+ Ingress → Set up Nginx on** *cluster*. To create a cluster
   with an ingress in one go, select **+ Ingress → New cluster with an
   ingress…**.
2. Under **Layout**, pick one:
   - **Single edge:** one edge serves every endpoint. Point your domains at
     its public IP yourself; Forge needs no DNS.
   - **Active · standby:** the primary serves traffic. When it fails, DNS
     moves to a backup.
   - **Active · active:** every edge serves traffic, with DNS round-robin
     over the healthy edges.
3. Under **Edge nodes**, tick the nodes that run Nginx and fill in each
   edge's **public IP**, the address clients and DNS use. With
   active-standby, mark one edge primary.
4. Under **Traffic & DNS**, set what you need:
   - **Forge-managed records:** pick a PowerDNS node. Forge keeps an A/AAAA
     record for every endpoint domain in the longest matching zone on that
     node.
   - **Record TTL (s):** 60 by default. Lower values fail over faster.
   - **Automatic failover:** Forge checks each edge every 15 seconds. The
     agent must be online and Nginx on the public IP must answer HTTP. Three
     failed checks in a row take an edge out of DNS; three good checks bring
     it back. Each move is audited as `ingress.dns.failover`.
   - **Failover:** DNS by default. Pick
     **Virtual IP (keepalived, edges on one LAN)** only when the edges share
     one LAN.
5. Optionally open **Nginx tuning** for worker connections, keep-alive,
   upstream timeout, rate limit, the access log format, gzip,
   **HSTS for new endpoints** and **Show Nginx version**. Under **Advanced** are trusted proxies
   and custom `http {}` directives. See
   [What a profile changes on a node](#what-a-profile-changes-on-a-node). If an edge lacks Nginx, or the DNS node
   lacks PowerDNS, a **Missing** bar offers **Install**.
6. Select **Save & apply** in the bar at the bottom, or **Save** to keep
   the profile without touching the edges and **Apply** later. Forge writes
   the profile to every edge, runs `nginx -t` (and puts the previous file
   back if it fails), and publishes DNS. When the server requires MFA,
   applying needs an MFA session, and the editor says so until your
   session is verified. Saves and applies are audited.

From the command line:

```sh
# One edge
forge clusters ingress set <cluster> --edge <node-name> --yes
# Two edges, the first one primary
forge clusters ingress set <cluster> --edge <node-name>=192.0.2.10 --edge <node-name>=192.0.2.11 --mode active_standby --yes
# Push the saved profile to the edges
forge clusters ingress apply <cluster> --yes
```

DNS, VRRP and tuning go in a JSON file; see the
[ingress profile reference](/docs/reference/cli/clusters/#ingress-profile).

### What a profile changes on a node

An edge can also serve sites that Forge does not manage. The profile leaves
them alone:

| Setting | Applies to |
| --- | --- |
| Keep-alive, upstream timeout, gzip, rate limit, trusted proxies, access log format, **Show Nginx version** | Forge's endpoints on the edge |
| **HSTS for new endpoints** | Nothing that exists: a new endpoint starts with it, and you can change it there. Under the switch, Forge names the endpoints that have HSTS off |
| Worker connections | The whole Nginx of the edge: Forge sets it in the `events` block of `/etc/nginx/nginx.conf` |
| Custom `http {}` directives | The whole Nginx of the edge, other sites included |

Nginx sets HTTP/2 per port, so once an endpoint serves HTTPS on an edge, other
sites on the same port also speak HTTP/2.

An endpoint's own setting wins over the profile's. Each endpoint has its own
request body limit and read timeouts, so the profile's `client_max_body_mb`
has no effect on endpoints, and its upstream timeout counts only for paths in
a custom configuration. The rate limit counts a client's requests over every
endpoint of the edge.

Before you apply custom `http {}` directives to an edge with sites of its own,
the console names those sites and asks. It also asks when an edge has not said
which sites it has.

When a custom directive such as `gzip` is also in `/etc/nginx/nginx.conf`, where
Nginx takes it only once, Forge comments out the line there and puts it back
when you remove the directive or the profile. It never does this with
directives that decide who may reach a site or that Nginx adds up, such as
`deny`, `limit_req`, `real_ip_header` or `add_header`.

Removing the profile (`forge clusters ingress remove`) takes the ingress off
every edge. Each edge it succeeded on loses its edge role. An edge that was
offline or failed keeps the role until you remove the profile again. The
other profile settings stay for when you add an edge again.

:::caution
Custom `http {}` directives run as root on every edge. They use the same
[allowlist as an endpoint's custom configuration](#custom-configuration), and
saving or applying a non-empty block needs `server.command` (MFA) on every
edge.
:::

## Add a route

1. Open **Ingress** and pick the controller that serves the route: a
   cluster with an ingress, or a single node. For a node's first route,
   install **Nginx** on it from the App Store; it then appears under
   **Single nodes**.
2. Select **+ Route**. The route drawer opens on the right.
3. Enter the **Hostnames**, separated by commas. The first is the primary;
   the route is saved under a name made from it, used for file names. A
   wildcard hostname needs an uploaded certificate.
4. Pick **TLS**: **Automatic (Let's Encrypt)** with a **Let's Encrypt
   contact email**, **Uploaded certificate** with a **Certificate**, or
   **Off (HTTP only)**. **Redirect HTTP → HTTPS** is on by default while
   TLS is on.
5. Fill in card 1, the default route (`/`), which answers every path the
   other rules do not. Under **Answers with**, pick:

   | Type | What you set |
   | --- | --- |
   | **Proxy** | One or more **Endpoints**, each a **Target** and a **Port / address**. With several, pick the **Load balancing** method. A warning appears when the service does not publish the port |
   | **Redirect** | **Redirect to**, a URL, the **Status** (301 by default) and **keep path** |
   | **Static files** | **Directory on the edge** and **Index file**; **single-page app** serves the index for unknown paths. The directory must be inside an approved file root on every edge (see [Serve static files](#serve-static-files)) |

6. To send a path elsewhere, select **Add path rule** and fill in its card
   the same way, with a **Path** such as `/api`. Proxy cards also have the
   **Upstream read timeout** and the chips **strip prefix**, **websockets**,
   **keep Host header** and **buffering**.
7. Under **Site options**, set **compress**, **HSTS**, **Max request body**
   and **Rate limit per client IP** if you need them. **HSTS** needs TLS:
   with **Off (HTTP only)** it is off and disabled, and your choice comes
   back when you turn TLS on. A new route starts with the cluster's setting;
   after that, only the route decides.
8. Select **Save & reload**. Forge saves the route and applies it to the
   controller's edges: Nginx checks the configuration with `nginx -t`, then
   reloads without dropping connections. If applying fails on an edge, the
   route stays saved and the previous configuration stays live there.

Access rules, cache, domain redirects, custom configuration, DNS publishing
and standby targets are in the full editor after the first save (see
[Edit a route](#edit-a-route)).

A target is one of:

- **Service:** a Forge service, picked by environment and name. Forge sends
  traffic to every node the service runs on (see
  [Which node address the edges use](#which-node-address-the-edges-use)).
  The port is the one the service answers on at each node's address. For a
  container service, the editor fills in its first published host port
  (`8080` for `8080:80`), else its `PORT` variable, else `80`. For a compose
  stack service, the port is the port the stack publishes on the node, not
  the container port.
  Replicas are active upstreams; standby placements are used only when every
  replica is down.
- **Node port:** a node and a port.
- **Address:** any `host:port`.

In the drawer, **Raw endpoint (ip:port)…** is an address target. Targets
are resolved again on every apply, so they follow deploys and moves.

**Expose through ingress**, under **Danger zone** on a service's **Settings** tab,
opens a **New endpoint** dialog with the service and its port filled in
(see [Run on several nodes](/docs/guides/services/#run-on-several-nodes)).
Enter the **Domains**, check **Served by** and create it. Saving there
does not touch the edges: select **Apply to edges** in the route's **⋯**
menu on **Ingress** afterwards.

## What Nginx answers for other names

A request can reach an edge with a name that no endpoint serves, or with the
bare IP address. When you apply an endpoint, Forge also writes
`/etc/nginx/forge/sites/_unknown.conf`, which closes such connections without
an answer, for HTTP and HTTPS. Without it, Nginx answers them with whichever
site comes first.

- **An edge with its own `default_server` is not changed.** Forge reads the
  whole Nginx configuration and adds its answer, on ports 80 and 443, only where
  one of its endpoints would answer otherwise.
- **Nginx before 1.19.4 cannot refuse a name during the TLS handshake.** There
  the handshake finishes with the certificate of one of the edge's endpoints,
  and Nginx then closes the connection.
- **To answer them with an endpoint,** turn on **Answer unknown names** under
  **Domains** in the full editor (`default_site`). One endpoint per edge and port can have it.
  On an edge with its own `default_server`, the apply fails and names the file
  that has it.

:::caution
Monitors, load balancers and health checks that ask the edge by its IP address
get no answer from an endpoint. Have them send the endpoint's name in the
`Host` header, or turn on **Answer unknown names**.
:::

If Forge cannot read a file of the Nginx configuration that has `listen`
lines, it leaves `_unknown.conf` as it is and the apply shows a warning that
names the file.

If you add a `default_server` of your own later, `nginx -t` reports a
duplicate default server. Delete `_unknown.conf` and reload Nginx: Forge does
not write it again while yours is there.

## Apply and remove a route

**Save & reload** in the drawer applies the route. To apply it again
without changes, select **Apply to edges** in the row's **⋯** menu on
**Routes**.

On each edge, applying writes the route's main configuration
to `/etc/nginx/forge/sites/<name>.conf` and its custom configuration to
`/etc/nginx/forge/custom/<name>.conf`. It then runs `nginx -t` and reloads
Nginx. If the test fails, the previous files are put back and the `nginx -t`
error is shown, so a mistake never takes the edge down. With Let's Encrypt
the endpoint is first served over HTTP for the challenge. Then the
certificate is issued and HTTPS turned on.

Each edge is an audited `agent.command` job. A route without edges cannot
be applied or removed. **Remove from edges** takes the files off every edge
and leaves DNS records as they are. **Delete** removes the route from
Forge; it is enabled only once the route is applied nowhere, so remove it
from its edges first.

## Edit a route

Click a row on **Routes**, or select **Edit route** in its **⋯** menu, to
open the route drawer. Change what you need and select **Save & reload**.

For everything else, select **Advanced** in the drawer's footer, or
**Advanced editor** on the **Nginx config** tab. The full editor opens as
its own page (`/ingress/endpoints/<endpoint-id>`), with the sections listed
on the left:

| Section | What you set |
| --- | --- |
| **Domains** | The domain list, and the **HTTP port** (80 by default) and **HTTPS port** (443 by default). Let's Encrypt needs the HTTP port at 80 |
| **Routing** | The **Default route ( / )** and the **Path rules** (see [Route by path](#route-by-path)) |
| **Performance** | **Cache** and **Compression** (see [Cache and compress](#cache-and-compress)) |
| **Access** | **IP access**, **Basic authentication**, **Limits**, **Security headers** and **Hotlink protection** (see [Control access](#control-access)) |
| **Maintenance** | **Maintenance mode** and the **Page for visitors** (see [Show a page when the service does not answer](#show-a-page-when-the-service-does-not-answer)) |
| **SSL** | The current certificate, **Force HTTPS**, **HSTS**, and the certificate source (see [Choose certificates](#choose-certificates)) |
| **Redirects** | Domain and path redirects (see [Redirect domains and paths](#redirect-domains-and-paths)) |
| **Config file** | **Main configuration** (read-only) and **Custom configuration** (see [Custom configuration](#custom-configuration)) |
| **Logs** | The endpoint's access and error logs on each edge (see [Read the logs](#read-the-logs)) |
| **Placement** | **Served by**, **Apply status** per edge, and **DNS** |

In the full editor, select **Save**, then **Apply to edges**. Changes made
there reach the edges only on apply. Every save is audited as
`site.update`.

### Route by path

The **Default route ( / )** handles every request no path rule matches. In the
full editor's **Routing** section, each **Path rules** entry has a
**Match** (**Prefix**, **Exact** or **Regex**, case-sensitive), a **Path**
and a **Rule type**: **Proxy**, **Load balancer**, **Redirect** or
**Static**. Rules are checked before the default route; use **Move up** and
**Move down** to order them. Path rules added in the route drawer are
prefix rules. A route has at most 50 path rules.

Proxy and load-balancer rules have these options:

| Option | Default | Effect |
| --- | --- | --- |
| **Preserve Host** | on | Send the client's `Host` upstream; off sends the target's address |
| **Strip prefix** | off | The upstream sees `/x` instead of `/api/x`. Only for prefix rules whose path ends in `/` |
| **WebSockets** | on | Pass WebSocket upgrades |
| **Buffering** | on | Turn off for streaming responses such as server-sent events |
| **Read the whole request first** | on | The service gets a request when all of it has arrived. Turn off for large uploads |
| **Read timeout (s)** | 300 | 1–3600 |
| **Send timeout (s)** | 60 | 1–3600 |
| **Connect timeout (s)** | 5 | 1–300 |

A path rule can also have its own limits. Under **Who may use this path**, pick
**As the endpoint**, **Its own addresses**, which replace the endpoint's lists
on this path, or **Everybody**. Leave **Rate limit** empty to use the
endpoint's; `0` lifts the limit for the path.

When the endpoint has an **Allow only** list, a path with its own addresses
needs one too. A **Deny** list alone would let everybody else use the path, so
Forge refuses to save it. To allow everybody except a few addresses, enter
`0.0.0.0/0` and `::/0` under **Allow only**.

A prefix rule with its own addresses comes before every regular-expression
rule, so no such rule can serve a path below it.

A load balancer also has **Standby targets** (used only when every active
target is down) and **Balancing**: round robin, least connections or IP hash.
Nginx cannot combine IP hash with standby targets, so Forge refuses to save
the two together.

A redirect rule has **Redirect to** (an `http://` or `https://` URL), a
**Code** (301, 302, 307 or 308) and **Keep the path and query**.

A path rule saved with plain upstreams (`upstreams` and `standby` in the
[site spec](/docs/reference/cli/sites-certificates/#site-spec), for example
from the CLI) opens with each upstream as an **Address** target, and saving
the endpoint keeps them.

### Publish object storage

Object storage such as MinIO signs each request, so Nginx must not change it.
Select the **Object storage (S3)** preset under **Routing** in the full editor.
It changes the default route, and lists what it changed:

- **Read the whole request first** and **Buffering** off, and longer read and send
  timeouts, for large files;
- a larger **Max request body**;
- **Drop unusual request headers** off (`ignore_invalid_headers`), because Nginx
  otherwise drops header names with characters such as a dot.

**Preserve Host** must stay on: the signature covers the name.

### Serve static files

A **Static** rule serves files from a **Directory** with an **Index file**
(`index.html` by default). **SPA fallback** serves the index file for
unknown paths, for single-page apps.

Nginx reads the directory as root, so Forge checks it when you save:

- the directory must be inside an approved file root on every edge: a
  service folder or an approved directory, never the whole node or a
  container. Approve the folder under **Files** on each edge first;
- you need `file.read` on every edge.

Commands that serve a static directory without these checks (for example a
raw `POST /api/v1/servers/{id}/commands`) need `server.command` instead.

### Cache and compress

**Cache** keeps upstream responses on each edge in
`/var/cache/nginx/forge/<name>`:

| Field | Default | Notes |
| --- | --- | --- |
| **Cache key** | `$scheme$request_method$host$request_uri` | Nginx variables only |
| **File extensions** | empty | `css`, `js`, … without the dot. Empty caches every response the upstream allows |
| **Keep for (minutes)** | 60 | 1–525600 |
| **Max size (MiB per edge)** | 1024 | 1–1048576 |
| Ignore upstream cache headers | off | Ignores `Cache-Control`, `Expires` and `Set-Cookie` |

**Clear cache**, in the section or the row's **⋯** menu, empties the cache on every
edge. It needs `proxy.manage` (MFA) on each edge and is audited as
`site.cache_clear`.

**Compression** turns on gzip with a **Level (1-9)** (5 by default) and
**MIME types** (CSS, plain text, JavaScript, JSON and SVG by default; at
most 50). `text/html` is always compressed.

### Control access

| Setting | Effect |
| --- | --- |
| **Deny** | Addresses or CIDRs refused first, such as `192.0.2.0/24` |
| **Allow only** | When not empty, only these addresses or CIDRs are served. The word `private` stands for every private address (see [Serve an endpoint only inside your network](#serve-an-endpoint-only-inside-your-network)) |
| **Basic authentication** | A **Realm** and 1–100 users with passwords |
| **Rate limit (req/s per IP)** | `0` is off |
| **Burst** | Extra requests queued above the rate. `0` means twice the rate |
| **Max request body (MB)** | 25 by default, 1–10240 |
| **Hotlink protection** | The listed **Extensions** load only from the endpoint's own domains and **Also allowed referers** |

Allow and deny hold at most 500 entries together. They come before your custom
configuration, and the first match decides. When **Allow only** is set, an
`allow` at the top level of the custom configuration can therefore never let
anybody in: Forge refuses to save it and names the line. Add the address to
**Allow only** instead.

Forge hashes basic-auth passwords (SHA-512 crypt) when you save and never
shows or returns them. To keep a user's password, leave its field empty. On
each edge the users go to `/etc/nginx/forge/htpasswd/<name>`, mode `0640`,
readable by Nginx's group.

### Serve an endpoint only inside your network

Use an internal endpoint for an API that only your other services call. They
get one stable name, and releases with two copies side by side work as they do
for a public endpoint.

Three things make an endpoint internal:

- **Edge.** Any node with Nginx works. It needs no public address.
- **Name.** The domain must resolve to the edge's private address for the
  callers. Use one of these:
  - the edge node's [local name](/docs/concepts/local-names/), such as
    `<node-name>.<cluster>.local`, which every node and Forge container
    already resolves;
  - a record in a private DNS zone, such as
    [one you run with PowerDNS](/docs/guides/sites-and-dns/);
  - a host entry on the calling service: `--add-host <domain>:192.0.2.10`, or
    `extra_hosts` in its YAML.
- **Allow only `private`.** Nginx listens on every address of the edge, so a
  private name alone protects nothing: anyone who reaches the port can send
  the name. With `private` in **Allow only**, Nginx answers everyone else with
  `403`.

This example publishes the service `billing` as `billing.internal.example.com`
on one edge:

1. Write the endpoint to `billing.json`:

   ```json
   {
     "name": "billing",
     "domains": ["billing.internal.example.com"],
     "placement": { "kind": "nodes", "server_ids": ["<edge-node-id>"] },
     "targets": [{ "kind": "app", "service_id": "<service-id>", "port": 8080 }],
     "tls": "off",
     "access": { "allow": ["private"] }
   }
   ```

2. Create and apply it:

   ```sh
   forge sites create --file billing.json
   forge sites apply billing
   ```

3. Point the name at the edge's private address, here `192.0.2.10`, in your
   private DNS.

4. Check it from another node, then from outside your network:

   ```sh
   curl -i http://billing.internal.example.com/
   curl -i -H 'Host: billing.internal.example.com' http://<edge-public-address>/
   ```

   The first command returns the service's response. The second returns `403`,
   or does not connect when the edge has no public address.

When you save, Forge replaces `private` with these ranges, which you then see
in the list: `127.0.0.0/8`, `10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`,
`100.64.0.0/10`, `::1` and `fc00::/7`. They include the cluster network. Add
the address of any caller outside them, such as a node that reaches the edge
from its public address. To admit less, list your own ranges instead of
`private`.

For HTTPS, upload a certificate for the name from an authority the callers
trust. Let's Encrypt over HTTP cannot check a name it cannot reach. With `tls`
off, requests cross your network unencrypted, except between nodes of one
cluster network that use its addresses.

The allow list protects the endpoint, and only that:

- **The service's own ports stay open.** Clients that reach the node can
  connect to the service's published port, and to 20000–29999 during and after
  a rollout with two copies, without passing the edge. Allow those ports only
  from the edges in your firewall. Docker opens published ports ahead of
  `ufw` rules, so use your provider's firewall or Docker's `DOCKER-USER` chain.
- **A proxy in front hides the client.** Behind a load balancer, tunnel or NAT
  with a private address, every client looks private. Set the edge group's
  trusted proxies so Nginx sees the real client, or don't publish the edge
  through it.
- **`100.64.0.0/10` is shared.** Some providers and overlay VPNs use it. List
  your own ranges when you don't control everything in it.
- **Redirects and certificate checks still answer.** Redirects and
  `/.well-known/acme-challenge/` are answered for every client.
- **Custom configuration can open it.** An `allow` inside a custom `location`
  replaces the list for that path.
- **It does not identify the caller.** Every machine in the ranges is let in.
  Add basic authentication, or check a token in the service.

### Send security headers

**Security headers**, under **Access**, adds these to every answer. A header you set replaces the
one your service sends, so the browser never gets two.

| Setting | Header |
| --- | --- |
| **Do not guess file types** | `X-Content-Type-Options: nosniff` |
| **Show in a frame** | `X-Frame-Options`: `DENY` or `SAMEORIGIN` |
| **Referrer** | `Referrer-Policy`: `no-referrer`, `same-origin`, `strict-origin` or `strict-origin-when-cross-origin` |
| **Content security policy** | `Content-Security-Policy`, one line of at most 4096 characters, without `"`, `\` and `$` |

An `add_header` inside a `location` of your custom configuration replaces all
of them for that path: that is how Nginx works.

### Show a page when the service does not answer

In the **Maintenance** section, turn on **Also show a page when the app does not
answer** to replace Nginx's own error page (`502`, `503` and `504` from Nginx).
Give it a title and a message, or your own HTML of at most 64 KiB. Error pages your service sends itself are not
touched. With this page, a client over its rate limit gets `429` instead of
`503`.

**Maintenance mode** shows the same page, with `503`, for every request, until
you turn it off and apply again. Certificates still renew. Health checks and
monitors of the endpoint fail meanwhile, so
[silence](/docs/guides/silence-alarms/) their alerts first.

### Redirect domains and paths

Each redirect has a **From**, a **To** URL, a **Code** (301 by default; 302,
307 or 308) and whether to keep the path. **From** is either one of the
endpoint's domains (not a wildcard), which sends every request on that
domain elsewhere, or a path such as `/old-path`, which keeps the query
string. A path cannot be both a redirect and an exact rule. An endpoint has
at most 100 redirects.

To redirect `www.example.com` to `example.com`, add both to **Domains**, then
add a redirect from `www.example.com` to `https://example.com`.

## Custom configuration

The **Config file** section shows two files:

- **Main configuration** is read-only. Forge generates it from the editor and
  rewrites it on every apply, so edits on the edge do not last.
- **Custom configuration** is yours. Its directives are included inside the
  endpoint's `server` blocks, after Forge's own.

Use the editor sections for what they cover (basic auth, redirects, cache,
static files). Use the custom file for the rest, such as extra headers or a
`location` the rules cannot express.

Nginx runs the custom file as root, so Forge guards it:

- **Allowlist.** Saving checks every directive against a fixed list and
  shows the first refused line. Directives that take a file path (`root`,
  `alias`, `include`, `access_log`, `error_log`, `log_format`,
  `*_temp_path`, certificate and key files, `auth_basic_user_file`), that
  change the Nginx process (`user`, `env`, `worker_*`, `pid`) or that load
  code (`load_module`, Lua, Perl, njs) are refused, and so is any Unix
  socket (`unix:`). Inside `map`, `geo` and `split_clients` the entries are
  data; only `include` is refused there.
- **Tested and rolled back.** Each apply runs `nginx -t` on every edge. If
  it fails, the previous files are put back.
- **Permission.** Saving or applying a non-empty custom file needs
  `server.command` (MFA) on every edge.
- **Audit.** Every save is audited as `site.update` with the custom file, so
  the audit log keeps each version.

The allowed directives are:

- blocks: `location`, `if`, `limit_except`, `upstream`, `server`, `map`, `geo`, `split_clients`;
- flow and headers: `return`, `rewrite`, `set`, `error_page`, `add_header`, `expires`, `default_type`, `internal`;
- proxying: `proxy_pass`, `proxy_set_header`, `proxy_hide_header`, `proxy_redirect`, `proxy_cookie_*`, `proxy_buffering`, `proxy_*_timeout`, `proxy_next_upstream*`, `grpc_pass`, `grpc_set_header`;
- clients and limits: `client_*` sizes and timeouts, `limit_req`, `limit_conn`, `limit_rate`, `allow`, `deny`, `satisfy`, `auth_request`, `real_ip_*`;
- content: `gzip*`, `sub_filter*`, `mirror`, `ssl_protocols`, `ssl_ciphers`, `ssl_session_*`, `resolver`;
- cache and auth directives that take no file path: `proxy_cache`, `proxy_cache_key`, `proxy_cache_valid` and the other `proxy_cache_*` settings, `proxy_no_cache`, `auth_basic`.

## Choose certificates

Pick the certificate source with **TLS** in the route drawer, or in the
full editor's **SSL** section:

- **Let's Encrypt:** enter a **Contact email**. Forge checks every edge every
  6 hours. When 5 days or fewer are left, or the certificate is missing, it
  renews on that edge, runs `nginx -t` and reloads. A failed renewal is
  retried every hour and shows as **renewal failing**. Certbot's own timer
  renews earlier (at 30 days), so Forge's check is a safety net.
  **Renew certificate now** forces a renewal; each renewal is audited as
  `site.certificate.renew`. With several edges, each edge gets its own
  certificate: an edge that does not hold a challenge asks the other edges.
  Wildcard domains are not supported with Let's Encrypt.
  When you add a domain to a route, the next apply asks for a certificate with
  every domain. If Let's Encrypt refuses, the domains that already work keep
  working. The apply warns, and the certificate shows as **incomplete** with
  the names it does not cover: HTTPS fails for these. Forge asks again every 6
  hours; **Renew certificate now** asks at once.
  If certbot on the edge already has a certificate made outside Forge for one
  of the route's domains, its own renewal can fail once the route is applied,
  because the route answers the challenges from `/var/www/forge-acme`. Applying
  the route then shows a warning that names the certificate. Reissue it with
  that folder as the webroot of those domains, or delete it when nothing uses
  it. If the certificate has the name of the route's first domain and also
  covers names the route does not have, Forge does not replace it: the apply
  warns, and a renewal fails with the names. Add these names to the route, or
  renew the certificate with certbot on the edge.
- **Upload** or **From certificate store:** for paid or company
  certificates. Forge checks that the key matches, the certificate has not
  expired and it covers every domain. The private key is encrypted at rest,
  never shown again and sent only to this endpoint's edges, which store it in
  `/etc/nginx/forge/tls` with mode `0600`. Uploaded certificates cannot renew
  themselves; the endpoint turns amber 14 days before expiry. A certificate
  in use cannot be deleted.

With a certificate, **Force HTTPS** (on by default) redirects HTTP to HTTPS
and **HSTS** (on by default) sends `Strict-Transport-Security`. When you turn
HSTS off, browsers that saw the header still insist on HTTPS for up to a year.
**Disable SSL** serves HTTP only after the next save and apply.

The **Certificates** tab on **Ingress** lists the Let's Encrypt
certificates, with **Renew now on every edge**, and the uploaded ones.
Select **Upload a certificate** there to add one; the route drawer then
offers it under **Uploaded certificate**.

To hear about a certificate before visitors do, select **Alert** on it. The
[certificate templates](/docs/reference/alert-rule-templates/#certificate-templates)
cover expiry, a refused renewal and missing names, for both kinds of
certificate.

## Read the logs

Each endpoint writes its own logs on each edge:

- `/var/log/nginx/forge/<name>.access.log`
- `/var/log/nginx/forge/<name>.error.log`

In the **Logs** section, pick the **Edge**, **Access log** or **Error log**
and the number of lines. Forge shows at most the last 1000 lines (512 KiB).
Reading needs `server.manage` on that edge, and only this endpoint's two log
files can be read.

On an edge with a cluster profile, the access log uses the profile's
**Access log** format (`combined`, `json` or `off`). Apply the endpoints
again after you change it.

### Keep tokens out of the access log

The access log holds each request's URL. Some apps must put a token in it: SignalR and WebSocket
clients send `?access_token=<jwt>`, presigned storage links carry
`X-Amz-Signature`, and OAuth callbacks carry `code`. A new endpoint masks
these values. An endpoint you made earlier keeps its setting; if its log holds
such a value, applying it shows a warning that names the keys, never the
values.

1. Open the endpoint and go to **Logs**.
2. Under **Query strings in the access log**, pick one:
   - **Full** (`full`): log the whole URL.
   - **Masked** (`masked`, the default for a new endpoint): replace the values of `access_token`, `token`,
     `code`, `sig`, `signature`, `X-Amz-Signature`, `X-Amz-Credential`,
     `X-Amz-Security-Token`, `password`, `key` and `id_token` with `***`.
     Keys match without regard to case; the first three occurrences of each key
     are masked; a fourth and later ones stay.
   - **Path only** (`off`): log the method, path and protocol, no query
     string.
3. With **Masked**, add your own keys under **More keys to mask (comma
   separated)**, up to 20, such as `session, api_key`.
4. Save and apply the endpoint. The change takes effect on the next apply.

Changing it needs `workspace.manage` and is audited as `site.update`. In a
site spec the fields are `access_log_query` and `access_log_mask_keys`; see
the [site spec](/docs/reference/cli/sites-certificates/#site-spec):

```json
{
  "name": "chat",
  "domains": ["chat.example.com"],
  "upstreams": ["192.0.2.21:8080"],
  "access_log_query": "masked",
  "access_log_mask_keys": ["session"]
}
```

A masked line looks like this:

```text
192.0.2.50 - - [29/Nov/2026:10:02:11 +0000] "GET /hub/negotiate?access_token=***&negotiateVersion=1 HTTP/1.1" 200 312 "-" "Mozilla/5.0"
```

:::caution
The `Referer` header is logged as the browser sent it and is not masked. A
page whose own URL holds a token leaks it through the next request's
`Referer`. Masking also stops after the first three occurrences of a key. Use
**Path only** when no query string may reach the log.
:::

On **Routes**, the label **full URLs in log** marks the endpoints whose log
keeps whole URLs.

The Forge traffic log (`/var/log/nginx/forge-traffic.log`) never holds the
URI, whatever you choose.

## Publish DNS records for a route

In **Placement**, under **DNS**, tick
**Publish DNS records with PowerDNS when applying** and pick the
**DNS node (PowerDNS installed)**, the **Zone** (with the trailing dot), the
**Edge addresses**, the **Mode** (round robin, or active/standby with the
first address only) and the **TTL (s)**. Forge writes the records on apply.

When the endpoint's cluster profile publishes DNS, the profile owns the
records of every endpoint on it. Manage zones and other records on the
[DNS page](/docs/guides/sites-and-dns/).

## Move a route

Change **Served by** in the full editor's **Placement** section, save and
apply. Forge does not take the configuration off the old edges: first
select **Remove from edges** in the row's **⋯** menu, then change the
placement and apply.

A route on single nodes that are members of a cluster also shows on that
cluster's **Upstreams** tab, with `"source": "edges"` in
`GET /api/v1/clusters/{id}/routing`.

## Which node address the edges use

For **Service** and **Node port** targets, Forge uses the node's
cluster-network (mesh) address only when the node's mesh is up and every
edge of the endpoint is up in the same cluster network. Otherwise it uses
the node's own address, the one the server sees it connect from (for the
control plane's own node, which connects over loopback, its first interface
address instead of `127.0.0.1`). One
upstream list serves every edge, so a single edge outside the network makes
Forge use the own addresses. This is the same rule as
[local names](/docs/concepts/local-names/).

:::caution
An edge outside the targets' cluster network reaches them over the plain LAN,
not the encrypted mesh. Anyone on that network can read or change the
traffic. Put the edge in the same cluster network, or use TLS to the backend.
:::

## Check routing and traffic

A cluster's **Upstreams** tab shows each route's domain, edges (with
Nginx state), target service and its internal name
(`api.payments.<cluster>.forge.internal`), and the node addresses Nginx
forwards to, with each placement's last state and role. Offline nodes and
stopped services are dimmed. An endpoint shows **degraded** when some
upstreams are down and **down** when none is up. These states come from the
agents, not health checks; Nginx may still try a dimmed upstream. To keep
requests away from replicas that fail their checks, see
[Take unhealthy replicas out](/docs/guides/services/#take-unhealthy-replicas-out).

Every edge also logs one short line per proxied request to
`/var/log/nginx/forge-traffic.log`. The agent sums the last minute, so
**Routes**, **Upstreams**, **Health** and the controllers rail show
throughput. `GET /api/v1/traffic?cluster_id=` returns the same figures.
Most systems let only `root` read Nginx's logs, so the agent's root helper reads
this one file and returns the sums, never a line of it. An edge that cannot
read it shows as **does not report its traffic** under **Requests / s**, with
the reason in its tooltip.

To check an endpoint before saving, send its body to
`POST /api/v1/sites/preview`. It returns the main configuration, the custom
file, the first refused custom line, the edges and the resolved upstreams.
See the [REST API reference](/docs/reference/rest-api/#ingress-sites-and-dns).

## Verify

- The route's rows on **Routes** show `applied`, and the full editor's
  **Placement → Apply status** shows every edge applied, with no error.
- `curl -I https://<domain>` returns your service's response with a valid
  certificate.
- **Logs → Access log** shows your request.
- On a cluster, **Health** shows every edge healthy and the DNS records.

## Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| **Apply to edges** is disabled: "No edges serve it yet" | The route has no placement, or its cluster profile has no edges | Pick edge nodes on **Settings** and apply, or choose a node or cluster in the full editor's **Placement** |
| **+ Route** is disabled | The selected cluster has no ingress yet | Set it up on **Settings** first |
| "Route saved. It has no edges yet, so nothing was applied" | The cluster profile has no edge nodes | Pick edge nodes on **Settings** and apply, then **Apply to edges** |
| **Delete** is disabled | The route is still applied on an edge | Select **Remove from edges** first |
| "this cluster has no ingress profile yet" on save | The cluster placement needs a profile | [Set up the edge group](#set-up-a-cluster-edge-group) first |
| Apply fails and the previous file is back | `nginx -t` rejected the configuration | Read the error, fix the custom configuration or tuning, apply again. **Nginx config** shows the generated file |
| A custom line is refused on save | The directive is not on the allowlist | Use an editor section or an allowed directive |
| `403` when saving a custom configuration | No `server.command` (MFA) on an edge | Verify with MFA, or ask an administrator |
| "static directory … is not inside an approved file root" | The directory is not approved on that edge | Approve the folder under **Files** on every edge |
| Apply fails with an unknown field error on an edge, or "uses options that need agent …" | The edge's agent is older than the server | Update the agent on that edge, then apply again |
| Certificate shows **incomplete** | Let's Encrypt refused a certificate with every domain, often because one does not point at the edge | Point that domain at the edges, then **Renew certificate now** |
| The edge closes the connection without an answer | No endpoint serves that name, or you asked by IP address | Use an endpoint's domain, or turn on **Answer unknown names**. See [What Nginx answers for other names](#what-nginx-answers-for-other-names) |
| An `allow` line in the custom configuration is refused: it can never have an effect | **Allow only** is checked first | Add the address to **Allow only** |
| Route shows **renewal failing** | Let's Encrypt cannot reach the challenge, or Certbot is missing | Point the domain at the edges, install **Certbot**, **Renew certificate now** |
| `403` on an internal endpoint from your own node | The node reaches the edge from an address outside **Allow only**, such as its public address | Read the client address in **Logs → Access log** and add it, or make the name resolve to the edge's private address |
| Apply fails with "another site on this node already answers unknown names" | The named file has a `default_server` | Turn off **Answer unknown names**, or remove `default_server` from that file |
| Endless redirects, or the wrong site, behind a **Service** target | The target uses a port the service does not publish, and something else on the node answers there | Use the published port. The editor shows it next to the target |
| `502` from the edge | The edge cannot reach the upstream | Check the cluster network and the service's port |
| **Logs** shows the file is missing | The route was not applied on that edge since its agent was updated | Apply the endpoint again |
| An edge is taken out of DNS | Three failed health checks in a row | Check the agent and Nginx on that edge |

## Next steps

- [Sites and DNS](/docs/guides/sites-and-dns/) for PowerDNS zones and records.
- [`forge sites`](/docs/reference/cli/sites-certificates/) and
  [`forge clusters ingress`](/docs/reference/cli/clusters/#forge-clusters-ingress-get)
  from the command line.
- [Publish Forge on a domain](/docs/guides/publish-forge-on-a-domain/).
- [App Store](/docs/guides/app-store/) for Nginx, Certbot and PowerDNS.
