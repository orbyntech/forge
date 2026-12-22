---
title: Sites and DNS
description: Manage PowerDNS zones and records from Forge, and publish an ingress endpoint's records when you apply it, from the console or the forge CLI.
sidebar:
  order: 8
---

This guide shows you how to manage PowerDNS zones and records from Forge,
and how an endpoint publishes its own records when you apply it. To publish
a domain through Nginx (endpoints, path rules, certificates, custom
configuration), see [Ingress](/docs/guides/ingress/).

Forge does not run its own public DNS server. It drives PowerDNS on one of
your Linux nodes: the PowerDNS API key stays on that node, and Forge sends
each change through the node's helper, checked and audited. Keeping the
records in Forge means an endpoint and its DNS change in the same step, so a
new domain does not point at the wrong edge.

## Before you begin

| Task | Cedar action | Resource | Roles |
| --- | --- | --- | --- |
| Read zones and records | `server.manage` | The PowerDNS node | **Platform admin**, **Admin**, **Operator** |
| Change zones and records | `proxy.manage` (MFA) | The PowerDNS node | **Platform admin**, **Admin**, **Operator** |

- Install **PowerDNS** on a Linux node from the
  [App Store](/docs/guides/app-store/). Windows nodes cannot host it.
- You control the domain at its registrar, so you can delegate it to the
  PowerDNS node.
- Every DNS change is audited as `dns.change`.
- For the CLI: `forge` is installed and signed in. Zones and records have no
  typed command; you reach them with
  [`forge api request`](/docs/reference/cli/api/#forge-api-request).
  Endpoint DNS uses [`forge sites`](/docs/reference/cli/sites-certificates/).

## Manage zones and records in the console

1. **Open DNS.** Go to **Traffic → DNS**. When no node runs PowerDNS, the
   page says **No DNS server yet** and offers **Install PowerDNS**.
2. **Create the zone.** Select **New zone**, enter the **Domain** and the
   **Name servers** (one per row; at least two are recommended), and
   create it. Forge creates the zone with an SOA and NS records, which
   every authoritative zone needs.
3. **Add records.** Pick the zone, select **Record**, set the **Name**,
   **Type** (A, AAAA, CNAME, TXT, MX, NS, SRV or CAA), values and **TTL**,
   then select **Add record**. A lower TTL makes changes reach resolvers
   faster; a higher one cuts queries.

   <!-- screenshot: the DNS page with a zone selected, its records listed and the Add record dialog open -->

4. **Delegate the zone.** At your registrar, point the zone's NS records at
   the PowerDNS node. Until you do, the rest of the world keeps asking the
   old name servers and never sees your records.

## Manage zones and records with the CLI

Each operation is a `POST` to `/api/v1/servers/<node-id>/dns` with an `op`
field. The CLI asks you to confirm any `POST`; pass `--yes` to skip it.

1. **Find the PowerDNS node's id.** The API path takes the id, not the name:

   ```sh
   DNS_NODE=$(forge -o json nodes get <dns-node-name> | jq -r .result.id)
   ```

2. **List the zones.**

   ```sh
   forge -o json api request POST "/api/v1/servers/$DNS_NODE/dns" \
     --body '{"op":"zones"}' --yes | jq '.result.result'
   ```

   ```json
   [
     { "kind": "Native", "name": "example.com.", "serial": 2026122201 }
   ]
   ```

   The answer is a node job: `.result.status` is `succeeded` or `failed`,
   and `.result.result` holds what PowerDNS returned.

3. **Create a zone.** Zone and name server names end with a dot:

   ```sh
   forge api request POST "/api/v1/servers/$DNS_NODE/dns" --yes \
     --body '{"op":"create_zone","zone":"example.com.","nameservers":["ns1.example.com.","ns2.example.com."]}'
   ```

4. **Set a record.** `set_records` replaces every value of that name and
   type, so list all the values you want to keep:

   ```sh
   forge api request POST "/api/v1/servers/$DNS_NODE/dns" --yes \
     --body '{"op":"set_records","zone":"example.com.","name":"www.example.com.","rtype":"A","ttl":300,"contents":["192.0.2.10","192.0.2.11"]}'
   ```

   The TTL is 30 to 604800 seconds, with 1 to 50 values.

5. **Read the zone back.**

   ```sh
   forge -o json api request POST "/api/v1/servers/$DNS_NODE/dns" \
     --body '{"op":"records","zone":"example.com."}' --yes | jq '.result.result.records'
   ```

   Each record has `name`, `type`, `ttl` and `contents`.

6. **Delete a record set** with
   `{"op":"delete_records","zone":"example.com.","name":"www.example.com.","rtype":"A"}`,
   or a whole zone with `{"op":"delete_zone","zone":"example.com."}`.

## Publish an endpoint's records

When an endpoint publishes its own records, applying the endpoint also sets
an A or AAAA record for each of its domains. The records then always match
the edges that serve the endpoint.

**In the console:**

1. Go to **Traffic → Ingress**, open the endpoint's editor and select
   **Placement**.
2. Under **DNS**, tick **Publish DNS records with PowerDNS when applying**
   and pick the **DNS node (PowerDNS installed)**, the **Zone** (with a
   trailing dot), the **Edge addresses** (public IPs, active first), the
   **Mode** and the **TTL (s)**:
   - **Round robin**: every edge address in the record set;
   - **Active/standby**: the first address only. Switch by reordering the
     addresses and applying again.

   <!-- screenshot: the endpoint editor's Placement section with the DNS block filled in (DNS node, zone, two edge addresses, mode) -->

3. Select **Save**, then **Apply**. **Save** stores the endpoint; **Apply**
   pushes it to the edges and then publishes the records.

**With the CLI:**

1. Export the site's spec, so you change only the `dns` part:

   ```sh
   forge sites get shop --spec > site.json
   ```

2. Add or edit the `dns` object in `site.json`:

   ```json
   "dns": {
     "server_id": "<dns-node-id>",
     "zone": "example.com.",
     "mode": "round_robin",
     "ttl": 300,
     "addresses": ["192.0.2.10", "192.0.2.11"]
   }
   ```

3. Save and apply:

   ```sh
   forge sites update shop --file site.json --yes
   forge -o json sites apply shop --yes | jq '.result.dns'
   ```

   ```json
   [
     { "name": "shop.example.com", "type": "A", "status": "succeeded", "error": null }
   ]
   ```

   `dns` is `null` when the site publishes no records. See
   [`forge sites apply`](/docs/reference/cli/sites-certificates/#forge-sites-apply).

When the endpoint is served by a cluster's edge group whose profile
publishes DNS, the profile owns the records for every endpoint and moves
them off failed edges. See [Ingress](/docs/guides/ingress/#set-up-a-cluster-edge-group).

## Verify

- `dig +short <domain> @<powerdns-node>` returns the edge addresses.
- `dig +short <domain>` from outside returns the same addresses once the
  registrar delegates to PowerDNS.
- **Observe → Audit log** shows a `dns.change` event for each change.

## Common mistakes

- **Leaving out the trailing dot.** Zones and record names in PowerDNS are
  fully qualified: `example.com.`, `www.example.com.`.
- **Expecting `set_records` to add one value.** It replaces the whole record
  set of that name and type.
- **Forgetting the registrar.** Records in PowerDNS do nothing for the world
  until the registrar delegates the zone to it.
- **Using private addresses in Edge addresses.** Publish the addresses that
  clients reach, not the nodes' internal ones.
- **Applying before DNS points at the edges with Let's Encrypt.** The
  certificate request fails until the domain resolves to the edges.

## Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| **DNS** shows **No DNS server yet** | No node has PowerDNS | Install **PowerDNS** from the App Store |
| "DNS zone must end with a dot" on save | The zone has no trailing dot | Write `example.com.` |
| "… is not inside zone …" on save or apply | A domain of the endpoint, or a record name, is outside the zone | Pick the matching zone, or split the endpoint |
| `.result.status` is `failed` on a `forge api request` | PowerDNS refused the change, or a name, type or TTL is invalid | Read `.result.error`; check the trailing dots, the record type and the TTL range |
| `forge api request` asks for confirmation on a read | Every `POST` asks | Pass `--yes` |
| Records exist but the world does not see them | The registrar does not delegate to the PowerDNS node | Set the zone's NS records at the registrar |
| Let's Encrypt fails on a new endpoint | The domain does not point at the edges yet | Publish DNS first, then apply again |
| `forge sites apply` exits with `10` (`site_failed`) | An edge failed to apply; the message names it | Fix the edge error in the message, then apply again |

## Next steps

- [Ingress](/docs/guides/ingress/)
- [App Store](/docs/guides/app-store/) for PowerDNS.
- [`forge sites`](/docs/reference/cli/sites-certificates/): every flag.
- [REST API](/docs/reference/rest-api/): the `/servers/{id}/dns` operations.
