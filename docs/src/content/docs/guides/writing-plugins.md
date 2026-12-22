---
title: Writing plugins
description: Build, sign, install, enable and invoke a WebAssembly component plugin with the forge CLI.
sidebar:
  order: 6
---

This guide shows you how to build a plugin, sign it, and install, enable and
invoke it. A plugin is a WebAssembly component that targets the
`forge:plugin/plugin` world, plus a `forge-plugin.toml` manifest and a
publisher signature. For how plugins are sandboxed, see
[Plugins](/docs/concepts/plugins/).

Plugins run in a separate `forge-plugin-runner` process with no files,
sockets or clocks. They reach Forge only through typed host functions, and
each call is checked against the permissions you approved and the rights of
the person who invokes the plugin. The signature proves who built the
plugin, so only code from publishers you trust can be installed.

## Before you begin

- Installing, enabling and disabling plugins is `plugin.manage`: only
  **Platform admin**, with an MFA-verified session.
- Invoking a plugin needs `plugin.invoke` on the scope (**Developer**,
  **Operator**, **Admin** or **Platform admin**).
- To build a Rust plugin you need the `wasm32-unknown-unknown` target and
  [`wasm-tools`](https://github.com/bytecodealliance/wasm-tools):

  ```sh
  rustup target add wasm32-unknown-unknown
  cargo install wasm-tools
  ```

- The control plane needs `forge-plugin-runner` (shipped in every release
  package).
- The `forge` CLI, signed in for the install steps. `keygen` and `sign` work
  offline.

## 1. Read the interface

The interface is the contract between your plugin and Forge. A plugin may
import only `host` and must export `run`:

```wit
package forge:plugin@0.1.0;

interface host {
  log: func(message: string);                    // permission host:log
  server-online: func(hostname: string) -> bool; // permission host:server-online
}

world plugin {
  import host;
  export run: func(input: u32) -> u32;
}
```

The source is `src/forge/crates/protocol/forge-sdk/wit/forge-plugin.wit`.

## 2. Build a Rust plugin

1. Create a library crate, copy `forge-plugin.wit` into it, and add
   `wit-bindgen`, which generates the Rust bindings from the WIT:

   ```sh
   cargo new --lib probe && cd probe
   cargo add wit-bindgen
   ```

2. In `Cargo.toml`, build a C-style dynamic library, the form a
   WebAssembly module needs:

   ```toml
   [lib]
   crate-type = ["cdylib"]
   ```

3. Write the plugin in `src/lib.rs`:

   ```rust
   wit_bindgen::generate!({ world: "plugin", path: "forge-plugin.wit" });

   struct Probe;

   impl Guest for Probe {
       fn run(_input: u32) -> u32 {
           forge::plugin::host::log("checking lab-a");
           forge::plugin::host::server_online("lab-a") as u32
       }
   }

   export!(Probe);
   ```

4. Build the module and wrap it as a component:

   ```sh
   cargo build --release --target wasm32-unknown-unknown
   wasm-tools component new target/wasm32-unknown-unknown/release/probe.wasm -o probe.component.wasm
   ```

Do not target WASI: the runner provides no WASI imports, and a component that
imports them fails to instantiate.

The repository's sample, `src/forge/plugins/uptime-probe`, is written in the
component text format (`.wat`) so it builds without a wasm toolchain. The
CLI accepts a `.wat` artifact too.

## 3. Write the manifest

Save this as `forge-plugin.toml`. The `id` must be `<publisher>.<name>` in
lower case, and must start with its `publisher`:

```toml
[plugin]
id = "acme.uptime-probe"
name = "Uptime probe"
version = "0.1.0"
publisher = "acme"
forge_api = ">=0.1.0, <0.2.0"

[permissions]
requested = ["host:log", "host:server-online"]

[budgets]
fuel = 5000000
memory_mb = 4
timeout_ms = 1000
```

`forge_api` is matched against the plugin interface version (`0.1.0`), not
the Forge release. `requested` lists every host function the plugin may
call; an administrator approves some or all of them at install. The budgets
cap each call, so a runaway plugin is stopped instead of slowing Forge. See
the [manifest reference](/docs/reference/plugin-manifest/).

## 4. Sign the plugin

The signature is Ed25519 over `"forge-plugin-v1\n" || sha256(manifest) || sha256(artifact)`.

1. **Create a publisher key**, once per publisher. The file is your private
   key; `keygen` refuses to overwrite an existing one:

   ```sh
   forge plugins keygen ./acme-publisher.key
   ```

   ```text
   key_file    ./acme-publisher.key
   public_key  <base64url-public-key>
   ```

2. **Give the public key to a platform administrator.** They trust the
   publisher in `forge.toml` and restart Forge:

   ```toml
   [[trusted_publishers]]
   publisher = "acme"
   public_key = "<base64url-public-key>"
   ```

3. **Sign the exact files you will upload.** Any change to either file
   afterwards makes the install fail:

   ```sh
   SIG=$(forge plugins sign --key ./acme-publisher.key \
     --manifest forge-plugin.toml --artifact probe.component.wasm)
   echo "$SIG"
   ```

   ```text
   <base64url-signature>
   ```

To sign from Rust instead, use `forge_sdk::signing::PublisherKey`
(`generate`, `sign`, `public_key_b64`).

:::caution
Keep the key file out of version control and off shared machines. Anyone
with it can sign plugins that every Forge trusting `acme` will install.
:::

## 5. Install, enable and invoke

1. **Install the plugin.** Approve only the permissions the plugin needs.
   Each `--approve` must be one of the manifest's `requested` permissions;
   a permission you leave out stays denied:

   ```sh
   forge plugins install --manifest forge-plugin.toml --artifact probe.component.wasm \
     --signature "$SIG" --approve host:log --approve host:server-online
   ```

   ```text
   approved_permissions  host:log, host:server-online
   artifact_sha256       <sha256-hex>
   fault_count           0
   installed_at          2026-12-22 11:05:13 UTC
   pinned                no
   plugin_id             acme.uptime-probe
   publisher             acme
   state                 installed
   updated_at            2026-12-22 11:05:13 UTC
   version               0.1.0
   ```

   A new plugin starts `installed`, not running, so you can check it first.

2. **Enable it.**

   ```sh
   forge plugins enable acme.uptime-probe
   ```

   The CLI prints the plugin again, with `state  enabled`.

3. **Invoke it.** There is no typed command; use
   [`forge api request`](/docs/reference/cli/api/#forge-api-request). The
   scope decides whose rights the host calls are checked against; without
   one it is the platform:

   ```sh
   forge -o json api request POST /api/v1/plugins/acme.uptime-probe/invoke \
     --body '{"scope": "workspace:<workspace-id>", "input": 0}' --yes | jq .result
   ```

   ```json
   { "fuel_used": 1234, "output": 1 }
   ```

   `output` is what `run` returned (`1`: `lab-a` is online). `fuel_used`
   shows how much of the `fuel` budget the call took.

4. **Upgrade later.** Raise `version` in the manifest, sign again and run
   `forge plugins install --upgrade` with the same flags. The publisher must
   be the same and the plugin must not be pinned.

**In the console**, **Admin → Plugins** lists installed plugins with their
version, state, permissions and fault count, and offers **Enable**,
**Disable** and a pin button (**Pin this version**). A quarantined plugin shows **Release**
instead of **Enable**. Installing needs the CLI or the API.

<!-- screenshot: the Plugins page with one enabled plugin showing its version, state, permissions and faults -->

## Verify

- **Admin → Plugins** lists the plugin as `enabled`.
- `forge -o json plugins list | jq -r '.result[] | "\(.plugin_id) \(.state)"'`
  prints `acme.uptime-probe enabled`.
- The invoke call returns an `output` and `fuel_used`.
- **Observe → Audit log** shows the install and enable.

## Common mistakes

- **Building for `wasm32-wasip1` or another WASI target.** The component
  imports WASI and fails to instantiate. Use `wasm32-unknown-unknown`.
- **Uploading the core module instead of the component.** Run
  `wasm-tools component new` and upload its output.
- **Changing the manifest after signing.** Even a comment changes the hash;
  sign again.
- **An id that does not start with the publisher.** `acme.probe` with
  `publisher = "acme"` is valid; `probe` or `other.probe` is not.
- **Forgetting `--approve`.** The plugin installs, but every host call it
  makes is refused.
- **Not restarting Forge after adding a trusted publisher.** It reads
  `trusted_publishers` at start-up.

## Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| Install fails with a signature error | The publisher is not in `trusted_publishers`, or the manifest or artifact changed after signing | Add the publisher's key and restart; sign the exact bytes you upload |
| `forge plugins sign` exits with `1` | The key file is not a publisher key, a file cannot be read, or the manifest does not parse | Check the paths; fix the manifest against the [manifest reference](/docs/reference/plugin-manifest/) |
| `forge plugins keygen` exits with `7` | The key file exists | Use the existing key, or choose another path |
| Install fails with ``id `…` must start with its publisher`` | The `id` and `publisher` do not match | Make the id `<publisher>.<name>` |
| Install fails with ``unknown permission `…` `` | `requested` names a permission with no host function | Use `host:log` or `host:server-online` |
| Install exits with `5` | Installing needs an MFA-verified session | Enter your code when asked, or run `forge auth step-up` |
| The component fails to instantiate | It imports WASI | Build for `wasm32-unknown-unknown` without WASI |
| A host call returns `false` or is refused | The permission was not approved, or the invoking user cannot `view` that server | Approve the permission; check the user's roles |
| The plugin is quarantined | It exceeded a budget, faulted too often, or its artifact on disk no longer matches the installed digest | Fix the plugin or raise `[budgets]`, upgrade it, then select **Release** or run `forge plugins enable` |

## Next steps

- [Plugin manifest reference](/docs/reference/plugin-manifest/)
- [`forge plugins`](/docs/reference/cli/plugins/): every command and flag.
- [Plugins concept](/docs/concepts/plugins/)
- [REST API](/docs/reference/rest-api/) for `/plugins` endpoints.
