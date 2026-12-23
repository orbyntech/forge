/* Page renderers. Each HTML file sets <body data-page="…">; this file draws it. */
(() => {
  const D = window.DB;
  const U = window.UI;
  const { ic, esc, qs, ago, mb, badge, kind, KIND, modeBadge, tile, bar, spark, series, chart, card, kpi, empty, hint, info, table, tabs, drawer, toast, shell, phead, byId, envOf, projOf, envPath } = U;

  const nodeOf = (id) => byId("nodes", id);
  const clusterOf = (id) => byId("clusters", id);
  const groupOf = (id) => byId("groups", id);
  const svcOf = (id) => byId("services", id);
  const svcsIn = (eid) => D.services.filter((s) => s.env === eid);
  const envsIn = (pid) => D.envs.filter((e) => e.project === pid);
  const nodesIn = (gid) => D.nodes.filter((n) => n.group === gid);
  const groupsIn = (cid) => D.groups.filter((g) => g.cluster === cid);
  const svcHref = (s) => `service.html?id=${s.id}`;
  const statusOrder = { failed: 0, degraded: 1, deploying: 2, running: 3, stopped: 4 };
  const osIcon = (n) => ic(n.osk === "windows" ? "win" : "linux");
  const envName = (e) => `${esc(e.name)}${e.protected ? ` ${ic("lock", "faint")}` : ""}`;
  const projOfSvc = (s) => projOf(envOf(s.env).project);
  const clusterOfSvc = (s) => clusterOf(envOf(s.env).cluster);
  const grpChip = (gid) => { const g = groupOf(gid); return g ? `<span class="netchip" style="--c:${g.color}">${esc(g.name)}</span>` : ""; };
  const netOf = (id) => D.hostnets.find((n) => n.id === id);
  const netChip = (id) => { const n = netOf(id); return `<span class="netchip" style="--c:${n.color}">${esc(n.name)}</span>`; };
  const scheduler = (c) => (c.mode === "swarm" ? "Docker Swarm scheduler" : "Forge scheduler");
  const nodeLink = (id) => `<a class="badge b-line" href="node.html?id=${id}">${esc(nodeOf(id).name)}</a>`;
  const placeText = (s) => (s.placement.target === "group" ? `${grpChip(s.placement.group)} <span class="muted sm">× ${s.placement.replicas}</span>` : [...new Set(s.nodes)].map(nodeLink).join(" "));

  const TIP = {
    mode: ["Native vs Swarm", "<p><b>Native</b>: Forge runs each service on the nodes it picks, through the agent (<code>docker run</code>, systemd or the Windows service manager). The Forge scheduler gives you replicas, node groups, spread, rolling updates and failover, with no Swarm needed.</p><p><b>Swarm</b>: Forge sets up Docker Swarm and runs <code>docker service</code> commands, so Docker schedules the replicas. Linux and Docker only.</p><p>A native cluster can be migrated to Swarm later. Swarm cannot be migrated back to native.</p>"],
    groups: ["Node groups", "<p>A node group is a named set of nodes in a cluster, for example <b>app</b> and <b>data</b>.</p><ul><li><b>Containers and stacks</b> are placed on a group. The scheduler picks the nodes inside it.</li><li><b>Linux daemons and Windows services</b> are placed on specific nodes.</li></ul><p>Group labels become placement constraints automatically.</p>"],
    placement: ["Placement & scaling", "<p>Replicas are spread across the nodes in the target group. <b>Spread</b> keeps replicas apart (per node or per zone label). <b>Max per node</b> caps how many land on one node.</p><p>Updates roll one batch at a time. With <b>start-first</b>, the new replica must be healthy before the old one stops.</p>"],
    hier: ["Projects, environments, services", "<p>A <b>project</b> is your application (for example WorkPilot). It has <b>environments</b> (production, staging), and each environment targets one cluster. An environment holds <b>services</b>: containers, compose stacks, Linux daemons or Windows services.</p>"],
    nets: ["Node networks", "<p>Agents report every interface and its network. Forge probes each pair of nodes on each shared network every minute (ICMP + the mesh port) and shows latency and loss.</p><p><b>forge-mesh</b> is the encrypted WireGuard network Forge runs between nodes; service traffic between nodes uses it when no faster private network is shared.</p>"],
    dockernets: ["Docker networks", "<p>Each environment gets its own network: a Swarm overlay on Swarm clusters, or a bridge on each node plus routes over forge-mesh on native clusters. Services in the same environment reach each other by service name.</p>"],
    yaml: ["Config as code", "<p>Everything you set in the UI is also a <code>forge.yml</code>. Edit either one; the other stays in sync. Apply shows a diff and runs as a job.</p>"],
    migrate: ["Migrating a cluster", "<p>Native → Swarm: Forge initialises Swarm on the managers, joins the rest, then re-creates each environment's containers as Swarm services one at a time, keeping volumes on the same nodes.</p><p>Daemons and Windows services stay native-scheduled. Swarm → native is not supported.</p>"],
  };

  /* ---------- Shared service list: nested Project › Environment ---------- */
  const svcCols = (opts = {}) => [
    { h: "Service", r: (s) => `<div class="row">${tile(s.name[0].toUpperCase(), projOfSvc(s).color)}<div style="min-width:0"><a class="nm" href="${svcHref(s)}">${esc(s.name)}</a><div class="xs faint mono trunc" style="max-width:260px">${esc(s.image)}</div></div></div>`, sort: (s) => s.name },
    ...(opts.env ? [{ h: "Project / env", r: (s) => `<a href="environment.html?id=${s.env}" class="muted">${esc(envPath(s.env))}</a>`, sort: (s) => envPath(s.env) }] : []),
    { h: "Type", r: (s) => kind(s.kind), sort: (s) => s.kind },
    { h: "Status", r: (s) => badge(s.status), sort: (s) => statusOrder[s.status] },
    { h: "Replicas", r: (s) => `<b style="${s.replicas[0] < s.replicas[1] ? "color:var(--warn)" : ""}">${s.replicas[0]}</b><span class="faint">/${s.replicas[1]}</span>`, sort: (s) => s.replicas[1] },
    { h: "Placement", r: placeText },
    { h: "CPU / Mem", r: (s) => `<span class="sm">${s.cpu}% · ${mb(s.mem)}</span>`, sort: (s) => s.cpu },
    { h: "Deployed", r: (s) => `<span class="muted sm">${ago(s.deployed)}</span>`, sort: (s) => -s.deployed, hide: opts.compact },
    { h: "", w: "40px", r: (s) => `<a class="btn sm ghost" href="${svcHref(s)}" aria-label="Open">${ic("right")}</a>` },
  ];
  const svcTable = (el, rows, opts = {}) => table(el, {
    rows, cols: svcCols(opts), noun: "services", placeholder: "Search services, images, domains…",
    text: (s) => `${s.name} ${s.image} ${envPath(s.env)} ${s.domain || ""}`,
    quick: { get: (s) => s.status },
    facets: [{ label: "Type", get: (s) => KIND[s.kind].label }, { label: "Project", get: (s) => projOfSvc(s).name }, { label: "Environment", get: (s) => envOf(s.env).name }, { label: "Node group", get: (s) => (s.group ? groupOf(s.group).name : "— node-placed") }, { label: "Cluster", get: (s) => clusterOfSvc(s).name }],
    groupBy: opts.flat ? null : opts.byEnv ? [{ label: "Environment", get: (s) => envPath(s.env), render: (k, m) => `${ic("layers")}<span>${esc(k.split(" / ")[1])}</span>`, aside: (k, m) => `${modeBadge(clusterOfSvc(m[0]).mode)}<span class="xs faint">${clusterOfSvc(m[0]).name}</span>` }]
      : [{ label: "Project", get: (s) => projOfSvc(s).name, render: (k, m) => `${tile(k[0], projOfSvc(m[0]).color)}<span>${esc(k)}</span>`, aside: (k, m) => { const bad = m.filter((s) => ["failed", "degraded"].includes(s.status)).length; return bad ? badge("failed", `${bad} need attention`) : badge("healthy", "all healthy"); } },
        { label: "Environment", get: (s) => envOf(s.env).name, render: (k, m) => `${ic("layers")}<span>${esc(k)}</span>${envOf(m[0].env).protected ? ic("lock", "faint") : ""}`, aside: (k, m) => `${modeBadge(clusterOfSvc(m[0]).mode)}<span class="xs faint">${clusterOfSvc(m[0]).name}</span>` }],
    sort: 2, onRow: (s) => (location.href = svcHref(s)), actions: opts.actions ?? `<a class="btn pri sm" href="new-service.html">${ic("plus")}<span class="hide-phone">New service</span></a>`,
  });

  const svcCard = (s) => `<a class="card click svc" href="${svcHref(s)}" style="text-decoration:none">
    <div class="top2">${tile(s.name[0].toUpperCase(), projOfSvc(s).color)}<div class="grow"><b>${esc(s.name)}</b><div class="xs faint mono trunc">${esc(s.image)}</div></div>${badge(s.status)}</div>
    <div class="row wrap">${kind(s.kind)}${s.domain ? `<span class="badge b-line">${ic("globe")}${esc(s.domain)}</span>` : ""}</div>
    <div class="meta"><span>${ic("layers")}${s.replicas[0]}/${s.replicas[1]}</span><span>${s.placement.target === "group" ? `${ic("tag")}${esc(groupOf(s.placement.group)?.name || "")}` : `${ic("server")}${[...new Set(s.nodes)].map((n) => nodeOf(n).name).join(", ")}`}</span><span>${ic("clock")}${ago(s.deployed)}</span></div>
    ${spark(series(24, s.cpu || 1, Math.max(6, s.cpu / 2), s.id.length + s.cpu), s.status === "failed" ? "var(--bad)" : "var(--accent)", 260, 28)}
  </a>`;

  /* What needs attention, with the fix next to each item */
  const attention = (filter) => {
    const out = [];
    D.services.filter(filter || (() => true)).forEach((s) => {
      if (s.status === "failed") out.push({ tone: "bad", icon: "alert", text: `<b>${esc(s.name)}</b> in ${esc(envPath(s.env))} failed to start: port 443 already in use.`, act: `<a class="btn sm" href="${svcHref(s)}#logs">Logs</a><a class="btn sm pri" href="${svcHref(s)}#deployments">Roll back</a>` });
      if (s.replicas[0] < s.replicas[1]) out.push({ tone: "warn", icon: "scale", text: `<b>${esc(s.name)}</b> runs ${s.replicas[0]} of ${s.replicas[1]} replicas. Group <b>${esc(groupOf(s.group)?.name)}</b> has no free CPU on lab-d.`, act: `<a class="btn sm" href="${svcHref(s)}#placement">Placement</a><button class="btn sm pri" data-toast="Rebalance job queued">Rebalance</button>` });
    });
    if (!filter) {
      D.nodes.filter((n) => n.disk > 80).forEach((n) => out.push({ tone: "warn", icon: "hdd", text: `Disk ${n.disk}% on <b>${n.name}</b>. Unused images and one orphan volume could free 10 GB.`, act: `<a class="btn sm" href="docker.html#images">Review</a><button class="btn sm pri" data-toast="Prune job queued on ${n.name}">Prune</button>` }));
      out.push({ tone: "bad", icon: "net", text: `<b>lab-d</b> cannot reach <b>lab-e</b> on forge-mesh (UDP 51820 blocked).`, act: `<a class="btn sm" href="networks.html">Network map</a>` });
      D.nodes.filter((n) => n.status === "offline").forEach((n) => out.push({ tone: "", icon: "server", text: `<b>${n.name}</b> has not reported for 26h.`, act: `<a class="btn sm" href="node.html?id=${n.id}">Open node</a>` }));
    }
    return out;
  };
  const attentionCard = (items) => card(`Needs attention <span class="badge ${items.length ? "b-warn" : "b-ok"}">${items.length}</span>`, items.length ? `<div class="col" style="gap:8px">${items.map((a) => `<div class="hint ${a.tone}">${ic(a.icon)}<div class="grow" style="flex-basis:220px">${a.text}</div><div class="row">${a.act}</div></div>`).join("")}</div>` : hint("Everything is healthy.", "", "check"), { icon: "sparkles" });
  const deployRows = (list) => list.map((d) => { const s = svcOf(d.svc); return `<div class="ev2 ${d.status === "success" ? "ok" : d.status === "failed" ? "bad" : d.status === "rolled_back" ? "warn" : ""}"><div class="row wrap"><a href="${svcHref(s)}"><b>${esc(s.name)}</b></a><span class="faint sm">${esc(envPath(s.env))}</span><span class="grow"></span>${badge(d.status)}</div><div class="sm muted">${esc(d.msg)} · <span class="mono">${esc(d.ref)}</span> · ${d.trigger} by ${d.by} · ${ago(d.at)}</div></div>`; }).join("");

  const varRows = (rows) => rows.map(([k, v, sec, from]) => `<div class="kv"><input class="input mono" value="${esc(k)}" aria-label="Key"><input class="input mono" type="${sec ? "password" : "text"}" value="${esc(v)}" aria-label="Value"><div class="row">${sec ? `<button class="btn sm ghost" aria-label="Reveal">${ic("eye")}</button>` : ""}${from ? `<span class="badge xs">${from}</span>` : `<button class="btn sm ghost" aria-label="Remove">${ic("trash")}</button>`}</div></div>`).join("");

  /* ---------- forge.yml generators ---------- */
  const svcYaml = (s, ind = "") => {
    const p = s.placement;
    return `${ind}${s.name}:
${ind}  type: ${s.kind}
${ind}  ${s.kind === "container" ? "image" : s.kind === "stack" ? "compose" : s.kind === "daemon" ? "install" : "artifact"}: ${s.image}
${s.port ? `${ind}  port: ${s.port}\n` : ""}${s.domain ? `${ind}  domains: [${s.domain}]\n` : ""}${s.oneshot ? `${ind}  run: once        # runs before each deploy\n` : ""}${ind}  placement:
${p.target === "group" ? `${ind}    group: ${groupOf(p.group)?.name}\n${ind}    replicas: ${p.replicas}\n${ind}    spread: ${p.spread}\n${ind}    max_per_node: ${p.maxPerNode}\n${p.constraints.length ? `${ind}    constraints: [${p.constraints.map((c) => `"${c}"`).join(", ")}]\n` : ""}` : `${ind}    nodes: [${[...new Set(p.nodes)].map((n) => nodeOf(n).name).join(", ")}]\n`}${ind}  update: { parallel: ${p.update.parallel}, order: ${p.update.order}, on_failure: ${p.update.failure} }
${s.volume ? `${ind}  volumes: ["${s.volume}:/data"]\n` : ""}${s.user ? `${ind}  run_as: ${s.user}\n` : ""}`;
  };
  const projectYaml = (pr) => `# forge.yml: ${pr.name}
project: ${pr.name.toLowerCase().replace(/\s+/g, "-")}
description: ${pr.desc}
variables:
  LOG_LEVEL: info
  TZ: UTC
environments:
${envsIn(pr.id).map((e) => `  ${e.name}:
    cluster: ${clusterOf(e.cluster).name}
    protected: ${!!e.protected}
    services:
${svcsIn(e.id).map((s) => svcYaml(s, "      ")).join("")}`).join("")}`;

  /* ---------- KPI illustrations ---------- */
  const V = U.viz;
  const projectKpis = (es, ss) => {
    const reps = [];
    ss.forEach((s) => { for (let i = 0; i < s.replicas[1]; i++) reps.push(i < s.replicas[0] ? (s.kind === "container" || s.kind === "stack" ? "acc" : "teal") : "warn"); });
    const running = ss.filter((s) => s.status === "running").length;
    const cpu = Math.max(1, Math.round(ss.reduce((a, s) => a + s.cpu, 0) / (ss.length || 1)));
    const nReps = reps.filter((r) => r !== "warn").length;
    const repSeries = Array.from({ length: 24 }, (_, i) => (i < 8 ? nReps - 2 : i < 14 ? nReps + 2 : i < 19 ? nReps : nReps));
    const dep = [4, 6, 3, 7, 5, 9, 4], fail = [0, 0, 1, 0, 0, 1, 0];
    return kpi("Environments", es.length, es.filter((e) => e.protected).length + " protected", "layers", null, V.segbar(es.map((e, i) => ({ v: svcsIn(e.id).length || 1, c: ["acc", "acc2", "vio", "or"][i % 4], l: e.name }))))
      + kpi("Services", ss.length, running + " running", "box", null, V.mini({ vals: series(24, cpu, Math.max(6, cpu / 2), ss.length + 3), unit: "%", cap: "CPU of all services · 24h" }))
      + kpi("Replicas", nReps, "across " + new Set(ss.flatMap((s) => s.nodes)).size + " nodes", "scale", null, V.mini({ vals: repSeries, type: "step", color: "vio", unit: " replicas", cap: "Replica count · 24h", tips: repSeries.map((v, i) => (i === 8 ? "scaled up (load)" : i === 14 ? "scaled down" : "")) }))
      + kpi("Deploys (7d)", dep.reduce((a, b) => a + b, 0), `${Math.round((1 - fail.reduce((a, b) => a + b, 0) / dep.reduce((a, b) => a + b, 0)) * 100)}% success`, "rocket", null, V.minibars(dep, fail.map((f) => (f ? "bad" : "acc")), { unit: " deploys", cap: "Deploys per day", tips: fail.map((f) => (f ? "1 failed" : "all succeeded")) }));
  };

  /* ---------- Variables editor: own vs inherited, secrets, search, raw .env ---------- */
  function varEditor(host, { rows, scope, note }) {
    const st = { rows: rows.map(([k, v, secret, from]) => ({ k, v, secret: !!secret, from: from || null, shown: false })), q: "", f: "all", raw: false, dirty: 0 };
    const SRC = { project: ["b-vio", "folder"], environment: ["b-teal", "layers"], service: ["b-acc", "box"] };
    host.innerHTML = `<section class="card vars"><div class="hd"><span class="hd-ic">${ic("key")}</span><h2>Variables</h2>${info("Variables", `<p>Values resolve from the most specific level: <b>service</b> › <b>environment</b> › <b>project</b>.</p><p>Inherited rows are read-only here; choose <b>Override</b> to set a value for this ${scope} only. Secrets are encrypted and never shown in logs; revealing one is audited.</p><p>Reference another service with <code>\${{ postgres.url }}</code>.</p>`)}<div class="r"><div class="seg"><button class="on" data-raw="0">${ic("columns")}Table</button><button data-raw="1">${ic("file")}.env</button></div><button class="btn sm pri" data-save>Save</button></div></div>
      <div class="vars-bar"><label class="fsearch">${ic("search")}<input placeholder="Search keys or values" data-vq></label><div class="qseg" data-vf></div><span class="grow"></span><button class="btn sm" data-toast="Paste a .env file to import">${ic("upload")}Import .env</button><button class="btn sm" data-toast="Downloaded ${scope}.env (secrets excluded)">${ic("download")}Export</button></div>
      <div data-vbody></div><div class="vars-foot sm muted">${ic("info")}<span>${note}</span></div></section>`;
    const body = host.querySelector("[data-vbody]");
    const count = (f) => st.rows.filter((r) => f === "all" || (f === "own" && !r.from) || (f === "inherited" && r.from) || (f === "secret" && r.secret)).length;
    const draw = () => {
      host.querySelector("[data-vf]").innerHTML = [["all", "All"], ["own", `Set on ${scope}`], ["inherited", "Inherited"], ["secret", "Secrets"]].map(([k, l]) => `<button class="${st.f === k ? "on" : ""}" data-f="${k}">${k === "secret" ? ic("lock") : ""}${l}<span class="c">${count(k)}</span></button>`).join("");
      const save = host.querySelector("[data-save]");
      save.textContent = st.dirty ? `Save ${st.dirty} change${st.dirty > 1 ? "s" : ""}` : "Saved";
      save.disabled = !st.dirty;
      if (st.raw) {
        body.innerHTML = `<div style="padding:12px"><div data-ed></div></div>`;
        U.editor(body.querySelector("[data-ed]"), { value: `# ${scope} variables (inherited values shown as comments)\n` + st.rows.map((r) => (r.from ? `# ${r.k}=${r.secret ? "••••" : r.v}   (from ${r.from})` : `${r.k}=${r.secret ? "<secret: unchanged>" : r.v}`)).join("\n") + "\n", language: "ini", file: `${scope}.env`, height: 300, onChange: () => { if (!st.dirty) { st.dirty = 1; host.querySelector("[data-save]").textContent = "Save changes"; host.querySelector("[data-save]").disabled = false; } } });
        return;
      }
      const vis = st.rows.map((r, i) => [r, i]).filter(([r]) => (st.f === "all" || (st.f === "own" && !r.from) || (st.f === "inherited" && r.from) || (st.f === "secret" && r.secret)) && (!st.q || (r.k + " " + (r.secret ? "" : r.v)).toLowerCase().includes(st.q)));
      body.innerHTML = `<div class="vgrid"><div class="vrow vhead"><span>Key</span><span>Value</span><span>Source</span><span></span></div>${vis.map(([r, i]) => `<div class="vrow ${r.from ? "inh" : ""} ${r.isNew ? "new" : ""}" data-i="${i}">
          <span class="vk">${r.secret ? `<span class="vlock" title="Secret">${ic("lock")}</span>` : ""}${r.from ? `<span class="mono">${esc(r.k)}</span>` : `<input class="vin mono" value="${esc(r.k)}" placeholder="KEY" data-ek aria-label="Key">`}</span>
          <span class="vv">${r.from ? `<span class="mono trunc ${r.secret && !r.shown ? "faint" : ""}">${r.secret && !r.shown ? "••••••••••••" : esc(r.v)}</span>` : `<input class="vin mono" type="${r.secret && !r.shown ? "password" : "text"}" value="${esc(r.v)}" placeholder="value" data-ev aria-label="Value">`}${r.secret ? `<button class="vbtn" data-eye title="${r.shown ? "Hide" : "Reveal (audited)"}">${ic(r.shown ? "x" : "eye")}</button>` : ""}</span>
          <span class="vsrc">${r.from ? `<span class="badge ${SRC[r.from][0]}">${ic(SRC[r.from][1])}${r.from}</span>` : `<span class="badge b-line">${ic(SRC[scope][1])}this ${scope}</span>`}</span>
          <span class="vact">${r.from ? `<button class="btn sm" data-over>${ic("plus")}Override</button>` : `<button class="vbtn" data-sec title="${r.secret ? "Make plain" : "Make secret"}">${ic(r.secret ? "lock" : "key")}</button><button class="vbtn" data-copy title="Copy">${ic("copy")}</button><button class="vbtn del" data-del title="Delete">${ic("trash")}</button>`}</span></div>`).join("") || `<div class="empty sm">No variables match.</div>`}
        <button class="vadd" data-add>${ic("plus")}Add variable <span class="faint xs">or paste KEY=value lines</span></button></div>`;
    };
    const touch = () => { st.dirty++; draw(); };
    host.addEventListener("click", (e) => {
      const t = e.target, row = t.closest("[data-i]"), r = row && st.rows[+row.dataset.i];
      const rw = t.closest("[data-raw]"), f = t.closest("[data-f]");
      if (rw) { st.raw = rw.dataset.raw === "1"; draw(); return; }
      if (f) { st.f = f.dataset.f; draw(); return; }
      if (t.closest("[data-save]")) { toast(`Saved ${st.dirty} change(s); applies on next deploy`); st.dirty = 0; st.rows.forEach((x) => (x.isNew = false)); draw(); return; }
      if (t.closest("[data-add]")) { st.rows.unshift({ k: "", v: "", secret: false, from: null, isNew: true }); st.f = "all"; touch(); body.querySelector("[data-ek]")?.focus(); return; }
      if (!r) return;
      if (t.closest("[data-eye]")) { r.shown = !r.shown; if (r.shown) toast("Secret revealed (audited)", "eye"); draw(); }
      if (t.closest("[data-over]")) { r.from = null; r.isNew = true; touch(); }
      if (t.closest("[data-sec]")) { r.secret = !r.secret; touch(); }
      if (t.closest("[data-del]")) { st.rows.splice(+row.dataset.i, 1); touch(); }
      if (t.closest("[data-copy]")) toast(`Copied \${{ ${scope}.${r.k} }} reference`);
    });
    host.addEventListener("input", (e) => {
      if (e.target.matches("[data-vq]")) { st.q = e.target.value.toLowerCase(); draw(); return; }
      const row = e.target.closest("[data-i]");
      if (!row) return;
      const r = st.rows[+row.dataset.i];
      if (e.target.matches("[data-ek]")) r.k = e.target.value.toUpperCase().replace(/[^A-Z0-9_]/g, "_");
      if (e.target.matches("[data-ev]")) r.v = e.target.value;
      if (!st.dirty) { st.dirty = 1; const sv = host.querySelector("[data-save]"); sv.textContent = "Save 1 change"; sv.disabled = false; }
    });
    draw();
  }

  const pages = {};

  /* ---------- Overview ---------- */
  pages.home = () => {
    const p = shell({ nav: "home", crumbs: [["Overview"]] });
    const run = D.services.filter((s) => s.status === "running").length;
    const on = D.nodes.filter((n) => n.status === "online").length;
    p.innerHTML = `${phead("Good afternoon, Abdullah", `${D.projects.length} projects across ${D.clusters.length} clusters. What changed, and what needs you.`, `<a class="btn" href="templates.html">${ic("grid")}Templates</a><a class="btn pri" href="new-project.html">${ic("plus")}New project</a>`)}
      <div class="grid g4 mb">${kpi("Services", `${run}<span class="faint" style="font-size:15px">/${D.services.length}</span>`, "running", "box", null, V.mini({ vals: series(24, 30, 14, 5), unit: "%", cap: "Fleet CPU · 24h" }))}${kpi("Nodes", `${on}<span class="faint" style="font-size:15px">/${D.nodes.length}</span>`, "1 degraded · 1 offline", "server", null, V.mini({ vals: series(24, 58, 10, 9), color: "acc2", unit: "%", cap: "Fleet memory · 24h" }))}${kpi("Deploys today", "14", "1 failed · 1 rolled back", "rocket", null, V.minibars([1, 0, 2, 1, 3, 2, 1, 0, 2, 1, 1], ["acc", "acc", "acc", "bad", "acc", "acc", "warn", "acc", "acc", "acc", "acc"], { labels: ["08h", "09h", "10h", "11h", "12h", "13h", "14h", "15h", "16h", "17h", "18h"], unit: " deploys", cap: "Deploys per hour", tips: ["", "", "", "1 failed", "", "", "1 rolled back", "", "", "", ""] }))}${kpi("Open alerts", D.alerts.filter((a) => a.state === "open").length, "2 critical", "bell", "bad", V.minibars([1, 0, 0, 2, 1, 3, 4], ["mute", "mute", "mute", "warn", "warn", "bad", "bad"], { unit: " open", cap: "Open alerts per day" }))}</div>
      <div class="split"><div class="col">${card("Applications", `<div class="appgrid">${APPS.filter((x) => !x.off).map(appTile).join("")}<button class="apptile add" onclick="location.href='apps.html'">${ic("plus")}<b>Add app</b><span class="xs faint">Service UI or plugin</span></button></div>`, { icon: "grid", right: `<a class="btn sm" href="apps.html">All apps</a>`, tip: ["Applications", "<p>Built-in tools, your services web UIs (opened through Forge with your login) and plugins. Click a tile to open it.</p>"] })}
        ${card("Projects", `<div class="grid g2">${D.projects.map((pr) => { const ss = D.services.filter((s) => envOf(s.env).project === pr.id); const bad = ss.filter((s) => s.status === "failed" || s.status === "degraded").length; return `<a class="card click" style="padding:14px;text-decoration:none;color:inherit" href="project.html?id=${pr.id}"><div class="row">${tile(pr.name[0], pr.color)}<div class="grow"><b>${pr.name}</b><div class="xs faint">${envsIn(pr.id).length} environments · ${ss.length} services</div></div>${bad ? badge("degraded", `${bad} issue${bad > 1 ? "s" : ""}`) : badge("healthy")}</div><div class="row wrap mt" style="gap:4px">${envsIn(pr.id).map((e) => `<span class="badge b-line">${e.name}</span>`).join("")}</div></a>`; }).join("")}</div>`, { right: `<a class="btn sm" href="projects.html">All projects</a>`, icon: "folder", tip: TIP.hier })}
        ${card("Clusters", `<div class="grid g2">${D.clusters.map((c) => { const ns = D.nodes.filter((n) => n.cluster === c.id && n.status !== "offline"); const cpu = Math.round(ns.reduce((a, n) => a + n.cpu, 0) / (ns.length || 1)); return `<a href="cluster.html?id=${c.id}" class="card click" style="padding:12px;color:inherit;text-decoration:none"><div class="row"><b>${c.name}</b><span class="grow"></span>${modeBadge(c.mode)}</div><div class="row wrap xs faint" style="gap:4px;margin-top:4px">${groupsIn(c.id).map((g) => grpChip(g.id)).join("")}</div>${spark(series(30, cpu, 20, cpu), "var(--accent)", 220, 36)}<div class="sm muted">${ns.length} nodes · CPU ${cpu}%</div></a>`; }).join("")}</div>`, { icon: "cluster", tip: TIP.mode })}
      </div><div class="col">
        ${card("Recent deployments", `<div class="timeline">${deployRows(D.deployments.slice(0, 6))}</div>`, { right: `<a class="btn sm" href="jobs.html">Jobs</a>`, icon: "rocket" })}
        ${card("Quick start", `<div class="col" style="gap:8px">${[["folder", "Create a project (guided or YAML)", "new-project.html"], ["rocket", "Deploy a container", "new-service.html?k=container"], ["stack", "Deploy a compose stack", "new-service.html?k=stack"], ["daemon", "Run a Linux daemon", "new-service.html?k=daemon"], ["win", "Install a Windows service", "new-service.html?k=winsvc"], ["cluster", "Create a cluster", "new-cluster.html"]].map(([i, t, h]) => `<a class="btn" style="justify-content:flex-start;height:40px" href="${h}">${ic(i)}${t}</a>`).join("")}</div>`, { icon: "zap" })}
      </div></div>`;
  };

  pages.login = () => {
    document.body.innerHTML = `<div class="login"><div class="card">
      <div class="brand" style="padding:0 0 20px"><div class="logo">${ic("zap")}</div><div>Orbyn Forge<small>Sign in to your control plane</small></div></div>
      <div class="field"><label>Username</label><input class="input" value="abdullah" autocomplete="username"></div>
      <div class="field"><label>Password</label><input class="input" type="password" value="password" autocomplete="current-password"></div>
      <div class="field" id="mfa" style="display:none"><label>Authenticator code</label><input class="input mono" placeholder="123 456" inputmode="numeric"><span class="help">MFA is required on this install.</span></div>
      <button class="btn pri" style="width:100%;height:40px" id="go">Continue</button>
      <div class="row mt sm"><a href="#">Forgot password?</a><span class="grow"></span><span class="faint">v0.9.4</span></div></div></div>`;
    let step = 0;
    document.getElementById("go").onclick = () => { if (step++ === 0) { document.getElementById("mfa").style.display = ""; document.getElementById("go").textContent = "Sign in"; } else location.href = "index.html"; };
  };

  /* ---------- Projects ---------- */
  const newEnvDrawer = (pr) => drawer("New environment", `<div class="field"><label>Name</label><input class="input" placeholder="staging"></div><div class="field"><label>Target cluster ${info(...TIP.mode)}</label><select class="input">${D.clusters.map((c) => `<option>${c.name} (${c.mode})</option>`)}</select></div><div class="field"><label>Copy services from</label><select class="input"><option>Nothing (empty)</option>${envsIn(pr.id).map((e) => `<option>${e.name}</option>`)}</select><span class="help">Copies definitions, not data. Replicas default to 1.</span></div><div class="setrow"><div class="grow"><b>Protected</b><p>Deploys need approval; delete is blocked.</p></div><button class="switch" role="switch" aria-label="Protected"></button></div><div class="setrow"><div class="grow"><b>Preview environment</b><p>Delete after 3 days without deploys.</p></div><button class="switch" role="switch" aria-label="Preview"></button></div>`, `<button class="btn" data-close>Cancel</button><button class="btn pri" data-close data-toast="Environment created">Create</button>`, pr.name);
  pages.projects = () => {
    const p = shell({ nav: "projects", crumbs: [["Projects"]] });
    p.innerHTML = `${phead("Projects", "An application and all its environments.", `<a class="btn" href="new-project.html#yaml">${ic("file")}From forge.yml</a><a class="btn pri" href="new-project.html">${ic("plus")}New project</a>`, TIP.hier)}
      <div class="row wrap mb"><label class="fsearch" style="flex:1 1 240px;max-width:360px">${ic("search")}<input id="pq" placeholder="Search projects" data-q></label><span class="grow"></span><div class="seg"><button class="on" data-v="grid">${ic("grid")}Cards</button><button data-v="list">${ic("stack")}Nested table</button></div></div><div id="pl"></div>`;
    let view = "grid";
    const draw = () => {
      const q = document.getElementById("pq").value.toLowerCase();
      const ps = D.projects.filter((x) => (x.name + x.desc).toLowerCase().includes(q));
      const pl = document.getElementById("pl");
      if (view === "list") return svcTable(pl, D.services.filter((s) => ps.includes(projOfSvc(s))));
      pl.innerHTML = `<div class="grid gauto">${ps.map((pr) => { const es = envsIn(pr.id); const ss = D.services.filter((s) => envOf(s.env).project === pr.id); return `<a class="card click" href="project.html?id=${pr.id}" style="color:inherit;text-decoration:none"><div class="bd"><div class="row">${tile(pr.name[0], pr.color)}<div class="grow"><b>${pr.name}</b><div class="xs faint">${pr.owner}</div></div></div><p class="sm muted">${pr.desc}</p><div class="col" style="gap:6px">${es.map((e) => { const es2 = svcsIn(e.id); const bad = es2.filter((s) => ["failed", "degraded"].includes(s.status)).length; return `<div class="row sm"><span class="grow">${ic("layers", "faint")} ${envName(e)}</span><span class="faint">${es2.length} svc</span>${bad ? badge("failed", bad + " issue") : badge("healthy", "ok")}</div>`; }).join("")}</div></div><div class="pager"><span class="sm muted">${ss.length} services</span><span class="grow"></span><span class="sm faint">${ss.filter((s) => s.kind === "container" || s.kind === "stack").length} containers · ${ss.filter((s) => s.kind === "daemon" || s.kind === "winsvc").length} native</span></div></a>`; }).join("")}<a class="card click empty" href="new-project.html" style="border-style:dashed;display:grid;place-items:center">${ic("plus")}<div>New project</div></a></div>`;
    };
    document.getElementById("pq").oninput = draw;
    p.querySelector(".seg").addEventListener("click", (e) => { const b = e.target.closest("button"); if (b) { view = b.dataset.v; draw(); } });
    if (location.hash === "#new") location.href = "new-project.html";
    draw();
  };

  /* New project: guided form or forge.yml, kept in sync */
  pages["new-project"] = () => {
    const p = shell({ nav: "projects", crumbs: [["Projects", "projects.html"], ["New project"]] });
    const st = { name: "WorkPilot", envs: { production: "c-wp", staging: "c-wp" }, svcs: [["api", "container", "ghcr.io/workpilot/api:3.4.2", "app", 2], ["ui", "container", "ghcr.io/workpilot/ui:3.4.2", "app", 2], ["worker", "container", "ghcr.io/workpilot/api:3.4.2", "app", 2], ["redis", "container", "redis:7.4-alpine", "data", 1], ["rustfs", "container", "rustfs/rustfs:1.0.0-alpha", "data", 1], ["postgres", "container", "postgres:17.2", "data", 1]] };
    const yaml = () => `# forge.yml\nproject: ${st.name.toLowerCase()}\nenvironments:\n${Object.entries(st.envs).map(([e, c]) => `  ${e}:\n    cluster: ${clusterOf(c).name}\n    services:\n${st.svcs.map(([n, k, img, g, r]) => `      ${n}:\n        type: ${k}\n        ${k === "daemon" ? "install" : "image"}: ${img}\n        placement: { ${k === "daemon" ? "nodes: [lab-o]" : `group: ${g}, replicas: ${e === "production" ? r : 1}, spread: node`} }\n`).join("")}`).join("")}`;
    p.innerHTML = `${phead("New project", "Describe the app once; Forge creates every environment and service.", `<div class="seg" id="mode"><button data-m="ui" class="on">${ic("sliders")}Guided</button><button data-m="yaml">${ic("file")}forge.yml</button></div>`, TIP.yaml)}<div id="np"></div>
      <div class="row mt"><a class="btn" href="projects.html">Cancel</a><span class="grow"></span><button class="btn" data-toast="Plan: 2 environments, 12 services, 3 volumes, 4 domains">${ic("eye")}Preview plan</button><button class="btn pri" id="create">${ic("rocket")}Create project</button></div>`;
    const draw = (m) => {
      const np = p.querySelector("#np");
      if (m === "yaml") { np.innerHTML = `<div class="yamlsplit"><div id="ed"></div>${card("What this creates", `<div class="col" style="gap:8px">${Object.entries(st.envs).map(([e, c]) => `<div><div class="row"><b>${ic("layers")} ${e}</b><span class="grow"></span>${modeBadge(clusterOf(c).mode)}</div><div class="row wrap mt" style="gap:4px">${st.svcs.map(([n]) => `<span class="badge b-acc">${n}</span>`).join("")}</div></div>`).join("")}${hint("Validated against the cluster: groups <b>app</b> and <b>data</b> exist; capacity is enough for every replica.", "", "check")}</div>`, { icon: "eye" })}</div>`; U.editor(np.querySelector("#ed"), { value: yaml(), file: "forge.yml", height: 520 }); return; }
      np.innerHTML = `<div class="split"><div class="col">
        ${card("Project", `<div class="grid g2"><div class="field"><label>Name</label><input class="input" id="pn" value="${st.name}"></div><div class="field"><label>Owner team</label><select class="input"><option>Team WorkPilot</option><option>Platform</option></select></div></div><div class="field"><label>Description</label><input class="input" value="Work management app"></div><div class="field" style="margin:0"><label>Start from</label><div class="grid g3"><div class="pick on" data-group="st">${ic("stack")}<div><b>Web app stack</b><p>API, UI, worker, Redis, S3, Postgres</p></div></div><div class="pick" data-group="st">${ic("box")}<div><b>Empty</b><p>Add services later</p></div></div><div class="pick" data-group="st">${ic("git")}<div><b>Import repo</b><p>Read forge.yml from Git</p></div></div></div></div>`, { icon: "folder" })}
        ${card("Environments", `${Object.entries(st.envs).map(([e, c]) => `<div class="setrow"><div class="grow"><b>${ic("layers")} ${e}</b><p>${e === "production" ? "Protected; deploys need approval" : "Auto-deploys from main"}</p></div><select class="input" data-env="${e}">${D.clusters.map((x) => `<option value="${x.id}" ${x.id === c ? "selected" : ""}>${x.name} · ${x.mode}</option>`)}</select></div>`).join("")}<button class="btn sm mt" data-toast="Environment row added">${ic("plus")}Add environment</button>`, { icon: "layers", tip: TIP.mode })}
        ${card("Services", `<div class="tscroll"><table class="t dense"><thead><tr><th>Name</th><th>Type</th><th>Image / package</th><th>Group</th><th>Replicas (prod)</th><th></th></tr></thead><tbody>${st.svcs.map(([n, k, img, g, r], i) => `<tr><td data-label="Name"><input class="input mono" value="${n}" style="width:110px"></td><td data-label="Type"><select class="input" data-k="${i}"><option value="container" ${k === "container" ? "selected" : ""}>Container</option><option value="daemon" ${k === "daemon" ? "selected" : ""}>Native install</option></select></td><td data-label="Image"><input class="input mono" value="${img}" style="width:100%"></td><td data-label="Group"><select class="input"><option ${g === "app" ? "selected" : ""}>app</option><option ${g === "data" ? "selected" : ""}>data</option></select></td><td data-label="Replicas"><input class="input" type="number" value="${r}" style="width:70px"></td><td data-label=""><button class="btn sm ghost" aria-label="Remove">${ic("trash")}</button></td></tr>`).join("")}</tbody></table></div><div class="row mt"><button class="btn sm">${ic("plus")}Add service</button><button class="btn sm">${ic("grid")}Add from template</button></div>${hint("Databases can run as a container or be <b>installed natively</b> by Forge (apt package, its own user, systemd). Switch the type per environment.", "", "db")}`, { icon: "box", pad: true })}
      </div><div class="col" style="position:sticky;top:76px">${card("Summary", `<dl class="dl"><dt>Environments</dt><dd>${Object.keys(st.envs).length}</dd><dt>Services</dt><dd>${st.svcs.length * Object.keys(st.envs).length}</dd><dt>Replicas</dt><dd>${st.svcs.reduce((a, s) => a + s[4], 0) + st.svcs.length}</dd><dt>Clusters</dt><dd>${[...new Set(Object.values(st.envs))].map((c) => `${clusterOf(c).name} ${modeBadge(clusterOf(c).mode)}`).join("<br>")}</dd></dl><hr style="border:0;border-top:1px solid var(--line);margin:14px 0">${hint("Capacity check passed: group <b>app</b> has 16 free cores, <b>data</b> 12.", "", "check")}`, { icon: "eye" })}</div></div>`;
      np.querySelector("#pn").oninput = (e) => (st.name = e.target.value);
      np.querySelectorAll("[data-env]").forEach((s) => (s.onchange = () => (st.envs[s.dataset.env] = s.value)));
      np.querySelectorAll("[data-k]").forEach((s) => (s.onchange = () => (st.svcs[+s.dataset.k][1] = s.value)));
    };
    p.querySelector("#mode").addEventListener("click", (e) => { const b = e.target.closest("[data-m]"); if (b) { draw(b.dataset.m); history.replaceState(null, "", "#" + b.dataset.m); } });
    p.querySelector("#create").onclick = () => { toast("Project created; 2 deploy jobs started"); setTimeout(() => (location.href = "project.html?id=p-wp"), 700); };
    const m = location.hash === "#yaml" ? "yaml" : "ui";
    p.querySelectorAll("#mode button").forEach((b) => b.classList.toggle("on", b.dataset.m === m));
    draw(m);
  };

  /* ---------- Project ---------- */
  pages.project = () => {
    const pr = byId("projects", qs("id") || "p-wp");
    const es = envsIn(pr.id);
    const p = shell({ nav: "projects", crumbs: [["Projects", "projects.html"], [pr.name]] });
    const ss = D.services.filter((s) => envOf(s.env).project === pr.id);
    p.innerHTML = `${phead(`${tile(pr.name[0], pr.color)}${pr.name}`, pr.desc, `<button class="btn" id="ne">${ic("plus")}Environment</button><a class="btn pri" href="new-service.html?env=${es[0].id}">${ic("plus")}Service</a>`)}
      <div class="grid g4 mb">${projectKpis(es, ss)}</div><div id="pt"></div>`;
    tabs("#pt", [
      { id: "envs", label: "Environments", icon: "layers", render: (b) => { b.innerHTML = `<div class="grid gauto">${es.map((e) => { const s = svcsIn(e.id); const c = clusterOf(e.cluster); return `<a class="card click" href="environment.html?id=${e.id}" style="color:inherit;text-decoration:none"><div class="hd"><b>${envName(e)}</b>${e.ephemeral ? '<span class="badge b-or">preview</span>' : ""}<div class="r">${modeBadge(c.mode)}</div></div><div class="bd"><div class="xs faint mb">on ${c.name} · ${scheduler(c)}</div><div class="col" style="gap:6px">${s.map((x) => `<div class="row sm">${ic(KIND[x.kind].icon, "faint")}<span class="grow">${esc(x.name)}</span><span class="faint xs">${x.replicas[0]}/${x.replicas[1]}</span>${badge(x.status)}</div>`).join("") || '<span class="muted sm">No services yet</span>'}</div></div></a>`; }).join("")}</div>`; } },
      { id: "services", label: "Services", icon: "box", count: ss.length, render: (b) => svcTable(b, ss, { byEnv: true }) },
      { id: "yaml", label: "forge.yml", icon: "file", render: (b) => { b.innerHTML = `<div class="row wrap mb"><div class="grow">${hint("This file is generated from the project. Edit it and press Apply: Forge shows the diff, then runs it as one job.", "", "info")}</div><button class="btn" data-toast="Downloaded forge.yml">${ic("download")}Download</button><button class="btn pri" data-confirm="Apply forge.yml|2 changes: worker replicas 3 → 4, new variable FEATURE_X. Apply now?|Apply">${ic("check")}Apply</button></div><div id="ed"></div>`; U.editor(b.querySelector("#ed"), { value: projectYaml(pr), file: "forge.yml", height: 560 }); } },
      { id: "activity", label: "Activity", icon: "activity", render: (b) => { const ds = D.deployments.filter((d) => envOf(svcOf(d.svc).env).project === pr.id); b.innerHTML = card("", ds.length ? `<div class="timeline">${deployRows(ds)}</div>` : empty("rocket", "No deployments in the last 7 days", "")); } },
      { id: "vars", label: "Shared variables", icon: "key", render: (b) => varEditor(b, { scope: "project", note: "Inherited by every environment and service in this project.", rows: [["REDIS_URL", "redis://redis:6379", true], ["S3_ENDPOINT", "http://rustfs:9000"], ["S3_BUCKET", pr.name.toLowerCase() + "-files"], ["LOG_LEVEL", "info"], ["TZ", "UTC"], ["SENTRY_DSN", "https://key@sentry.example.com/4", true]] }) },
      { id: "access", label: "Access", icon: "users", render: (b) => table(b, { rows: D.members, noun: "members", text: (m) => m.name, cols: [{ h: "Member", r: (m) => `<div class="row"><div class="avatar">${m.name.split(" ").map((x) => x[0]).join("")}</div><b>${m.name}</b></div>` }, { h: "Role here", r: (m) => `<select class="input fsel"><option>${m.role}</option><option>Viewer</option><option>Developer</option><option>Operator</option></select>` }, { h: "Scope", r: (m) => `<span class="sm muted">${m.scope}</span>` }], actions: `<a class="btn sm" href="team.html">Manage</a>` }) },
    ]);
    document.getElementById("ne").onclick = () => newEnvDrawer(pr);
  };

  /* ---------- Environment ---------- */
  pages.environment = () => {
    const e = envOf(qs("id") || "e8");
    const pr = projOf(e.project), c = clusterOf(e.cluster), ss = svcsIn(e.id);
    const p = shell({ nav: "projects", crumbs: [["Projects", "projects.html"], [pr.name, `project.html?id=${pr.id}`], [e.name]] });
    p.innerHTML = `<div class="envtabs">${envsIn(pr.id).map((x) => `<a class="envtab ${x.id === e.id ? "on" : ""}" href="environment.html?id=${x.id}">${ic("layers")}${envName(x)} <span class="badge">${svcsIn(x.id).length}</span></a>`).join("")}<button class="envtab" id="ne2" aria-label="New environment">${ic("plus")}</button></div>
      ${phead(`${pr.name} / ${e.name}`, `On <a href="cluster.html?id=${c.id}">${c.name}</a> ${modeBadge(c.mode)} · ${scheduler(c)} · network <span class="mono">forge-net-${pr.id}-${e.id}</span>`, `<button class="btn" data-confirm="Redeploy all|Redeploy all ${ss.length} services in ${e.name} as rolling updates?|Redeploy">${ic("restart")}Redeploy</button><button class="btn" data-toast="Promote: staging → production diff opened">${ic("swap")}Promote</button><a class="btn pri" href="new-service.html?env=${e.id}">${ic("plus")}Service</a>`)}
      ${e.protected ? `<div class="mb">${hint("Protected: deploys need one approval and the environment cannot be deleted.", "", "lock")}</div>` : ""}<div id="et"></div>`;
    p.querySelector("#ne2").onclick = () => newEnvDrawer(pr);
    tabs("#et", [
      { id: "services", label: "Services", icon: "box", count: ss.length, render: (b) => { b.innerHTML = `<div class="row mb"><div class="seg"><button class="on" data-v="c">${ic("grid")}Cards</button><button data-v="t">${ic("stack")}Table</button><button data-v="m">${ic("net")}Placement map</button></div></div><div id="ev"></div>`; const draw = (v) => { const ev = b.querySelector("#ev"); if (v === "t") svcTable(ev, ss, { flat: true }); else if (v === "m") ev.innerHTML = placementMap(ss, c); else { const at = attention((s) => s.env === e.id); ev.innerHTML = `${at.length ? attentionCard(at) + '<div class="mt"></div>' : ""}<div class="grid gauto">${ss.map(svcCard).join("")}<a class="card click empty" href="new-service.html?env=${e.id}" style="border-style:dashed">${ic("plus")}<div>Add a service</div></a></div>`; } }; b.querySelector(".seg").addEventListener("click", (x) => { const bt = x.target.closest("button"); if (bt) draw(bt.dataset.v); }); draw("c"); } },
      { id: "vars", label: "Variables", icon: "key", render: (b) => varEditor(b, { scope: "environment", note: "Apply to every service in " + e.name + ". Services can override them.", rows: [["DATABASE_URL", "postgres://app@postgres:5432/app", true], ["APP_ENV", e.name], ["PUBLIC_URL", "https://app.example.com"], ["REDIS_URL", "redis://redis:6379", true, "project"], ["S3_ENDPOINT", "http://rustfs:9000", false, "project"], ["LOG_LEVEL", "info", false, "project"], ["TZ", "UTC", false, "project"]] }) },
      { id: "deploys", label: "Deployments", icon: "rocket", render: (b) => { const ds = D.deployments.filter((d) => svcOf(d.svc).env === e.id); b.innerHTML = card("", ds.length ? `<div class="timeline">${deployRows(ds)}</div>` : empty("rocket", "No recent deployments", "")); } },
      { id: "domains", label: "Domains", icon: "globe", render: (b) => domainsTable(b, D.domains.filter((d) => svcOf(d.svc).env === e.id)) },
      { id: "logs", label: "Logs", icon: "logs", render: (b) => U.logView(b, { services: ss, nodeName: (id) => nodeOf(id).name, groupsForTree: treeGroups(ss) }) },
      { id: "settings", label: "Settings", icon: "cog", render: (b) => { b.innerHTML = card("Environment", `<div class="setrow"><div class="grow"><b>Target cluster</b><p>Moving re-creates services on the new cluster.</p></div><select class="input">${D.clusters.map((x) => `<option ${x.id === c.id ? "selected" : ""}>${x.name}</option>`)}</select></div><div class="setrow"><div class="grow"><b>Protected</b><p>Require approval for deploys.</p></div><button class="switch ${e.protected ? "on" : ""}" role="switch" aria-label="Protected"></button></div><div class="setrow"><div class="grow"><b>Auto-deploy on push</b></div><button class="switch on" role="switch" aria-label="Auto-deploy"></button></div>`) + `<div class="mt">${card("Danger zone", `<div class="setrow"><div class="grow"><b>Delete environment</b><p>Removes ${ss.length} services and the network. Volumes are kept 7 days.</p></div><button class="btn danger" data-confirm="Delete ${e.name}|This removes ${ss.length} services.|Delete|danger">Delete</button></div>`)}</div>`; } },
    ]);
  };
  // Where every replica of an environment runs: group columns, node boxes, replica chips
  const placementMap = (ss, c) => `<div class="grid gauto">${groupsIn(c.id).map((g) => `<section class="card grpcard" style="--c:${g.color}"><div class="hd">${grpChip(g.id)}<span class="xs faint">${esc(g.purpose)}</span></div><div class="bd topo">${nodesIn(g.id).map((n) => { const reps = []; ss.forEach((s) => s.nodes.forEach((x, i) => x === n.id && reps.push([s, i]))); return `<a class="nodebox" href="node.html?id=${n.id}"><div class="row"><b>${n.name}</b><span class="grow"></span>${badge(n.status)}</div><div class="mt">${bar(n.cpu)}</div>${reps.map(([s, i]) => `<span class="task">${ic(KIND[s.kind].icon)}<span class="grow trunc">${esc(s.name)}</span><span class="xs faint">#${i + 1}</span></span>`).join("") || '<div class="xs faint mt">no replicas here</div>'}</a>`; }).join("")}</div></section>`).join("")}</div>`;
  const treeGroups = (ss) => [...ss].sort((a, b) => envPath(a.env).localeCompare(envPath(b.env))).map((s) => ({ id: s.id, label: s.name, title: `${envPath(s.env)} / ${s.name}`, path: [{ id: "p:" + projOfSvc(s).id, label: projOfSvc(s).name }, { id: "e:" + s.env, label: envOf(s.env).name }], children: [...new Set(s.nodes)].map((n) => ({ id: n, label: nodeOf(n).name })) }));

  /* ---------- Services (all) ---------- */
  pages.services = () => {
    const p = shell({ nav: "services", crumbs: [["Services"]] });
    p.innerHTML = `${phead("Services", "Every workload, nested by project and environment.", "", TIP.hier)}<div class="grid g4 mb">${Object.entries(KIND).map(([k, v]) => kpi(v.label, D.services.filter((s) => s.kind === k).length, D.services.filter((s) => s.kind === k && s.status !== "running").length + " not running", v.icon)).join("")}</div><div id="st"></div>`;
    svcTable("#st", D.services);
  };

  /* ---------- Service ---------- */
  pages.service = () => {
    const s = svcOf(qs("id") || "w3");
    const e = envOf(s.env), pr = projOf(e.project), c = clusterOf(e.cluster);
    const native = s.kind === "daemon" || s.kind === "winsvc";
    const p = shell({ nav: "projects", crumbs: [["Projects", "projects.html"], [pr.name, `project.html?id=${pr.id}`], [e.name, `environment.html?id=${e.id}`], [s.name]] });
    const deps = D.deployments.filter((d) => d.svc === s.id);
    p.innerHTML = `<div class="phead"><div class="ph-t"><h1>${tile(s.name[0].toUpperCase(), pr.color)}${esc(s.name)} ${badge(s.status)}</h1><p class="row wrap">${kind(s.kind)} <span class="mono sm">${esc(s.image)}</span>${s.domain ? ` <a href="#" class="sm">${ic("ext")} ${s.domain}</a>` : ""}</p></div>
      <div class="acts">${hasAccess(s) ? `<button class="btn pri" id="openui" aria-haspopup="menu">${ic("ext")}Open${ic("down")}</button>` : ""}${s.status === "stopped" || s.status === "failed" ? `<button class="btn" data-toast="Start queued">${ic("play")}Start</button>` : `<button class="btn" data-confirm="Stop ${s.name}|Stop all ${s.replicas[1]} replicas?|Stop">${ic("stop")}Stop</button>`}<button class="btn" data-toast="Rolling restart queued">${ic("restart")}Restart</button><div class="btngroup"><button class="btn" id="con" title="Open a terminal (docked)">${ic("terminal")}Terminal</button><button class="btn" id="conlog" title="Tail logs (docked)">${ic("logs")}Logs</button></div><button class="btn pri" id="dep" data-drawer-test>${ic("rocket")}Deploy</button></div></div>
      ${s.status === "failed" ? `<div class="mb">${hint(`Deploy <b>d-1041</b> failed: the service did not reach Running in 60s. The log says <span class="mono">port 443 already in use</span>. <a href="#logs">Open logs</a> · <a href="#" data-toast="Rolled back to 1.9.3">Roll back to 1.9.3</a>`, "bad", "alert")}</div>` : ""}
      ${s.replicas[0] < s.replicas[1] ? `<div class="mb">${hint(`Only ${s.replicas[0]} of ${s.replicas[1]} replicas run. No node in group <b>${esc(groupOf(s.group)?.name)}</b> has 2 free cores. <a href="#placement">Change placement</a> or <a href="#" data-toast="Scaling group app: add lab-h">add a node to the group</a>.`, "warn", "scale")}</div>` : ""}<div id="svt"></div>`;
    document.getElementById("dep").onclick = () => deployDrawer(s);
    // Console opens docked at the bottom; native services get a shell on their node instead of docker exec
    const conTargets = native ? [{ id: s.nodes[0], label: nodeOf(s.nodes[0]).name }] : s.nodes.map((n, i) => ({ id: n + i, label: s.name + "." + (i + 1) + " on " + nodeOf(n).name }));
    document.getElementById("con").onclick = () => U.dock.open({ kind: "term", title: s.name, ssh: native, targets: conTargets, prompt: native ? nodeOf(s.nodes[0]).name + ":~$" : "/app #", banner: native ? "SSH to " + nodeOf(s.nodes[0]).name + " as " + (s.user || "forge") : "docker exec -it " + s.name + ".1 /bin/sh" });
    if (hasAccess(s)) document.getElementById("openui").onclick = (ev) => openMenu(ev.currentTarget, s);
    document.getElementById("conlog").onclick = () => U.dock.open({ kind: "logs", title: s.name, targets: [{ id: "all", label: "All replicas" }, ...conTargets] });
    tabs("#svt", [
      { id: "overview", label: "Overview", icon: "eye", render: (b) => { b.innerHTML = `<div class="split"><div class="col"><div class="grid g3">${kpi("CPU", s.cpu + "%", "limit 2 vCPU", "activity")}${kpi("Memory", mb(s.mem), "limit 4 GB", "db")}${kpi("Replicas", `${s.replicas[0]}/${s.replicas[1]}`, scheduler(c), "layers")}</div>
          ${card("Replicas", `<div class="topo">${s.nodes.map((n, i) => { const nd = nodeOf(n); return `<div class="nodebox"><div class="row">${osIcon(nd)}<a href="node.html?id=${n}"><b>${nd.name}</b></a>${grpChip(nd.group)}<span class="grow"></span>${badge(nd.status)}</div><a class="task" href="${native ? `node.html?id=${n}#services` : `container.html?id=${s.id}.${i + 1}`}">${ic(KIND[s.kind].icon)}<span class="mono grow trunc">${native ? esc(s.image.split(": ")[1] || s.image) : `${s.name}.${i + 1}`}</span><span class="xs faint">started 5d ago</span>${badge(i === 0 && s.replicas[0] < s.replicas[1] ? "pending" : s.status === "failed" ? "failed" : s.status === "stopped" ? "stopped" : "running")}</a></div>`; }).join("") || empty("layers", "No replicas", "This service runs once before each deploy.")}</div>`, { icon: "server", right: `<a class="btn sm" href="#placement">${ic("scale")}Placement & scale</a>` })}
          ${card("CPU (last hour)", chart(series(60, s.cpu || 2, Math.max(8, s.cpu / 2), s.cpu)), { icon: "activity" })}</div>
        <div class="col">${card("Details", `<dl class="dl"><dt>Project</dt><dd><a href="project.html?id=${pr.id}">${pr.name}</a></dd><dt>Environment</dt><dd><a href="environment.html?id=${e.id}">${e.name}</a></dd><dt>Cluster</dt><dd><a href="cluster.html?id=${c.id}">${c.name}</a> ${modeBadge(c.mode)}</dd><dt>Placement</dt><dd>${placeText(s)}</dd><dt>Source</dt><dd>${s.source === "git" ? `${ic("git")} github.com/acme/${pr.name.toLowerCase()}@main` : esc(s.source)}</dd><dt>Version</dt><dd class="mono">${s.version}</dd>${s.port ? `<dt>Port</dt><dd class="mono">${s.port}/tcp</dd>` : ""}${s.user ? `<dt>Runs as</dt><dd class="mono">${esc(s.user)}</dd>` : ""}<dt>Health</dt><dd>${badge(s.health)}</dd><dt>Managed with</dt><dd class="sm muted">${s.kind === "winsvc" ? "Windows service manager via the agent" : s.kind === "daemon" ? "systemctl via the agent" : c.mode === "swarm" ? "docker service (CLI) on a manager" : "docker run (CLI) on each node, scheduled by Forge"}</dd></dl>`, { icon: "info" })}
          ${card("Recent deploys", deps.length ? `<div class="timeline">${deployRows(deps)}</div>` : '<span class="muted">None in the last 7 days</span>', { icon: "rocket" })}</div></div>`; } },
      { id: "placement", label: "Placement & scaling", icon: "scale", render: (b) => placementTab(b, s, c) },
      { id: "deployments", label: "Deployments", icon: "rocket", count: deps.length, render: (b) => table(b, { rows: deps.length ? deps : D.deployments.slice(2, 6), noun: "deployments", text: (d) => d.msg + d.ref, quick: { get: (d) => d.status }, cols: [{ h: "ID", r: (d) => `<span class="mono">${d.id}</span>` }, { h: "Status", r: (d) => badge(d.status) }, { h: "Ref", r: (d) => `<span class="mono">${d.ref}</span>` }, { h: "Message", r: (d) => esc(d.msg) }, { h: "Trigger", r: (d) => `${d.trigger} · ${d.by}` }, { h: "When", r: (d) => ago(d.at), sort: (d) => -d.at }, { h: "Took", r: (d) => (d.dur ? d.dur + "s" : "…") }, { h: "", r: (d) => `<button class="btn sm" data-confirm="Redeploy ${d.ref}|The current version keeps running until the new one is healthy.|Redeploy">Redeploy</button>` }] }) },
      { id: "logs", label: "Logs", icon: "logs", render: (b) => U.logView(b, { services: [s], fixed: true, nodeName: (id) => nodeOf(id).name }) },
      { id: "metrics", label: "Metrics", icon: "activity", render: (b) => { b.innerHTML = `<div class="row mb"><div class="seg"><button>15m</button><button class="on">1h</button><button>24h</button><button>7d</button></div></div><div class="grid g2">${card("CPU %", chart(series(60, s.cpu || 2, 14, 3)))}${card("Memory MB", chart(series(60, s.mem / 10 || 2, 20, 4).map((x) => x * 10), { color: "var(--accent-2)", unit: " MB" }))}${card("Network KB/s", chart(series(60, 240, 160, 5), { color: "var(--violet)", unit: " KB/s" }))}${card("Restarts", chart(series(60, 1, 2, 6), { color: "var(--warn)", unit: "" }))}</div>`; } },
      { id: "vars", label: "Variables", icon: "key", render: (b) => varEditor(b, { scope: "service", note: "Changes apply on the next deploy.", rows: [["PORT", s.port || "8080"], ["WORKER_CONCURRENCY", "8"], ["FEATURE_CHECKOUT_V2", "true"], ["DATABASE_URL", "postgres://app@postgres:5432/app", true, "environment"], ["APP_ENV", e.name, false, "environment"], ["REDIS_URL", "redis://redis:6379", true, "project"], ["S3_ENDPOINT", "http://rustfs:9000", false, "project"], ["LOG_LEVEL", "info", false, "project"]] }) },
      { id: "network", label: "Network", icon: "globe", render: (b) => { b.innerHTML = `<div class="grid g2">${card("Domains", `${s.domain ? `<div class="setrow"><div class="grow"><b>${s.domain}</b><p>→ ${s.name}:${s.port} · TLS automatic</p></div>${badge("valid", "TLS valid")}</div>` : '<p class="muted" style="margin:0">No public domain. Internal only.</p>'}<div class="row mt"><input class="input grow" placeholder="app.example.com"><button class="btn" data-toast="Domain added; DNS check running">${ic("plus")}Add</button></div>`, { icon: "globe" })}${card("Internal address", `<dl class="dl"><dt>DNS name</dt><dd class="mono">${s.name}.${e.name}.${pr.name.toLowerCase()}.forge</dd><dt>Short name</dt><dd class="mono">${s.name}</dd><dt>Network</dt><dd class="mono">forge-net-${pr.id}-${e.id}</dd><dt>Ports</dt><dd class="mono">${s.port ? s.port + "/tcp" : "—"}</dd></dl>`, { icon: "net", tip: TIP.dockernets })}</div>`; } },
      { id: "storage", label: "Storage", icon: "hdd", render: (b) => { const vs = D.volumes.filter((v) => v.svc === s.id); b.innerHTML = card("Volumes", vs.length ? `<table class="t"><thead><tr><th>Volume</th><th>Mount</th><th>Node</th><th>Size</th><th>Backup</th><th></th></tr></thead><tbody>${vs.map((v) => `<tr><td data-label="Volume" class="nm">${v.name}</td><td data-label="Mount" class="mono">/data</td><td data-label="Node">${nodeOf(v.node).name}</td><td data-label="Size">${v.size}</td><td data-label="Backup">${v.backup}</td><td data-label=""><button class="btn sm" data-toast="Backup job queued">Back up now</button></td></tr>`).join("")}</tbody></table>` : empty("hdd", "No volumes", "Data is lost when this service is re-created.", `<button class="btn sm" data-toast="Volume attached">${ic("plus")}Attach volume</button>`), { pad: !vs.length }) + (vs.length ? `<div class="mt">${hint("A volume pins its replica to the node that holds it. To move it, Forge copies the volume first.", "", "info")}</div>` : ""); } },
      { id: "yaml", label: "YAML", icon: "file", render: (b) => { b.innerHTML = `<div class="row mb"><span class="grow muted sm">The service as part of forge.yml.</span><button class="btn pri sm" data-confirm="Apply|Apply the edited definition as a rolling update?|Apply">${ic("check")}Apply</button></div><div id="ed"></div>`; U.editor(b.querySelector("#ed"), { value: svcYaml(s), file: `${s.name}.yml`, height: 440 }); } },
      ...(hasAccess(s) ? [{ id: "access", label: "Web UI & access", icon: "lock", render: (b) => svcAccessTab(b, s) }] : []),
      { id: "settings", label: "Settings", icon: "cog", render: (b) => serviceSettings(b, s, c) },
    ]);
  };

  /* Placement & scaling: same controls for Swarm and native; native is scheduled by Forge */
  function placementTab(b, s, c) {
    const P = s.placement;
    const byGroup = P.target === "group";
    const draw = (reps) => {
      const gnodes = byGroup ? nodesIn(P.group) : [...new Set(P.nodes)].map(nodeOf);
      const per = {};
      for (let i = 0, j = 0; i < reps && j < reps * 4; j++) { const n = gnodes[j % gnodes.length]; if ((per[n.id] || 0) < (P.spread === "node" ? P.maxPerNode : 99)) { per[n.id] = (per[n.id] || 0) + 1; i++; } }
      const placed = Object.values(per).reduce((a, x) => a + x, 0);
      b.querySelector("#prev").innerHTML = `<div class="topo">${gnodes.map((n) => `<div class="nodebox"><div class="row"><b>${n.name}</b><span class="grow"></span><span class="xs faint">${n.cores - Math.round((n.cpu / 100) * n.cores)} free cores</span></div><div class="mt">${bar(n.cpu)}</div><div class="row wrap mt" style="gap:4px">${Array.from({ length: per[n.id] || 0 }, (_, i) => `<span class="badge b-acc">${ic(KIND[s.kind].icon)}#${i + 1}</span>`).join("") || '<span class="xs faint">—</span>'}</div></div>`).join("")}</div>${placed < reps ? `<div class="mt">${hint(`${reps - placed} replica(s) cannot be placed: max ${P.maxPerNode} per node on ${gnodes.length} nodes. Raise <b>max per node</b> or add nodes to the group.`, "warn", "alert")}</div>` : `<div class="mt">${hint(`All ${reps} replicas fit. ${scheduler(c)} will place them as shown.`, "", "check")}</div>`}`;
    };
    b.innerHTML = `<div class="split"><div class="col">${card("Scale", `<div class="row wrap" style="gap:14px"><div class="row"><button class="btn" id="dn" aria-label="Fewer">${ic("minus")}</button><input class="input" id="reps" type="number" min="0" value="${P.replicas}" style="width:80px;text-align:center;font-size:18px;font-weight:700;height:42px" ${byGroup ? "" : "disabled"}><button class="btn" id="up" aria-label="More">${ic("plus")}</button></div><div class="grow muted sm">${byGroup ? `Replicas across group <b>${esc(groupOf(P.group).name)}</b>. Scheduled by the <b>${scheduler(c)}</b>.` : `Native ${KIND[s.kind].label.toLowerCase()}s run once per chosen node. Add nodes to run more copies.`}</div><button class="btn pri" data-toast="Scaling job queued">Apply</button></div><div class="setrow mt"><div class="grow"><b>Autoscale</b><p>Add replicas when CPU stays above 70% for 5 minutes.</p></div><button class="switch" role="switch" aria-label="Autoscale"></button></div>`, { icon: "scale", tip: TIP.placement })}
      ${card("Preview", `<div id="prev"></div>`, { icon: "eye" })}</div>
      <div class="col">${card("Placement rules", `<div class="field"><label>Place on</label><div class="seg" style="width:100%"><button class="${byGroup ? "on" : ""}" style="flex:1">${ic("tag")}Node group</button><button class="${byGroup ? "" : "on"}" style="flex:1">${ic("server")}Specific nodes</button></div></div>
        ${byGroup ? `<div class="field"><label>Node group ${info(...TIP.groups)}</label><select class="input">${groupsIn(c.id).map((g) => `<option ${g.id === P.group ? "selected" : ""}>${g.name} · ${nodesIn(g.id).length} nodes</option>`)}</select></div><div class="grid g2"><div class="field"><label>Spread</label><select class="input"><option ${P.spread === "node" ? "selected" : ""}>One per node first</option><option>Across zone label</option><option ${P.spread === "none" ? "selected" : ""}>Pack (fill nodes)</option></select></div><div class="field"><label>Max per node</label><input class="input" type="number" value="${P.maxPerNode}"></div></div>` : `<div class="field"><label>Nodes</label><select class="input" multiple>${D.nodes.filter((n) => n.cluster === c.id).map((n) => `<option ${P.nodes.includes(n.id) ? "selected" : ""}>${n.name}</option>`)}</select></div>`}
        <div class="field"><label>Constraints</label><div class="row wrap" style="gap:6px">${P.constraints.map((x) => `<span class="tok mono">${esc(x)}<button aria-label="Remove">${ic("x")}</button></span>`).join("")}<button class="btn sm">${ic("plus")}Add</button></div></div>
        <div class="field"><label>Resources per replica</label><div class="grid g2"><input class="input" value="2 vCPU" aria-label="CPU"><input class="input" value="4 GB" aria-label="Memory"></div></div>`, { icon: "tag" })}
      ${card("Update policy", `<div class="grid g2"><div class="field"><label>Parallel</label><input class="input" type="number" value="${P.update.parallel}"></div><div class="field"><label>Delay</label><input class="input" value="${P.update.delay}"></div></div><div class="field"><label>Order</label><select class="input"><option ${P.update.order === "start-first" ? "selected" : ""}>start-first (zero downtime)</option><option ${P.update.order === "stop-first" ? "selected" : ""}>stop-first</option></select></div><div class="field" style="margin:0"><label>On failure</label><select class="input"><option>rollback</option><option>pause</option><option>continue</option></select></div>`, { icon: "restart" })}
      ${card("Failover", `<div class="setrow"><div class="grow"><b>Reschedule when a node goes down</b><p>Move replicas to healthy nodes in the group after 60s.</p></div><button class="switch ${byGroup ? "on" : ""}" role="switch" aria-label="Failover"></button></div>`, { icon: "shield" })}</div></div>`;
    const inp = b.querySelector("#reps");
    const set = (v) => { inp.value = Math.max(0, v); draw(+inp.value); };
    b.querySelector("#up").onclick = () => byGroup && set(+inp.value + 1);
    b.querySelector("#dn").onclick = () => byGroup && set(+inp.value - 1);
    inp.oninput = () => draw(+inp.value || 0);
    draw(byGroup ? P.replicas : P.nodes.length);
  }

  function serviceSettings(b, s, c) {
    const src = { container: `<div class="field"><label>Image</label><input class="input mono" value="${esc(s.image)}"></div><div class="grid g2"><div class="field"><label>Registry credentials</label><select class="input"><option>ghcr.io (acme-bot)</option><option>none</option></select></div><div class="field"><label>Watch tag</label><select class="input"><option>Off</option><option>Notify</option><option>Auto-deploy</option></select></div></div>`,
      stack: `<div id="cmp"></div>`,
      daemon: `<div class="field"><label>Install</label><input class="input mono" value="${esc(s.image)}"></div><div class="field"><label>ExecStart</label><input class="input mono" value="/usr/lib/postgresql/17/bin/postgres -D /var/lib/postgresql/17/main"></div><div class="grid g2"><div class="field"><label>Run as user ${info("Per-app users", "<p>Each native app runs as its own system user with no login shell, so one app cannot read another's files.</p>")}</label><input class="input mono" value="${s.user || "app"}"></div><div class="field"><label>Restart</label><select class="input"><option>on-failure</option><option>always</option><option>no</option></select></div></div>`,
      winsvc: `<div class="field"><label>Executable</label><input class="input mono" value="C:\\Services\\ErpSync\\ErpSync.exe"></div><div class="grid g2"><div class="field"><label>Log on as</label><input class="input mono" value="${esc(s.user || "NT SERVICE\\" + s.name)}"></div><div class="field"><label>Startup type</label><select class="input"><option>Automatic (delayed)</option><option>Automatic</option><option>Manual</option></select></div></div><div class="field"><label>Recovery</label><select class="input"><option>Restart after 1 min, 3 tries</option><option>Take no action</option></select></div>` }[s.kind];
    b.innerHTML = `<div class="split"><div class="col">${card("Source", src, { icon: "box" })}${card("Logging", `<div class="setrow"><div class="grow"><b>Ingest console output</b><p>Send this service&#39;s stdout/stderr (or journal / event log) to Forge logging.</p></div><select class="input"><option>Inherit instance default (on)</option><option>On</option><option>Off</option></select></div><div class="setrow"><div class="grow"><b>Minimum level</b><p>Drop lines below this level at ingest.</p></div><select class="input"><option>Debug</option><option selected>Information</option><option>Warning</option></select></div><div class="setrow"><div class="grow"><b>Structured events</b><p>Ingest key for Serilog <span class="mono">WriteTo.Seq</span> or CLEF over HTTP.</p></div><button class="btn sm" data-toast="Ingest key created (shown once)">${ic("key")}Create key</button></div><div class="setrow"><div class="grow"><b>Multiline</b><p>Join stack traces into one event.</p></div><button class="switch on" role="switch" aria-label="Multiline"></button></div>`, { icon: "logs" })}${card("Health check", `<div class="grid g3"><div class="field"><label>Type</label><select class="input"><option>HTTP</option><option>TCP</option><option>Command</option><option>Process running</option></select></div><div class="field"><label>Path</label><input class="input mono" value="/health"></div><div class="field"><label>Interval</label><input class="input" value="10s"></div></div>`, { icon: "activity" })}</div>
      <div class="col">${card("Deploy triggers", `<div class="setrow"><div class="grow"><b>Auto-deploy on git push</b><p>Branch <span class="mono">main</span></p></div><button class="switch ${s.source === "git" ? "on" : ""}" role="switch" aria-label="Auto-deploy"></button></div><div class="setrow"><div class="grow"><b>Deploy webhook</b><p class="mono xs">POST /hooks/deploy/••••a91f</p></div><button class="btn sm" aria-label="Copy">${ic("copy")}</button></div>`, { icon: "zap" })}
      ${card("Danger zone", `<div class="setrow"><div class="grow"><b>Move to another environment</b></div><button class="btn sm">Move…</button></div>${s.kind === "container" ? `<div class="setrow"><div class="grow"><b>Convert to compose stack</b></div><button class="btn sm" data-toast="Converted">Convert</button></div>` : ""}<div class="setrow"><div class="grow"><b>Delete service</b><p>Volumes are kept unless you choose otherwise.</p></div><button class="btn sm danger" data-confirm="Delete ${s.name}|This stops and removes ${s.name}.|Delete|danger">Delete</button></div>`, { icon: "alert" })}
      <button class="btn pri" data-toast="Saved; deploy to apply">Save changes</button></div></div>`;
    const cmp = b.querySelector("#cmp");
    if (cmp) U.editor(cmp, { value: "services:\n  grafana:\n    image: grafana/grafana:11.2.0\n    ports: [\"3000\"]\n  loki:\n    image: grafana/loki:3.1.0\n  promtail:\n    image: grafana/promtail:3.1.0\n", file: "compose.yml", height: 260 });
  }

  function deployDrawer(s) {
    drawer(`Deploy ${s.name}`, `<div class="field"><label>What to deploy</label>${[["Latest from main", "main@8f3c1a2 · feat: new checkout flow"], ["Specific version", "tag, commit or digest"], ["Redeploy current", s.version]].map(([t, d], i) => `<div class="pick ${i === 0 ? "on" : ""}" data-group="dv" style="margin-bottom:6px">${ic(i === 0 ? "git" : i === 1 ? "box" : "restart")}<div><b>${t}</b><p class="mono">${esc(d)}</p></div></div>`).join("")}</div>
      <div class="field"><label>Changes since ${s.version}</label><div class="card bd sm"><div>${ic("git")} <span class="mono">8f3c1a2</span> feat: new checkout flow</div><div>${ic("git")} <span class="mono">77de210</span> chore: bump deps</div></div></div>
      <div class="field"><label>Plan</label><ol class="sm muted" style="margin:0;padding-left:18px"><li>Run <b>migrations</b> once</li><li>Pull the image on ${new Set(s.nodes).size} node(s)</li><li>Rolling update: ${s.placement.update.parallel} at a time, ${s.placement.update.order}</li><li>Wait for health (60s), roll back if unhealthy</li></ol></div>${envOf(s.env).protected ? hint("Protected environment: this deploy waits for one approval.", "warn", "lock") : ""}`,
      `<button class="btn" data-close>Cancel</button><button class="btn pri" data-close data-toast="Deploy job j-9922 started">${ic("rocket")}Deploy</button>`, envPath(s.env));
  }

  /* ---------- New service wizard ---------- */
  pages["new-service"] = () => {
    const p = shell({ nav: "services", crumbs: [["Services", "services.html"], ["New service"]] });
    const st = { step: 0, kind: qs("k") || "container", env: qs("env") || "e9", db: "container" };
    const KINDS = [["container", "box", "Container image", "Any image from a registry."], ["stack", "stack", "Compose stack", "A docker-compose.yml with several services."], ["git", "git", "From a Git repo", "Build from a Dockerfile on push."], ["database", "db", "Database", "PostgreSQL, Redis, MariaDB… as a container or installed natively."], ["daemon", "daemon", "Linux daemon", "A systemd service with its own user."], ["winsvc", "win", "Windows service", "An .exe or IIS site on a Windows node."]];
    const STEPS = ["Type", "Where", "Configure", "Review"];
    const grouped = () => ["container", "stack", "git"].includes(st.kind) || (st.kind === "database" && st.db === "container");
    const draw = () => {
      const e = envOf(st.env), c = clusterOf(e.cluster);
      const body = [
        () => `<div class="typegrid">${KINDS.map(([k, i, t, d]) => `<div class="pick ${st.kind === k ? "on" : ""}" data-k="${k}" tabindex="0">${tile("", { container: "#1f6fc4", stack: "#7048c8", git: "#c05a14", database: "#16865f", daemon: "#0f8a8a", winsvc: "#3f55c6" }[k], i)}<div><b>${t}</b><p>${d}</p></div></div>`).join("")}</div>`,
        () => `<div class="grid g2"><div class="field"><label>Project / environment</label><select class="input" id="envsel">${D.envs.map((x) => `<option value="${x.id}" ${x.id === st.env ? "selected" : ""}>${envPath(x.id)}</option>`)}</select></div><div class="field"><label>Name</label><input class="input" value="${st.kind === "database" ? "postgres" : st.kind === "winsvc" ? "report-service" : "api"}"><span class="help">Also its DNS name inside the environment.</span></div></div>
          ${st.kind === "database" ? `<div class="field"><label>Run the database as</label><div class="grid g2"><div class="pick ${st.db === "container" ? "on" : ""}" data-db="container">${ic("box")}<div><b>Container</b><p>Image + volume, placed on a node group.</p></div></div><div class="pick ${st.db === "native" ? "on" : ""}" data-db="native">${ic("daemon")}<div><b>Installed by Forge</b><p>apt package, own user, systemd, on chosen nodes.</p></div></div></div></div>` : ""}
          ${hint(`${e.name} runs on <b>${c.name}</b> ${modeBadge(c.mode)}. ${grouped() ? `Pick a node group; the ${scheduler(c)} places the replicas.` : "Pick the node(s) to install on."}`, "", "info")}
          ${grouped() ? `<div class="grid g3 mt">${groupsIn(c.id).map((g, i) => `<div class="pick ${i === 0 ? "on" : ""}" data-group="grp" style="border-top:3px solid ${g.color}">${ic("tag")}<div><b>${g.name}</b><p>${g.purpose}</p><p>${nodesIn(g.id).map((n) => n.name).join(", ")}</p></div></div>`).join("")}</div><div class="grid g3 mt"><div class="field"><label>Replicas</label><input class="input" type="number" value="${st.kind === "database" ? 1 : 2}"></div><div class="field"><label>Spread</label><select class="input"><option>One per node first</option><option>Across zones</option><option>Pack</option></select></div><div class="field"><label>Max per node</label><input class="input" type="number" value="1"></div></div>`
          : `<div class="grid g3 mt">${D.nodes.filter((n) => n.cluster === c.id).map((n, i) => `<div class="pick ${i === 0 ? "on" : ""}" data-multi>${osIcon(n)}<div><b>${n.name}</b> ${grpChip(n.group)}<p>${n.os} · CPU ${n.cpu}%</p></div></div>`).join("")}</div>`}
          ${st.kind === "winsvc" && !D.nodes.some((n) => n.cluster === c.id && n.osk === "windows") ? hint("This cluster has no Windows node. Pick an ERP Bridge environment.", "bad", "alert") : ""}`,
        () => ({
          container: `<div class="grid g2"><div class="field"><label>Image</label><input class="input mono" value="ghcr.io/workpilot/api:3.5.0"><span class="help">${ic("check")} Found · 92 MB · linux/amd64</span></div><div class="field"><label>Port</label><input class="input mono" value="8080"></div><div class="field"><label>Public domain</label><input class="input" placeholder="api.example.com"></div><div class="field"><label>Volume</label><input class="input mono" placeholder="name:/path"></div></div><div class="field"><label>Variables</label>${varRows([["APP_ENV", e.name], ["DATABASE_URL", "${{ postgres.url }}", true]])}<span class="help">Reference another service with <span class="mono">\${{ service.key }}</span>.</span></div>`,
          stack: `<div id="cmp"></div>`,
          git: `<div class="grid g2"><div class="field"><label>Repository</label><input class="input mono" value="github.com/workpilot/api"></div><div class="field"><label>Branch</label><input class="input mono" value="main"></div><div class="field"><label>Build</label><select class="input"><option>Dockerfile</option><option>Auto-detect</option></select></div><div class="field"><label>Build on</label><select class="input"><option>Any node in group app</option></select></div></div>`,
          database: st.db === "container" ? `<div class="grid g2"><div class="field"><label>Engine</label><select class="input"><option>PostgreSQL 17</option><option>Redis 7.4</option><option>MariaDB 11</option></select></div><div class="field"><label>Volume size</label><input class="input" value="50 GB"></div></div><div class="setrow"><div class="grow"><b>Backups</b><p>Hourly WAL, daily base backup to RustFS.</p></div><button class="switch on" role="switch" aria-label="Backups"></button></div>` : `<div class="grid g2"><div class="field"><label>Package</label><select class="input"><option>postgresql-17 (apt)</option><option>redis-server (apt)</option></select></div><div class="field"><label>Run as user</label><input class="input mono" value="postgres"></div><div class="field"><label>Data directory</label><input class="input mono" value="/var/lib/postgresql/17/main"></div><div class="field"><label>Listen</label><input class="input mono" value="forge-mesh only"></div></div>`,
          daemon: `<div class="grid g2"><div class="field"><label>Install from</label><select class="input"><option>Upload artifact (.tar.gz)</option><option>apt package</option><option>URL</option></select></div><div class="field"><label>Run as user</label><input class="input mono" value="api"></div></div><div class="field"><label>ExecStart</label><input class="input mono" value="/opt/api/bin/server --port 8080"></div>`,
          winsvc: `<div class="grid g2"><div class="field"><label>Artifact</label><input class="input" type="file"></div><div class="field"><label>Executable</label><input class="input mono" value="C:\\Services\\Report\\Report.exe"></div><div class="field"><label>Log on as</label><input class="input mono" value="NT SERVICE\\report-service"></div><div class="field"><label>Startup</label><select class="input"><option>Automatic (delayed)</option></select></div></div>`,
        }[st.kind]),
        () => `<div class="yamlsplit"><div id="rv"></div>${card("Forge will run", `<div class="codebox">${grouped() ? (c.mode === "swarm" ? "docker service create --name api \\\n  --replicas 2 --constraint node.labels.role==app \\\n  --update-order start-first ghcr.io/…" : "# Forge scheduler picks lab-l and lab-m\nlab-l: docker run -d --name api.1 --network forge-net-… ghcr.io/…\nlab-m: docker run -d --name api.2 --network forge-net-… ghcr.io/…") : st.kind === "winsvc" ? 'sc.exe create report-service binPath= "C:\\Services\\…"' : "useradd -r -s /usr/sbin/nologin api\napt-get install -y postgresql-17\nsystemctl enable --now postgresql"}</div><div class="setrow mt"><div class="grow"><b>Deploy now</b></div><button class="switch on" role="switch" aria-label="Deploy now"></button></div>`, { icon: "terminal" })}</div>`,
      ][st.step]();
      const SUB = ["What it runs", grouped() ? "Group & replicas" : "Node(s)", "Image, ports, vars", "Plan & YAML"];
      const kl = KINDS.find((k) => k[0] === st.kind);
      const GUIDE = {
        container: ["Pulled on each chosen node and run with the docker CLI.", "Placed on a node group with replicas and spread.", "Rolling updates with health checks and automatic rollback."],
        stack: ["Paste or link a compose file; each compose service becomes a Forge service.", "Volumes and networks are created per environment.", "Swarm: docker stack deploy. Native: Forge schedules each service."],
        git: ["Builds from a Dockerfile on a node in the group.", "Pushes to your registry, then deploys like an image.", "Optional auto-deploy on every push."],
        database: ["Run as a container with a volume, or let Forge install the package natively.", "Credentials are generated and stored as secrets.", "Backups to RustFS or any S3 bucket."],
        daemon: ["Installed on the nodes you choose, as a systemd unit.", "Runs as its own system user without a login shell.", "Logs come from journald."],
        winsvc: ["Registered with the Windows service manager on a Windows node.", "Runs as a virtual service account by default.", "Logs come from the Windows event log."],
      }[st.kind];
      p.innerHTML = `${phead("New service", `${e.name ? esc(envPath(st.env)) : ""} · ${modeBadge(c.mode)}`, `<a class="btn" href="templates.html">${ic("grid")}Browse templates</a>`)}<div class="steps2">${STEPS.map((x, i) => `<div class="st2 ${i === st.step ? "on" : i < st.step ? "done" : ""}"><span class="n">${i < st.step ? "✓" : i + 1}</span><div><b>${x}</b><small>${SUB[i]}</small></div></div>`).join("")}</div>
        <div class="wiz"><div class="card bd">${body}</div><aside class="wiz-side"><div class="card"><div class="row">${tile("", "#1f6fc4", kl[1])}<div><b>${kl[2]}</b><div class="xs faint">${grouped() ? "placed on a node group" : "placed on nodes"}</div></div></div><ul>${GUIDE.map((g) => `<li>${g}</li>`).join("")}</ul><hr style="border:0;border-top:1px solid var(--line);margin:14px 0"><dl class="dl sm"><dt>Environment</dt><dd>${esc(envPath(st.env))}</dd><dt>Cluster</dt><dd>${c.name}</dd><dt>Scheduler</dt><dd>${scheduler(c)}</dd></dl></div></aside></div>
        <div class="wizfoot"><a class="btn" href="services.html">Cancel</a><span class="grow sm muted hide-phone">Step ${st.step + 1} of 4</span>${st.step ? `<button class="btn" id="bk">${ic("left")}Back</button>` : ""}<button class="btn pri" id="nx">${st.step === 3 ? `${ic("rocket")}Create & deploy` : `Continue ${ic("right")}`}</button></div>`;
      p.querySelectorAll("[data-k]").forEach((x) => (x.onclick = () => { st.kind = x.dataset.k; draw(); }));
      p.querySelectorAll("[data-db]").forEach((x) => (x.onclick = () => { st.db = x.dataset.db; draw(); }));
      const es = p.querySelector("#envsel"); if (es) es.onchange = () => { st.env = es.value; draw(); };
      const cmp = p.querySelector("#cmp"); if (cmp) U.editor(cmp, { value: "services:\n  app:\n    image: ghcr.io/acme/app:1.0\n    ports: [\"8080\"]\n  db:\n    image: postgres:17\n    volumes: [db:/var/lib/postgresql/data]\nvolumes:\n  db: {}\n", file: "compose.yml", height: 300 });
      const rv = p.querySelector("#rv"); if (rv) U.editor(rv, { value: `api:\n  type: ${grouped() ? "container" : st.kind}\n  image: ghcr.io/workpilot/api:3.5.0\n  port: 8080\n  placement:\n${grouped() ? "    group: app\n    replicas: 2\n    spread: node\n    max_per_node: 1\n" : "    nodes: [lab-o]\n"}  update: { parallel: 1, order: start-first, on_failure: rollback }\n`, file: "api.yml", height: 300 });
      p.querySelector("#nx").onclick = () => { if (st.step === 3) { toast("Service created; deploy job started"); setTimeout(() => (location.href = "service.html?id=w9#logs"), 700); } else { st.step++; draw(); } };
      const bk = p.querySelector("#bk"); if (bk) bk.onclick = () => { st.step--; draw(); };
    };
    draw();
  };

  /* ---------- Templates ---------- */
  pages.templates = () => {
    const p = shell({ nav: "templates", crumbs: [["Templates"]] });
    const cats = ["All", ...new Set(D.templates.map((t) => t.cat))];
    let cat = "All";
    const CATI = { Database: "db", Monitoring: "activity", Apps: "grid", Developer: "git", Storage: "hdd", Windows: "win" };
    const VER = { "t-pg": "17.2", "t-redis": "7.4", "t-mysql": "11.4", "t-ch": "24.8", "t-graf": "11.2", "t-uk": "1.23", "t-ne": "1.8.2", "t-wiki": "2.5", "t-gitea": "1.22", "t-runner": "17.4", "t-minio": "1.0", "t-iis": "10", "t-winsvc": "—", "t-n8n": "1.64" };
    p.innerHTML = `${phead("Templates", "Ready-made services and whole stacks with good defaults. Everything you deploy becomes a normal service you can edit.", `<button class="btn">${ic("upload")}Import template</button><a class="btn" href="new-project.html#yaml">${ic("file")}From forge.yml</a>`)}
      <div class="secth"><h2>Full stacks</h2><span class="sm muted">A whole project in one go: services, volumes, variables and placement</span></div>
      <div class="feat">
        <div class="feat-card"><div class="row"><span class="tile" style="--c:#fff;background:rgba(255,255,255,.18);color:#fff">${ic("stack")}</span><div><b style="font-size:15px">Web app stack</b><div class="xs" style="opacity:.8">like WorkPilot · 7 services</div></div></div><p>API, UI, worker and scheduler on the <b>app</b> group; PostgreSQL, Redis and RustFS on the <b>data</b> group.</p><div class="chips2"><span>api ×2</span><span>ui ×2</span><span>worker ×2</span><span>postgres</span><span>redis</span><span>rustfs</span></div><a class="btn sm" href="new-project.html">Use this stack ${ic("right")}</a></div>
        <div class="feat-card alt"><div class="row"><span class="tile" style="--c:#fff;background:rgba(255,255,255,.18);color:#fff">${ic("activity")}</span><div><b style="font-size:15px">Observability</b><div class="xs" style="opacity:.8">4 services</div></div></div><p>Grafana, Loki, Prometheus and node_exporter on every node as a daemon.</p><div class="chips2"><span>grafana</span><span>loki</span><span>prometheus</span><span>node_exporter (daemon)</span></div><button class="btn sm" data-toast="Stack plan opened">Use this stack ${ic("right")}</button></div>
        <div class="feat-card alt2"><div class="row"><span class="tile" style="--c:#fff;background:rgba(255,255,255,.18);color:#fff">${ic("win")}</span><div><b style="font-size:15px">.NET on Windows</b><div class="xs" style="opacity:.8">3 services</div></div></div><p>An IIS site, a background Windows service and SQL connection settings.</p><div class="chips2"><span>IIS site</span><span>worker service</span><span>secrets</span></div><button class="btn sm" data-toast="Stack plan opened">Use this stack ${ic("right")}</button></div>
      </div>
      <div class="secth"><h2>Catalogue</h2><span class="sm muted" id="tcount"></span></div>
      <div class="card mb"><div class="fbar" style="border-radius:var(--r)"><label class="fsearch">${ic("search")}<input id="tq" placeholder="Search templates" data-q></label><div class="qseg" id="tc"></div><span class="grow"></span><select class="input fsel" id="tk"><option value="">Any type</option>${Object.entries(KIND).map(([k, v]) => `<option value="${k}">${v.label}</option>`)}</select></div></div><div id="tl" class="grid gauto"></div>`;
    const draw = () => {
      const q = p.querySelector("#tq").value.toLowerCase(), k = p.querySelector("#tk").value;
      p.querySelector("#tc").innerHTML = cats.map((c) => `<button class="${c === cat ? "on" : ""}" data-c="${c}">${c === "All" ? "" : ic(CATI[c])}${c}<span class="c">${c === "All" ? D.templates.length : D.templates.filter((t) => t.cat === c).length}</span></button>`).join("");
      const ts = D.templates.filter((t) => (cat === "All" || t.cat === cat) && (!k || t.kinds.includes(k)) && (t.name + t.desc).toLowerCase().includes(q));
      p.querySelector("#tcount").textContent = `${ts.length} of ${D.templates.length}`;
      p.querySelector("#tl").innerHTML = ts.map((t) => `<article class="card click tpl" data-t="${t.id}" tabindex="0"><div class="row" style="gap:12px">${tile(t.name[0], t.color)}<div class="grow"><h4>${t.name}</h4><div class="stats"><span>${ic(CATI[t.cat])}${t.cat}</span><span>${ic("tag")}v${VER[t.id]}</span><span>${ic("download")}${t.installs}</span></div></div>${t.installs > 30 ? '<span class="badge b-acc">popular</span>' : ""}</div><p>${t.desc}</p><div class="foot">${t.kinds.map(kind).join("")}<button class="btn sm pri go" data-drawer-test>${ic("rocket")}Deploy</button></div></article>`).join("") || `<div class="card" style="grid-column:1/-1">${empty("search", "No templates match", "Try another category or type.")}</div>`;
    };
    p.addEventListener("keydown", (e) => { if (e.key === "Enter" && e.target.matches(".tpl")) e.target.click(); });
    p.addEventListener("click", (e) => {
      const c = e.target.closest("[data-c]"); if (c) { cat = c.dataset.c; draw(); }
      const t = e.target.closest("[data-t]");
      if (t) { const tp = D.templates.find((x) => x.id === t.dataset.t); drawer(`Deploy ${tp.name}`, `<div class="row mb">${tile(tp.name[0], tp.color)}<div class="sm muted">${tp.desc}</div></div><div class="field"><label>Environment</label><select class="input">${D.envs.map((x) => `<option>${envPath(x.id)}</option>`)}</select></div><div class="field"><label>Name</label><input class="input" value="${tp.name.toLowerCase().split(" ")[0]}"></div>${tp.cat === "Database" ? `<div class="field"><label>Run as</label><div class="seg" style="width:100%"><button class="on" style="flex:1">Container</button><button style="flex:1">Installed natively</button></div></div><div class="field"><label>Node group</label><select class="input"><option>data</option><option>app</option></select></div><div class="setrow"><div class="grow"><b>Daily backup</b></div><button class="switch on" role="switch" aria-label="Backup"></button></div>` : `<div class="field"><label>Node group</label><select class="input"><option>app</option><option>data</option></select></div>`}`, `<button class="btn" data-close>Cancel</button><button class="btn pri" data-close data-toast="${tp.name} deploying">${ic("rocket")}Deploy</button>`, tp.cat); }
    });
    p.querySelector("#tq").oninput = draw;
    p.querySelector("#tk").onchange = draw;
    draw();
  };

  /* ---------- Clusters ---------- */
  pages.clusters = () => {
    const p = shell({ nav: "clusters", crumbs: [["Clusters"]] });
    p.innerHTML = `${phead("Clusters", "Sets of nodes, split into node groups. Each environment targets one cluster.", `<a class="btn pri" href="new-cluster.html">${ic("plus")}New cluster</a>`, TIP.mode)}
      <div class="grid gauto">${D.clusters.map((c) => { const ns = D.nodes.filter((n) => n.cluster === c.id); const envs = D.envs.filter((e) => e.cluster === c.id); const ss = D.services.filter((s) => envs.some((e) => e.id === s.env)); return `<a class="card click" href="cluster.html?id=${c.id}" style="color:inherit;text-decoration:none"><div class="hd"><span class="hd-ic">${ic("cluster")}</span><b>${c.name}</b><div class="r">${modeBadge(c.mode)}</div></div><div class="bd"><p class="sm muted" style="margin-top:0">${c.desc}</p><div class="grid g3" style="text-align:center"><div><div style="font-size:20px;font-weight:700">${ns.length}</div><div class="xs faint">nodes</div></div><div><div style="font-size:20px;font-weight:700">${envs.length}</div><div class="xs faint">environments</div></div><div><div style="font-size:20px;font-weight:700">${ss.length}</div><div class="xs faint">services</div></div></div><div class="col mt" style="gap:6px">${groupsIn(c.id).map((g) => `<div class="row sm">${grpChip(g.id)}<span class="grow faint xs trunc">${esc(g.purpose)}</span>${nodesIn(g.id).map((n) => `<span class="dot t-${n.status === "online" ? "ok" : n.status === "degraded" ? "warn" : "bad"}" title="${n.name}"></span>`).join("")}</div>`).join("")}</div></div><div class="pager"><span class="sm muted">${scheduler(c)}</span></div></a>`; }).join("")}</div>`;
  };

  /* New cluster: a full page (mode details, groups, nodes, networking, scheduling) */
  pages["new-cluster"] = () => {
    const p = shell({ nav: "clusters", crumbs: [["Clusters", "clusters.html"], ["New cluster"]] });
    const free = D.nodes.filter((n) => n.cluster === "c-lab" || n.id === "n10");
    let mode = "native";
    const groups = [["app", "Web, API and workers", "role=app"], ["data", "Databases and stateful services", "role=data, ssd"]];
    const draw = () => {
      p.innerHTML = `${phead("New cluster", "Choose how services are scheduled, split nodes into groups, then add nodes.", "", TIP.mode)}
      <div class="split"><div class="col">
        ${card("1. Name", `<div class="grid g2"><div class="field"><label>Cluster name</label><input class="input" value="prod-us"></div><div class="field"><label>Region / site</label><input class="input" value="us-east"></div></div>`)}
        ${card("2. Scheduling mode", `<div class="grid g2"><div class="pick ${mode === "native" ? "on" : ""}" data-mode="native">${tile("", "#0f8a8a", "server")}<div><b>Native</b> <span class="badge b-teal">recommended</span><p>Forge schedules everything through its agents. No Swarm needed.</p><ul><li>Replicas, node groups, spread, max per node</li><li>Rolling updates, health checks, rollback</li><li>Failover to healthy nodes in the group</li><li>Containers via <span class="mono">docker run</span>, plus Linux daemons and Windows services</li><li>Windows and Linux nodes in one cluster</li><li>Can be migrated to Swarm later</li></ul></div></div><div class="pick ${mode === "swarm" ? "on" : ""}" data-mode="swarm">${tile("", "#1f6fc4", "whale")}<div><b>Swarm</b><p>Forge sets up Docker Swarm; Docker schedules the containers.</p><ul><li>Same placement controls, run with <span class="mono">docker service</span></li><li>Swarm overlay networks and routing mesh</li><li>Needs 1, 3 or 5 managers</li><li>Linux nodes with Docker only</li><li>Daemons still run natively next to it</li><li class="t-bad">Cannot be migrated back to native</li></ul></div></div></div>`, { tip: TIP.mode })}
        ${card("3. Node groups", `<div class="tscroll"><table class="t dense"><thead><tr><th>Group</th><th>Purpose</th><th>Labels</th><th></th></tr></thead><tbody>${groups.map(([g, d, l]) => `<tr><td data-label="Group"><input class="input mono" value="${g}" style="width:110px"></td><td data-label="Purpose"><input class="input" value="${d}" style="width:100%"></td><td data-label="Labels"><input class="input mono" value="${l}" style="width:100%"></td><td data-label=""><button class="btn sm ghost" aria-label="Remove">${ic("trash")}</button></td></tr>`).join("")}</tbody></table></div><button class="btn sm mt" id="addg">${ic("plus")}Add group</button>`, { tip: TIP.groups })}
        ${card("4. Nodes", `${hint("Pick enrolled nodes and assign each to a group, or add new ones after creating the cluster.", "", "info")}<div class="grid g2 mt">${free.map((n) => `<div class="pick" data-multi>${osIcon(n)}<div class="grow"><b>${n.name}</b> ${badge(n.status)}<p>${n.os} · ${n.cores} cores · ${n.ram} GB</p></div><select class="input fsel" onclick="event.stopPropagation()"><option>app</option><option>data</option></select></div>`).join("")}</div>${mode === "swarm" ? `<div class="field mt"><label>Managers</label><select class="input"><option>3 managers (tolerates 1 failure)</option><option>1 manager</option><option>5 managers</option></select></div>` : ""}`)}
        ${card("5. Networking & defaults", `<div class="setrow"><div class="grow"><b>forge-mesh</b><p>Encrypted WireGuard network between all nodes (recommended).</p></div><button class="switch on" role="switch" aria-label="Mesh"></button></div><div class="setrow"><div class="grow"><b>Service subnet</b><p>${mode === "swarm" ? "Overlay networks per environment" : "Bridge per environment on each node, routed over the mesh"}</p></div><input class="input mono" value="10.30.0.0/16"></div><div class="setrow"><div class="grow"><b>Default spread</b></div><select class="input"><option>One per node first</option><option>Pack</option></select></div><div class="setrow"><div class="grow"><b>Failover after</b><p>Move replicas off a node that stops reporting.</p></div><select class="input"><option>60 seconds</option><option>5 minutes</option><option>Never</option></select></div>`, { tip: TIP.nets })}
      </div><div class="col" style="position:sticky;top:76px">${card("Summary", `<dl class="dl"><dt>Mode</dt><dd>${modeBadge(mode)}</dd><dt>Scheduler</dt><dd>${mode === "swarm" ? "Docker Swarm" : "Forge"}</dd><dt>Groups</dt><dd>${groups.map(([g]) => `<span class="badge b-line">${g}</span>`).join(" ")}</dd><dt>Network</dt><dd>forge-mesh · 10.30.0.0/16</dd></dl><div class="mt" id="cy"></div><div class="row mt"><a class="btn grow" href="clusters.html">Cancel</a><button class="btn pri grow" id="mk">Create cluster</button></div>`, { icon: "eye" })}</div></div>`;
      p.querySelectorAll("[data-mode]").forEach((x) => (x.onclick = () => { mode = x.dataset.mode; draw(); }));
      p.querySelector("#addg").onclick = () => { groups.push(["edge", "Ingress nodes with public IPs", "role=edge"]); draw(); };
      p.querySelector("#mk").onclick = () => { toast("Cluster created; joining nodes"); setTimeout(() => (location.href = "cluster.html?id=c-wp"), 700); };
      U.editor(p.querySelector("#cy"), { value: `cluster: prod-us\nmode: ${mode}\ngroups:\n${groups.map(([g, , l]) => `  ${g}: { labels: [${l}] }`).join("\n")}\nnetwork:\n  mesh: true\n  subnet: 10.30.0.0/16\n`, file: "cluster.yml", height: 200 });
    };
    draw();
  };

  pages.cluster = () => {
    const c = clusterOf(qs("id") || "c-wp");
    const ns = D.nodes.filter((n) => n.cluster === c.id);
    const envs = D.envs.filter((e) => e.cluster === c.id);
    const ss = D.services.filter((s) => envs.some((e) => e.id === s.env));
    const gs = groupsIn(c.id);
    const p = shell({ nav: "clusters", crumbs: [["Clusters", "clusters.html"], [c.name]] });
    p.innerHTML = `${phead(`${c.name} ${modeBadge(c.mode)}`, `${c.desc} · ${scheduler(c)}`, `<button class="btn" onclick="UI.addNode()" data-drawer-test>${ic("plus")}Add node</button><button class="btn" data-confirm="Upgrade agents|Upgrade the agent on ${ns.length} nodes, one at a time?|Upgrade">${ic("download")}Upgrade agents</button>`, TIP.mode)}
      <div class="grid g4 mb">${kpi("Nodes", ns.length, `${gs.length} groups · ${ns.filter((n) => n.status === "online").length} online`, "server")}${kpi("CPU", Math.round(ns.reduce((a, n) => a + n.cpu, 0) / ns.length) + "%", ns.reduce((a, n) => a + n.cores, 0) + " cores", "activity")}${kpi("Memory", Math.round(ns.reduce((a, n) => a + n.mem, 0) / ns.length) + "%", ns.reduce((a, n) => a + n.ram, 0) + " GB", "db")}${kpi("Services", ss.length, `${envs.length} environments`, "box")}</div><div id="ct"></div>`;
    tabs("#ct", [
      { id: "topology", label: "Topology", icon: "cluster", render: (b) => { b.innerHTML = placementMap(ss, c); } },
      { id: "groups", label: "Node groups", icon: "tag", count: gs.length, render: (b) => { b.innerHTML = `<div class="row mb"><span class="grow muted sm">Containers are placed on groups; daemons on nodes. ${info(...TIP.groups)}</span><button class="btn pri sm" id="ag" data-drawer-test>${ic("plus")}Add group</button></div><div class="grid gauto">${gs.map((g) => { const gn = nodesIn(g.id); const gsv = ss.filter((s) => s.group === g.id); return `<section class="card grpcard" style="--c:${g.color}"><div class="hd">${grpChip(g.id)}<div class="r">${g.labels.map((l) => `<span class="badge b-line mono">${l}</span>`).join("")}</div></div><div class="bd"><p class="sm muted" style="margin-top:0">${esc(g.purpose)}</p><h3>Nodes</h3>${gn.map((n) => `<a class="row" style="padding:5px 0;color:inherit" href="node.html?id=${n.id}">${osIcon(n)}<span class="grow">${n.name}</span><span style="width:110px">${bar(n.cpu)}</span>${badge(n.status)}</a>`).join("")}<h3 class="mt">Services</h3><div class="row wrap" style="gap:4px;margin-top:6px">${gsv.map((s) => `<a class="badge b-acc" href="${svcHref(s)}">${esc(s.name)} · ${envOf(s.env).name} ×${s.replicas[1]}</a>`).join("") || '<span class="xs faint">none yet</span>'}</div></div><div class="pager"><span class="sm muted">${gn.reduce((a, n) => a + n.cores, 0)} cores · ${gn.reduce((a, n) => a + n.ram, 0)} GB</span><span class="grow"></span><button class="btn sm" data-toast="Drain group queued">Drain</button></div></section>`; }).join("")}</div>`; b.querySelector("#ag").onclick = () => drawer("Add node group", `<div class="field"><label>Name</label><input class="input mono" placeholder="edge"></div><div class="field"><label>Purpose</label><input class="input" placeholder="Ingress nodes with public IPs"></div><div class="field"><label>Labels</label><input class="input mono" placeholder="role=edge"><span class="help">Added to every node in the group; usable in placement constraints.</span></div><div class="field"><label>Nodes</label><select class="input" multiple>${ns.map((n) => `<option>${n.name}</option>`)}</select></div>`, `<button class="btn" data-close>Cancel</button><button class="btn pri" data-close data-toast="Group created">Create</button>`, c.name); } },
      { id: "nodes", label: "Nodes", icon: "server", count: ns.length, render: (b) => nodesTable(b, ns, true) },
      { id: "services", label: "Services", icon: "box", count: ss.length, render: (b) => svcTable(b, ss) },
      { id: "scheduling", label: "Scheduling", icon: "scale", render: (b) => { b.innerHTML = `<div class="grid g2">${card("Defaults", `<div class="setrow"><div class="grow"><b>Scheduler</b><p>${c.mode === "swarm" ? "Docker Swarm decides placement; Forge sets constraints." : "Forge picks nodes by group, free capacity and spread."}</p></div>${modeBadge(c.mode)}</div><div class="setrow"><div class="grow"><b>Default spread</b></div><select class="input"><option>One per node first</option><option>Pack</option></select></div><div class="setrow"><div class="grow"><b>Failover after</b></div><select class="input"><option>60 seconds</option><option>5 minutes</option></select></div><div class="setrow"><div class="grow"><b>Rebalance</b><p>Move replicas when a node is added or recovers.</p></div><select class="input"><option>Off-peak only</option><option>Immediately</option><option>Never</option></select></div>`, { icon: "cog", tip: TIP.placement })}${card("Capacity by group", gs.map((g) => { const gn = nodesIn(g.id); const cpu = Math.round(gn.reduce((a, n) => a + n.cpu, 0) / (gn.length || 1)); return `<div class="setrow"><div class="grow">${grpChip(g.id)}<p>${gn.length} nodes · ${ss.filter((s) => s.group === g.id).reduce((a, s) => a + s.replicas[1], 0)} replicas</p></div><div style="width:160px">${bar(cpu)}</div></div>`; }).join(""), { icon: "activity" })}</div>`; } },
      { id: "network", label: "Networking", icon: "net", render: (b) => { b.innerHTML = groupMatrix(gs) + `<div class="mt"></div>` + card("Environment networks", `<table class="t"><tbody>${envs.map((e) => `<tr><td data-label="Network" class="mono">forge-net-${e.project}-${e.id}</td><td data-label="Environment">${esc(envPath(e.id))}</td><td data-label="Driver">${c.mode === "swarm" ? "overlay" : "bridge + mesh routes"}</td></tr>`).join("")}</tbody></table>`, { pad: false, icon: "net", tip: TIP.dockernets }); } },
      { id: "migrate", label: "Migrate", icon: "swap", render: (b) => { b.innerHTML = c.mode === "swarm" ? card("Migration", `${hint("This cluster runs <b>Swarm</b>. Migrating from Swarm back to native is not supported. To move workloads to a native cluster, create one and move each environment.", "bad", "lock")}<div class="row mt"><a class="btn" href="new-cluster.html">${ic("plus")}New native cluster</a></div>`, { tip: TIP.migrate }) : card("Migrate to Swarm", `${hint("Native → Swarm is supported and runs as a job. Services keep their placement rules; volumes stay on their nodes. <b>This cannot be undone.</b>", "warn", "alert")}<ol class="sm" style="padding-left:18px"><li>Initialise Swarm on <b>${ns[0]?.name}</b>; join the other ${ns.length - 1} nodes</li><li>Create an overlay network for each of ${envs.length} environments</li><li>Re-create ${ss.filter((s) => s.kind === "container").length} containers as Swarm services, one environment at a time</li><li>Daemons and Windows services stay on the Forge scheduler</li></ol><div class="field"><label>Managers</label><select class="input"><option>3 managers</option><option>1 manager</option></select></div><button class="btn pri" data-confirm="Migrate ${c.name} to Swarm|This cannot be undone. ${ss.length} services will roll over one environment at a time.|Migrate|danger">${ic("swap")}Start migration</button>`, { tip: TIP.migrate }); } },
      { id: "settings", label: "Settings", icon: "cog", render: (b) => { b.innerHTML = card("Cluster", `<div class="setrow"><div class="grow"><b>Name</b></div><input class="input" value="${c.name}"></div><div class="setrow"><div class="grow"><b>Agent auto-update</b><p>One node at a time.</p></div><button class="switch on" role="switch" aria-label="Auto-update"></button></div><div class="setrow"><div class="grow"><b>Maintenance window</b></div><input class="input" value="Sun 02:00-04:00 UTC"></div><div class="setrow"><div class="grow"><b>Delete cluster</b><p>Only allowed when no environment targets it.</p></div><button class="btn danger" ${envs.length ? "disabled" : ""}>Delete</button></div>`); } },
    ]);
  };

  /* ---------- Networks ---------- */
  // Group × group: which networks connect them and how healthy the links are
  const groupMatrix = (gs) => {
    const cell = (a, b) => {
      if (a.id === b.id) return `<td class="self" title="same group"></td>`;
      const an = nodesIn(a.id), bn = nodesIn(b.id);
      let ok = 0, bad = 0, ms = [];
      an.forEach((x) => bn.forEach((y) => x.ifaces.forEach((i) => { if (y.ifaces.some((j) => j.net === i.net)) { const r = D.probe(x.id, y.id, i.net); r.ok ? (ok++, ms.push(+r.ms)) : bad++; } })));
      if (!ok && !bad) return `<td class="na" title="no shared network">—</td>`;
      const avg = ms.length ? (ms.reduce((s, v) => s + v, 0) / ms.length).toFixed(1) : "–";
      return `<td class="${bad ? "bad" : +avg > 2 ? "ok slow" : "ok"}" title="${ok} links up, ${bad} down">${bad ? `${bad}✕` : avg + "ms"}</td>`;
    };
    return card("Group connectivity", `<div class="tscroll" style="padding:14px"><table class="mx"><thead><tr><th></th>${gs.map((g) => `<th>${grpChip(g.id)}</th>`).join("")}</tr></thead><tbody>${gs.map((a) => `<tr><th class="rh">${grpChip(a.id)}</th>${gs.map((b) => cell(a, b)).join("")}</tr>`).join("")}</tbody></table></div><div class="pager legend xs"><span class="row"><span class="dot t-ok"></span>healthy · avg latency</span><span class="row"><span class="dot t-warn"></span>slow (&gt;2ms)</span><span class="row"><span class="dot t-bad"></span>links down</span><span class="row"><span class="dot"></span>no shared network</span></div>`, { pad: false, icon: "net", tip: TIP.nets });
  };
  // Bus diagram: one slim line per network, a drop from each node that has an interface on it.
  // Animated: dashes flow along each bus and down each drop; failed links pulse red; hovering a node highlights its links.
  const netMap = (nodes) => {
    const nets = D.hostnets.filter((h) => nodes.some((n) => n.ifaces.some((i) => i.net === h.id)));
    const W = Math.max(1000, nodes.length * 84 + 170), x0 = 150, dx = (W - x0 - 46) / Math.max(1, nodes.length - 1 || 1), nodeY = 22, busY0 = 74, busDy = 30;
    const H = busY0 + (nets.length - 1) * busDy + 22;
    const tone = (s) => (s === "online" ? "var(--ok)" : s === "degraded" ? "var(--warn)" : "var(--bad)");
    let svg = `<svg viewBox="0 0 ${W} ${H}" role="img" aria-label="Network map" class="nm-svg">`;
    nets.forEach((h, k) => {
      const y = busY0 + k * busDy;
      svg += `<g class="nm-bus" style="--c:${h.color};--d:${k * 80}ms"><line class="nm-base" x1="${x0 - 14}" x2="${W - 8}" y1="${y}" y2="${y}"/><line class="nm-flow" x1="${x0 - 14}" x2="${W - 8}" y1="${y}" y2="${y}" style="animation-duration:${6 + k * 1.3}s"/><text x="6" y="${y - 1}" class="nm-name">${h.name}</text><text x="6" y="${y + 10}" class="nm-cidr">${h.cidr}</text></g>`;
    });
    nodes.forEach((n, i) => {
      const x = x0 + i * dx, g = groupOf(n.group), w = Math.max(54, n.name.length * 6.6 + 26);
      svg += `<g class="nm-node ${n.status}" style="--g:${g ? g.color : "var(--line)"};--d:${i * 40}ms"><title>${n.name}${g ? " · " + g.name : ""} · ${n.status}</title>`;
      n.ifaces.forEach((f) => {
        const k = nets.findIndex((h) => h.id === f.net);
        if (k < 0) return;
        const y = busY0 + k * busDy, c = netOf(f.net).color, down = n.status === "offline";
        svg += `<line class="nm-drop ${down ? "down" : ""}" x1="${x}" x2="${x}" y1="${nodeY + 11}" y2="${y}" style="--c:${c}"/><circle class="nm-jn ${down ? "down" : ""}" cx="${x}" cy="${y}" r="3" style="--c:${c}"><title>${n.name} ${f.dev} ${f.ip}</title></circle>`;
      });
      svg += `<a href="node.html?id=${n.id}#networks"><rect class="nm-pill" x="${x - w / 2}" y="${nodeY - 11}" width="${w}" height="22" rx="11"/><circle cx="${x - w / 2 + 11}" cy="${nodeY}" r="3.2" fill="${tone(n.status)}" class="nm-st"/><text x="${x + 5}" y="${nodeY + 3.8}" text-anchor="middle" class="nm-label">${n.name}</text></a></g>`;
    });
    return `<div class="netmap nm">${svg}</svg></div>`;
  };
  pages.networks = () => {
    const p = shell({ nav: "networks", crumbs: [["Networks"]] });
    const pairs = [];
    D.nodes.forEach((a, i) => D.nodes.slice(i + 1).forEach((b) => a.ifaces.forEach((f) => { if (b.ifaces.some((g) => g.net === f.net)) pairs.push({ a, b, net: f.net, ...D.probe(a.id, b.id, f.net) }); })));
    p.innerHTML = `${phead("Networks", "How nodes and node groups are connected, on every network they share.", `<button class="btn" data-toast="Probe round started on ${D.nodes.length} nodes">${ic("restart")}Probe now</button>`, TIP.nets)}
      <div class="grid g4 mb">${kpi("Host networks", D.hostnets.length, "LAN, VLAN, public, mesh", "net")}${kpi("Links", pairs.length, "node pairs × networks", "link")}${kpi("Links down", pairs.filter((x) => !x.ok).length, "1 firewall, rest offline", "alert", "bad")}${kpi("Mesh latency", "1.4 ms", "p95 2.9 ms", "activity")}</div><div id="nt"></div>`;
    tabs("#nt", [
      { id: "map", label: "Map", icon: "net", render: (b) => { b.innerHTML = `<div class="row wrap mb"><select class="input" id="mc">${D.clusters.map((c) => `<option value="${c.id}">${c.name}</option>`)}<option value="">All nodes</option></select><span class="grow"></span><div class="legend">${D.hostnets.map((h) => netChip(h.id)).join("")}</div></div><div id="mm"></div>`; const draw = () => { const cid = b.querySelector("#mc").value; b.querySelector("#mm").innerHTML = card("", netMap(D.nodes.filter((n) => !cid || n.cluster === cid)), { pad: true }); }; b.querySelector("#mc").onchange = draw; draw(); } },
      { id: "groups", label: "Group matrix", icon: "tag", render: (b) => { b.innerHTML = `<div class="col">${D.clusters.map((c) => `<div><h3 class="mb">${c.name}</h3>${groupMatrix(groupsIn(c.id))}</div>`).join("")}</div>`; } },
      { id: "links", label: "Node links", icon: "link", count: pairs.length, render: (b) => table(b, { rows: pairs, noun: "links", placeholder: "Search nodes…", text: (x) => x.a.name + " " + x.b.name, quick: { get: (x) => (x.ok ? "up" : "unreachable") }, facets: [{ label: "Network", get: (x) => netOf(x.net).name }, { label: "From group", get: (x) => groupOf(x.a.group)?.name }, { label: "To group", get: (x) => groupOf(x.b.group)?.name }], groupBy: [{ label: "Network", get: (x) => netOf(x.net).name, render: (k, m) => netChip(m[0].net), aside: (k, m) => `<span class="xs faint mono">${netOf(m[0].net).cidr}</span>${m.some((x) => !x.ok) ? badge("failed", `${m.filter((x) => !x.ok).length} down`) : badge("ok", "all up")}` }], cols: [{ h: "From", r: (x) => `<a class="nm" href="node.html?id=${x.a.id}#networks">${x.a.name}</a> ${grpChip(x.a.group)}`, sort: (x) => x.a.name }, { h: "To", r: (x) => `<a class="nm" href="node.html?id=${x.b.id}#networks">${x.b.name}</a> ${grpChip(x.b.group)}` }, { h: "Status", r: (x) => (x.ok ? badge("up") : badge("unreachable", x.why)), sort: (x) => x.ok }, { h: "Latency", r: (x) => (x.ok ? `<span class="mono">${x.ms} ms</span>` : "—"), sort: (x) => +x.ms || 999 }, { h: "Loss", r: (x) => (x.ok ? `${x.loss}%` : "—") }] }) },
      { id: "hostnets", label: "Host networks", icon: "globe", render: (b) => table(b, { rows: D.hostnets, noun: "networks", text: (h) => h.name + h.cidr, cols: [{ h: "Network", r: (h) => netChip(h.id) }, { h: "Kind", r: (h) => h.kind }, { h: "CIDR", r: (h) => `<span class="mono">${h.cidr}</span>` }, { h: "Nodes", r: (h) => D.nodes.filter((n) => n.ifaces.some((i) => i.net === h.id)).length }, { h: "Description", r: (h) => `<span class="muted sm">${h.desc}</span>` }] }) },
    ]);
  };

  /* ---------- Nodes ---------- */
  const nodesTable = (el, rows, nested) => table(el, {
    rows, noun: "nodes", placeholder: "Search name, IP, label…", text: (n) => `${n.name} ${n.ip} ${n.labels.join(" ")} ${n.os}`,
    quick: { get: (n) => n.status }, facets: [{ label: "Cluster", get: (n) => clusterOf(n.cluster).name }, { label: "Node group", get: (n) => groupOf(n.group)?.name }, { label: "OS", get: (n) => (n.osk === "windows" ? "Windows" : "Linux") }, { label: "Agent", get: (n) => n.agent }],
    groupBy: [...(nested ? [] : [{ label: "Cluster", get: (n) => clusterOf(n.cluster).name, render: (k, m) => `${ic("cluster")}<span>${esc(k)}</span>`, aside: (k, m) => modeBadge(clusterOf(m[0].cluster).mode) }]), { label: "Group", get: (n) => groupOf(n.group)?.name || "—", render: (k, m) => grpChip(m[0].group), aside: (k, m) => `<span class="xs faint">${esc(groupOf(m[0].group)?.purpose || "")}</span>` }],
    cols: [
      { h: "Node", r: (n) => `<div class="row">${osIcon(n)}<div><a class="nm" href="node.html?id=${n.id}">${n.name}</a><div class="xs faint mono">${n.ip}</div></div></div>`, sort: (n) => n.name },
      { h: "Status", r: (n) => badge(n.status), sort: (n) => n.status },
      { h: "Role", r: (n) => `<span class="sm">${n.role}</span>`, hide: true },
      { h: "CPU", w: "120px", r: (n) => bar(n.cpu), sort: (n) => n.cpu }, { h: "Memory", w: "120px", r: (n) => bar(n.mem), sort: (n) => n.mem }, { h: "Disk", w: "120px", r: (n) => bar(n.disk), sort: (n) => n.disk },
      { h: "Networks", r: (n) => n.ifaces.map((i) => netChip(i.net)).join(" ") },
      { h: "Replicas", r: (n) => D.services.filter((s) => s.nodes.includes(n.id)).length },
      { h: "Agent", r: (n) => `<span class="mono sm" ${n.agent !== "0.9.4" ? 'style="color:var(--warn)"' : ""}>${n.agent}</span>` },
    ], onRow: (n) => (location.href = `node.html?id=${n.id}`), actions: `<button class="btn pri sm" onclick="UI.addNode()">${ic("plus")}<span class="hide-phone">Add node</span></button>`,
  });
  U.addNode = () => drawer("Add a node", `<div class="field"><label>Operating system</label><div class="seg"><button class="on">Linux</button><button>Windows</button></div></div><div class="field"><label>Cluster</label><select class="input">${D.clusters.map((c) => `<option>${c.name} (${c.mode})</option>`)}</select></div><div class="field"><label>Node group ${info(...TIP.groups)}</label><select class="input">${D.groups.map((g) => `<option>${clusterOf(g.cluster).name} / ${g.name}</option>`)}</select></div><div class="field"><label>Run on the machine</label><div class="codebox">curl -fsSL https://forge.example.com/install.sh \\\n  | sudo sh -s -- --token ftk_••••3e1a</div><span class="help">Single-use token, valid 1 hour.</span></div>${hint("Waiting for the agent to connect…", "", "clock")}`, `<button class="btn" data-close>Close</button><button class="btn pri" data-close data-toast="lab-p connected; approved into group app">Simulate connect</button>`);
  pages.nodes = () => {
    const p = shell({ nav: "nodes", crumbs: [["Nodes"]] });
    p.innerHTML = `${phead("Nodes", "Machines running the Forge agent, nested by cluster and node group.", "", TIP.groups)}<div class="grid g4 mb">${kpi("Online", D.nodes.filter((n) => n.status === "online").length, "", "check")}${kpi("Degraded", D.nodes.filter((n) => n.status === "degraded").length, "lab-d high CPU", "alert", "warn")}${kpi("Offline", D.nodes.filter((n) => n.status === "offline").length, "lab-g 26h", "x", "bad")}${kpi("Agent updates", D.nodes.filter((n) => n.agent !== "0.9.4").length, "0.9.4 available", "download")}</div><div id="nt"></div>`;
    nodesTable("#nt", D.nodes);
    if (location.hash === "#add") U.addNode();
  };

  pages.node = () => {
    const n = nodeOf(qs("id") || "n14");
    const c = clusterOf(n.cluster);
    const ss = D.services.filter((s) => s.nodes.includes(n.id));
    const p = shell({ nav: "nodes", crumbs: [["Nodes", "nodes.html"], [n.name]] });
    p.innerHTML = `${phead(`${osIcon(n)} ${n.name} ${badge(n.status)}`, `${n.os} · <span class="mono">${n.ip}</span> · <a href="cluster.html?id=${c.id}">${c.name}</a> ${modeBadge(c.mode)} ${grpChip(n.group)} · up ${n.uptime}`, `<button class="btn" id="nterm" aria-haspopup="menu" ${n.status === "offline" ? "disabled title=\"Node is offline\"" : ""}>${ic("terminal")}Terminal${ic("down")}</button><button class="btn" data-confirm="Drain ${n.name}|Move all replicas to other nodes in group ${groupOf(n.group)?.name}?|Drain">${ic("swap")}Drain</button><button class="btn" data-confirm="Reboot ${n.name}|${ss.length} services will be unavailable unless replicated.|Reboot|danger">${ic("restart")}Reboot</button>`)}
      ${n.status === "degraded" ? `<div class="mb">${hint("CPU above 90% for 12 minutes. <b>worker</b> uses 88% of its limit. Move it to another node in group <b>app</b>?", "warn", "alert")}</div>` : ""}<div id="ntb"></div>`;
    document.getElementById("nterm").onclick = (e) => nodeTermMenu(e.currentTarget, n, ss);
    tabs("#ntb", [
      { id: "overview", label: "Overview", icon: "eye", render: (b) => { b.innerHTML = `<div class="split"><div class="col"><div class="grid g3">${kpi("CPU", n.cpu + "%", n.cores + " cores", "activity")}${kpi("Memory", n.mem + "%", n.ram + " GB", "db")}${kpi("Disk", n.disk + "%", "of 200 GB", "hdd")}</div>${card("CPU", chart(series(60, n.cpu || 1, 18, n.cores)))}${card("Memory", chart(series(60, n.mem || 1, 8, n.ram), { color: "var(--accent-2)" }))}</div><div class="col">${card("System", `<dl class="dl"><dt>OS</dt><dd>${n.os}</dd><dt>Agent</dt><dd class="mono">${n.agent}</dd><dt>Docker</dt><dd class="mono">${n.docker || "not installed"}</dd><dt>Group</dt><dd>${grpChip(n.group) || "—"}</dd><dt>Labels</dt><dd>${n.labels.map((l) => `<span class="badge b-line">${l}</span>`).join(" ") || "—"}</dd><dt>Interfaces</dt><dd>${n.ifaces.map((i) => `<div class="mono sm">${i.dev} ${i.ip}</div>`).join("")}</dd><dt>Heartbeat</dt><dd>${n.status === "offline" ? "26h ago" : "2s ago"}</dd></dl>`)}${card("Replicas here", ss.map((s) => `<a class="row" style="padding:5px 0;color:inherit" href="${svcHref(s)}">${ic(KIND[s.kind].icon)}<span class="grow">${esc(s.name)} <span class="faint xs">${esc(envPath(s.env))}</span></span>${badge(s.status)}</a>`).join("") || '<span class="muted">None</span>')}</div></div>`; } },
      { id: "networks", label: "Networks", icon: "net", render: (b) => nodeNetworks(b, n) },
      { id: "services", label: "Services", icon: "box", count: ss.length, render: (b) => svcTable(b, ss) },
      ...(n.docker ? [{ id: "docker", label: "Docker", icon: "whale", render: (b) => dockerView(b, n.id) }] : []),
      { id: "system", label: n.osk === "windows" ? "Windows services" : "System services", icon: n.osk === "windows" ? "win" : "daemon", render: (b) => table(b, { rows: (n.osk === "windows" ? ["ErpSync|running|Automatic|forge", "InvoiceApi|stopped|Automatic|forge", "W3SVC|running|Automatic|", "WinRM|running|Automatic|", "Spooler|stopped|Manual|", "ForgeAgent|running|Automatic|"] : ["forge-agent.service|running|enabled|", "docker.service|running|enabled|", "postgresql.service|running|enabled|forge", "node_exporter.service|running|enabled|forge", "ssh.service|running|enabled|", "cron.service|running|enabled|", "unattended-upgrades.service|stopped|disabled|"]).map((x) => { const [name, st, mode, m] = x.split("|"); return { name, st, mode, m }; }), noun: "units", text: (r) => r.name, quick: { get: (r) => (r.m ? "managed" : "other"), label: (v) => (v === "managed" ? "Managed by Forge" : "Other") }, cols: [{ h: "Name", r: (r) => `<span class="mono nm">${r.name}</span>`, sort: (r) => r.name }, { h: "State", r: (r) => badge(r.st) }, { h: "Startup", r: (r) => r.mode }, { h: "Managed", r: (r) => (r.m ? '<span class="badge b-acc">Forge</span>' : `<button class="btn sm" data-toast="Adopt: choose an environment">Adopt</button>`) }, { h: "", r: () => `<button class="btn sm" data-toast="Restart queued" aria-label="Restart">${ic("restart")}</button>` }] }) },
      { id: "tasks", label: "Task manager", icon: "activity", render: (b) => taskManager(b, n, ss) },
      { id: "files", label: "Files", icon: "file", render: (b) => filesView(b, n) },
      { id: "settings", label: "Settings", icon: "cog", render: (b) => { b.innerHTML = card("Node", `<div class="setrow"><div class="grow"><b>Node group</b><p>Replicas move after the change.</p></div><select class="input">${groupsIn(c.id).map((g) => `<option ${g.id === n.group ? "selected" : ""}>${g.name}</option>`)}</select></div><div class="setrow"><div class="grow"><b>Accept new replicas</b><p>Off = cordoned.</p></div><button class="switch on" role="switch" aria-label="Schedulable"></button></div><div class="setrow"><div class="grow"><b>Docker prune</b></div><select class="input"><option>Weekly, unused images</option><option>Off</option></select></div><div class="setrow"><div class="grow"><b>Remove node</b><p>Revokes its certificate.</p></div><button class="btn danger" data-confirm="Remove ${n.name}|Revoke ${n.name}'s identity?|Remove|danger">Remove</button></div>`); } },
    ]);
  };
  /* Node terminal: pick the account, then open an SSH session in the bottom dock. */
  function nodeTermMenu(anchor, n, ss) {
    const win = n.osk === "windows";
    const accts = win
      ? [["Administrator", "Local administrator", "shield", "PowerShell 7", true], ["forge", "Forge service account", "server", "PowerShell 7"]].concat(ss.map((s) => ["forge-" + s.name, "Runs " + s.name, "box", "PowerShell 7"]))
      : [["forge", "Forge agent account · no sudo", "server", "bash"], ["root", "Through the privileged helper", "shield", "bash", true], ["deploy", "Local user · key in Secrets", "user", "bash"]].concat(ss.filter((s) => s.kind === "daemon").map((s) => ["forge-" + s.name, "Runs " + s.name + " · read only home", "box", "sh"]));
    const p = U.popover(anchor, `<div class="menu dk-menu"><div class="xs faint" style="padding:6px 10px 2px">Connect to <b>${n.name}</b> as</div>${accts.map(([u, d, i, sh, priv]) => `<button type="button" class="mi" data-acc="${u}|${sh}">${ic(i)}<span><b class="mono">${u}</b><small>${d}${priv ? " · needs approval role" : ""}</small></span></button>`).join("")}<hr><div class="xs faint" style="padding:4px 10px 6px">Sessions open in the console below and are recorded in the audit log.</div></div>`, { width: 290 });
    p.addEventListener("click", (e) => {
      const b = e.target.closest("[data-acc]");
      if (!b) return;
      const [u, sh] = b.dataset.acc.split("|");
      U.closePop();
      U.dock.open({ kind: "term", ssh: true, title: `${u}@${n.name}`, targets: [{ id: n.id, label: n.name + " · " + n.ifaces[0].ip }], prompt: win ? `PS C:\Users\${u}>` : `${u}@${n.name}:${u === "root" ? "~#" : "~$"}`, banner: `${win ? "WinRM" : "SSH"} via forge-agent as ${u} · ${sh}` });
    });
  }
  function nodeNetworks(b, n) {
    const peers = [];
    D.nodes.filter((x) => x.id !== n.id).forEach((x) => n.ifaces.forEach((f) => { if (x.ifaces.some((g) => g.net === f.net)) peers.push({ x, net: f.net, ...D.probe(n.id, x.id, f.net) }); }));
    b.innerHTML = `<div class="col">${card("Interfaces", `<table class="t"><thead><tr><th>Device</th><th>Network</th><th>Address</th><th>MTU</th><th>Speed</th><th>Peers</th></tr></thead><tbody>${n.ifaces.map((i) => `<tr><td data-label="Device" class="mono nm">${i.dev}</td><td data-label="Network">${netChip(i.net)}</td><td data-label="Address" class="mono">${i.ip}</td><td data-label="MTU">${i.mtu}</td><td data-label="Speed">${i.speed}</td><td data-label="Peers">${peers.filter((p) => p.net === i.net && p.ok).length}/${peers.filter((p) => p.net === i.net).length} reachable</td></tr>`).join("")}</tbody></table>`, { pad: false, icon: "net", tip: TIP.nets })}<h3>Connectivity to other nodes</h3><div id="pt"></div><h3>Docker networks on this node</h3><div id="dn"></div></div>`;
    table(b.querySelector("#pt"), { rows: peers, noun: "links", text: (p) => p.x.name, quick: { get: (p) => (p.ok ? "up" : "unreachable") }, facets: [{ label: "Network", get: (p) => netOf(p.net).name }, { label: "Cluster", get: (p) => clusterOf(p.x.cluster).name }], groupBy: [{ label: "Group", get: (p) => (groupOf(p.x.group) ? `${clusterOf(p.x.cluster).name} / ${groupOf(p.x.group).name}` : "—"), render: (k, m) => `${grpChip(m[0].x.group)}<span class="xs faint">${clusterOf(m[0].x.cluster).name}</span>`, aside: (k, m) => (m.some((p) => !p.ok) ? badge("failed", `${m.filter((p) => !p.ok).length} down`) : badge("ok", "reachable")) }], cols: [{ h: "Peer", r: (p) => `<a class="nm" href="node.html?id=${p.x.id}#networks">${p.x.name}</a>`, sort: (p) => p.x.name }, { h: "Via", r: (p) => netChip(p.net) }, { h: "Peer address", r: (p) => `<span class="mono sm">${p.x.ifaces.find((i) => i.net === p.net).ip}</span>` }, { h: "Status", r: (p) => (p.ok ? badge("up") : badge("unreachable", p.why)) }, { h: "Latency", r: (p) => (p.ok ? `<span class="mono">${p.ms} ms</span>` : "—"), sort: (p) => +p.ms || 999 }] });
    const dn = D.dnets.filter((x) => x.node === n.id);
    if (n.docker) table(b.querySelector("#dn"), { rows: dn, noun: "networks", text: (x) => x.name, quick: { get: (x) => x.driver }, cols: [{ h: "Name", r: (x) => `<span class="mono nm">${x.name}</span>` }, { h: "Driver", r: (x) => x.driver }, { h: "Scope", r: (x) => x.scope }, { h: "Subnet", r: (x) => `<span class="mono">${x.subnet}</span>` }, { h: "Containers", r: (x) => x.attached }], actions: info(...TIP.dockernets) });
    else b.querySelector("#dn").innerHTML = card("", empty("whale", "No Docker on this node", "Windows services and daemons use the host network."));
  }
  /* ---------- Task manager (node) ----------
     Live process list, performance, listening ports, sessions and startup items.
     Values refresh in place every tick ([data-lv] cells) so filters, sort and paging keep their state. */
  function taskManager(b, n, ss) {
    const win = n.osk === "windows";
    let seed = n.id.length * 97 + n.cores;
    const rnd = () => ((seed = (seed * 9301 + 49297) % 233280) / 233280);
    const P = [];
    let pid = win ? 4 : 1;
    const add = (o) => { const p = { pid: (pid += 1 + Math.floor(rnd() * 40)), ppid: 1, threads: 1 + Math.floor(rnd() * 12), state: "S", nice: 0, cpu: +(rnd() * 2).toFixed(1), mem: 4 + Math.floor(rnd() * 40), io: Math.floor(rnd() * 200), started: Math.floor(rnd() * 72), svc: null, prot: false, ...o }; P.push(p); return p; };
    if (win) {
      add({ pid: 4, name: "System", user: "SYSTEM", cmd: "System", prot: true, threads: 180 });
      const sv = add({ name: "services.exe", user: "SYSTEM", cmd: "C:\\Windows\\system32\\services.exe", prot: true });
      add({ name: "ForgeAgent.exe", user: "SYSTEM", cmd: '"C:\\Program Files\\Forge\\ForgeAgent.exe" --service', ppid: sv.pid, prot: true, mem: 38 });
      add({ name: "svchost.exe", user: "NETWORK SERVICE", cmd: "C:\\Windows\\system32\\svchost.exe -k NetworkService", ppid: sv.pid });
      add({ name: "w3wp.exe", user: "IIS APPPOOL\\Default", cmd: "c:\\windows\\system32\\inetsrv\\w3wp.exe -ap DefaultAppPool", ppid: sv.pid, mem: 120 });
      add({ name: "WmiPrvSE.exe", user: "NETWORK SERVICE", cmd: "C:\\Windows\\system32\\wbem\\wmiprvse.exe", ppid: sv.pid });
      ss.forEach((s) => add({ name: s.name.replace(/\W/g, "") + ".exe", user: "forge-" + s.name, cmd: `C:\\Forge\\apps\\${s.name}\\${s.name}.exe`, ppid: sv.pid, svc: s, cpu: Math.max(1, s.cpu / 3), mem: s.mem, threads: 24 }));
    } else {
      add({ pid: 1, name: "systemd", user: "root", cmd: "/sbin/init", prot: true, threads: 1 });
      add({ name: "systemd-journald", user: "root", cmd: "/lib/systemd/systemd-journald", mem: 22 });
      add({ name: "sshd", user: "root", cmd: "sshd: /usr/sbin/sshd -D [listener] 0 of 10-100 startups", prot: true });
      const ag = add({ name: "forge-agent", user: "forge", cmd: "/usr/bin/forge-agent run --config /etc/forge/agent.toml", prot: true, mem: 34, threads: 14, cpu: 0.8 });
      add({ name: "forge-helper", user: "root", cmd: "/usr/lib/forge/forge-helper --socket /run/forge/helper.sock", ppid: ag.pid, mem: 6 });
      add({ name: "cron", user: "root", cmd: "/usr/sbin/cron -f" });
      add({ name: "unattended-upgr", user: "root", cmd: "/usr/bin/python3 /usr/share/unattended-upgrades/unattended-upgrade-shutdown", state: "S", nice: 10 });
      let dk = null;
      if (n.docker) { dk = add({ name: "dockerd", user: "root", cmd: "/usr/bin/dockerd -H fd:// --containerd=/run/containerd/containerd.sock", mem: 96, threads: 38, cpu: 1.4 }); add({ name: "containerd", user: "root", cmd: "/usr/bin/containerd", mem: 48, threads: 22 }); }
      ss.forEach((s) => {
        const docker = s.kind === "container" || s.kind === "stack";
        const sh = docker ? add({ name: "containerd-shim", user: "root", cmd: `/usr/bin/containerd-shim-runc-v2 -namespace moby -id ${(s.id + "a7c3e91f0b").slice(0, 12)}`, ppid: dk ? dk.pid : 1, mem: 9, svc: s }) : null;
        const main = add({ name: s.name, user: docker ? "10001" : "forge-" + s.name, cmd: docker ? `${s.image ? "/app/" + s.name : s.name} --port ${s.port || 8080}` : `/opt/forge/${s.name}/bin/${s.name} --config /etc/forge/${s.name}.toml`, ppid: sh ? sh.pid : 1, svc: s, cpu: Math.max(0.5, s.cpu / Math.max(1, s.nodes.length)), mem: Math.round(s.mem / Math.max(1, s.nodes.length)), threads: 8 + Math.floor(rnd() * 30), state: s.status === "stopped" ? "T" : "S" });
        if (s.name === "postgres") ["checkpointer", "walwriter", "autovacuum launcher", "logical replication launcher"].forEach((x) => add({ name: "postgres", user: main.user, cmd: "postgres: " + x, ppid: main.pid, svc: s, mem: 12 }));
        if (s.name === "worker") add({ name: "worker", user: main.user, cmd: "worker: job runner (pool 4)", ppid: main.pid, svc: s, cpu: 18, state: "R" });
      });
      add({ name: "kworker/u8:2", user: "root", cmd: "[kworker/u8:2-events_unbound]", ppid: 2, mem: 0, state: "I" });
      add({ name: "defunct-report", user: "forge", cmd: "[report.sh] <defunct>", state: "Z", mem: 0, cpu: 0 });
    }
    const byPid = new Map(P.map((p) => [p.pid, p]));
    const STATE = win ? { S: "running", T: "suspended", R: "running", Z: "not responding", I: "running" } : { R: "running", S: "sleeping", D: "disk wait", T: "stopped", Z: "zombie", I: "idle" };
    const stTone = { running: "running", sleeping: "ok", idle: "ok", "disk wait": "degraded", stopped: "stopped", suspended: "stopped", zombie: "failed", "not responding": "failed" };
    const owner = (p) => (p.svc ? `${p.svc.name} · ${envOf(p.svc.env).name}` : p.prot ? "Forge & system (protected)" : "System");
    const live = { cpu: series(40, n.cpu || 4, 10, 3), mem: series(40, n.mem || 10, 3, 5), net: series(40, 30, 20, 7), disk: series(40, 12, 10, 9) };
    const kmb = (v) => (v >= 1024 ? (v / 1024).toFixed(1) + " GB" : Math.round(v) + " MB");
    const strip = () => `<div class="tm-strip">${[["CPU", "cpu", (n.cpu || 4) + "%", `${n.cores} cores · load ${(n.cores * (n.cpu || 4) / 100).toFixed(2)} ${(n.cores * (n.cpu || 4) / 110).toFixed(2)} ${(n.cores * (n.cpu || 4) / 120).toFixed(2)}`, "var(--accent)"], ["Memory", "mem", (n.mem || 10) + "%", `${(n.ram * (n.mem || 10) / 100).toFixed(1)} of ${n.ram} GB`, "var(--accent-2)"], ["Disk I/O", "disk", "12 MB/s", "read 9 · write 3 MB/s", "#7c6cf0"], ["Network", "net", "30 Mb/s", "rx 22 · tx 8 Mb/s", "#1aa07a"]].map(([l, k, v, s, c]) => `<div class="tm-cell"><div class="row"><b class="xs muted grow">${l}</b><span class="mono sm" data-lv="${k}">${v}</span></div><div data-sp="${k}" data-c="${c}">${spark(live[k], c, 160, 30)}</div><div class="xs faint ell">${s}</div></div>`).join("")}<div class="tm-cell"><div class="xs muted"><b>Processes</b></div><div class="tm-big">${P.length}</div><div class="xs faint">${P.reduce((a, p) => a + p.threads, 0)} threads · up ${n.uptime}</div></div></div>`;
    b.innerHTML = `<div class="col"><div class="row wrap tm-bar"><span class="badge b-acc">${ic("activity")}live</span><span class="xs muted grow">Read from <span class="mono">${win ? "the Win32 process API" : "/proc"}</span> by the agent. Every action is authorized on the node and written to the audit log.</span><label class="xs muted">Refresh</label><select class="input sm" data-iv style="width:auto"><option value="1000">1 s</option><option value="2000" selected>2 s</option><option value="5000">5 s</option><option value="0">Paused</option></select></div>${n.status === "offline" ? hint("This node is offline. Showing the last snapshot from 26 hours ago; actions are unavailable.", "warn", "alert") : ""}${strip()}<div id="tmt"></div></div>`;

    /* Process details: one drawer with every supported option. */
    const SIG = win ? [] : [["SIGTERM", "15", "Ask to stop (graceful)"], ["SIGKILL", "9", "Stop immediately"], ["SIGHUP", "1", "Reload configuration"], ["SIGINT", "2", "Interrupt"], ["SIGQUIT", "3", "Quit with core dump"], ["SIGUSR1", "10", "User signal 1"], ["SIGUSR2", "12", "User signal 2"], ["SIGSTOP", "19", "Suspend"], ["SIGCONT", "18", "Resume"]];
    const kids = (p) => P.filter((x) => x.ppid === p.pid);
    const procDrawer = (p) => {
      const children = kids(p);
      const parent = byPid.get(p.ppid);
      const sec = (t, body) => `<div class="tm-sec"><h4>${t}</h4>${body}</div>`;
      const guard = p.prot ? hint(`<b>${esc(p.name)}</b> is protected. Ending it would ${p.name === "sshd" ? "cut remote access" : "disconnect the node from Forge"}. Only priority can be changed.`, "warn", "lock") : p.svc ? hint(`Managed by <a href="${svcHref(p.svc)}">${esc(p.svc.name)}</a>. Forge restarts it according to the service's restart policy; to stop it for good, scale or stop the service.`, "info", "info") : "";
      const body = `${guard}
        ${sec("Process", `<dl class="dl"><dt>PID</dt><dd class="mono">${p.pid}</dd><dt>Parent</dt><dd>${parent ? `<span class="mono">${parent.pid}</span> ${esc(parent.name)}` : '<span class="mono">' + p.ppid + "</span>"}</dd><dt>User</dt><dd class="mono">${esc(p.user)}</dd><dt>State</dt><dd>${badge(stTone[STATE[p.state]], STATE[p.state])}</dd><dt>Started</dt><dd>${p.started ? p.started + " h ago" : "at boot"}</dd><dt>Threads</dt><dd>${p.threads}</dd><dt>Owner</dt><dd>${p.svc ? `<a href="${svcHref(p.svc)}">${esc(owner(p))}</a>` : owner(p)}</dd><dt>Command</dt><dd><code class="mono xs tm-cmd">${esc(p.cmd)}</code></dd>${win ? "" : `<dt>cgroup</dt><dd class="mono xs">${p.svc ? (p.svc.kind === "container" || p.svc.kind === "stack" ? "/system.slice/docker-" + p.svc.id + ".scope" : "/system.slice/forge-" + p.svc.name + ".service") : "/system.slice"}</dd>`}</dl>`)}
        ${sec("Resources", `<dl class="dl"><dt>CPU</dt><dd>${bar(Math.min(100, Math.round(p.cpu)))}</dd><dt>Memory (RSS)</dt><dd>${kmb(p.mem)} <span class="xs faint">· virtual ${kmb(p.mem * 6 + 120)}</span></dd><dt>Disk I/O</dt><dd>${p.io} KB/s</dd><dt>Open files</dt><dd>${12 + p.threads * 3} <span class="xs faint">of limit 1048576</span></dd></dl>`)}
        ${sec("Priority", `<div class="setrow"><div class="grow"><b>${win ? "Priority class" : "Nice value"}</b><p>${win ? "Higher classes get CPU first." : "−20 is highest priority, 19 is lowest. Raising priority (below 0) needs the helper."}</p></div>${win ? `<select class="input" style="width:auto">${["Idle", "Below normal", "Normal", "Above normal", "High", "Realtime"].map((x) => `<option ${x === "Normal" ? "selected" : ""}>${x}</option>`).join("")}</select>` : `<input class="input" type="number" min="-20" max="19" value="${p.nice}" style="width:80px">`}</div>
          ${win ? "" : `<div class="setrow"><div class="grow"><b>I/O class</b></div><select class="input" style="width:auto"><option>best-effort</option><option>idle</option><option>realtime</option></select></div>`}
          <div class="setrow"><div class="grow"><b>CPU affinity</b><p>Cores this process may run on.</p></div></div><div class="tm-cores">${Array.from({ length: n.cores }, (_, i) => `<label class="tm-core"><input type="checkbox" checked> ${i}</label>`).join("")}</div>
          <div class="row mt"><span class="grow"></span><button class="btn sm pri" data-toast="Priority and affinity applied to ${p.pid}" ${n.status === "offline" ? "disabled" : ""}>Apply</button></div>`)}
        ${children.length ? sec(`Child processes (${children.length})`, children.map((c) => `<div class="row tm-kid"><span class="mono xs">${c.pid}</span><span class="grow ell">${esc(c.cmd)}</span><span class="xs">${kmb(c.mem)}</span></div>`).join("")) : ""}
        ${sec("Open sockets", (p.svc && p.svc.port) || p.name === "sshd" || p.name === "forge-agent" || p.name === "dockerd" ? `<div class="mono xs">${p.name === "sshd" ? "TCP 0.0.0.0:22 LISTEN" : p.name === "forge-agent" ? `TCP ${n.ip}:51834 → forge:7443 ESTABLISHED (mTLS)` : p.name === "dockerd" ? `TCP ${n.ip}:2376 LISTEN (mTLS)` : `TCP 0.0.0.0:${p.svc.port} LISTEN<br>TCP ${n.ip}:${p.svc.port} ← 192.0.2.40:51022 ESTABLISHED`}</div>` : '<span class="xs muted">None</span>')}
        ${sec("Environment", `<div class="mono xs tm-env">PATH=/usr/local/bin:/usr/bin<br>LANG=C.UTF-8<br>${p.svc ? "DATABASE_URL=<span class='badge b-line'>secret · hidden</span><br>RUST_LOG=info" : "HOME=/root"}</div><p class="xs faint">Values from secrets are never sent to the browser.</p>`)}
        ${p.prot || win ? "" : sec("Send a signal", `<div class="row"><select class="input grow" data-sig>${SIG.map(([s, num, d]) => `<option value="${s}">${s} (${num}) · ${d}</option>`).join("")}</select><button class="btn" data-toast="Signal sent to ${p.pid}" ${n.status === "offline" ? "disabled" : ""}>Send</button></div><label class="row xs mt"><input type="checkbox"> Also send to child processes</label>`)}
        ${sec("Diagnostics", `<div class="row wrap"><button class="btn sm" data-toast="${win ? "Dump file" : "Core dump (gcore)"} written to /var/lib/forge/dumps">${ic("download")}${win ? "Create dump file" : "Core dump"}</button><button class="btn sm" data-toast="Collecting 10 s of stack samples">${ic("activity")}Sample stacks (10 s)</button><button class="btn sm" data-toast="Opening terminal" data-dock-term>${ic("terminal")}Terminal here</button></div>`)}`;
      const foot = p.prot ? `<button class="btn" data-close>Close</button>` : `<button class="btn" data-close>Close</button><span class="grow"></span><button class="btn" data-toast="${p.state === "T" ? "Resumed" : "Suspended"} ${p.pid}" data-close>${p.state === "T" ? "Resume" : "Suspend"}</button>${children.length ? `<button class="btn danger" data-confirm="End process tree|End ${esc(p.name)} (${p.pid}) and its ${children.length} child processes?|End tree|danger">End tree</button>` : ""}<button class="btn danger solid" data-confirm="End ${esc(p.name)}|${win ? "TerminateProcess" : "SIGTERM, then SIGKILL after 10 s"} for PID ${p.pid}.${p.svc ? " Forge will restart it per the service's restart policy." : ""}|End process|danger">End process</button>`;
      drawer(`${esc(p.name)} <span class="mono faint">${p.pid}</span>`, body, foot, esc(owner(p)));
    };

    /* Sub-tabs */
    const procs = (x) => {
      const depth = (p) => { let d = 0, q = p; while (q && q.ppid !== q.pid && byPid.has(q.ppid) && d < 6) { q = byPid.get(q.ppid); d++; } return d; };
      table(x, { rows: P, noun: "processes", placeholder: "Search name, PID, user or command", text: (p) => `${p.name} ${p.pid} ${p.user} ${p.cmd}`, sort: 2, quick: { get: (p) => STATE[p.state] }, facets: [{ label: "User", get: (p) => p.user }, { label: "Owner", get: (p) => (p.svc ? "Forge services" : p.prot ? "Protected" : "System") }, ...(ss.length ? [{ label: "Service", get: (p) => (p.svc ? p.svc.name : "—") }] : [])],
        groupBy: [{ label: "Owner", get: (p) => (p.svc ? "1 " + owner(p) : p.prot ? "0 " + owner(p) : "2 System"), render: (k, m) => (m[0].svc ? `${ic(KIND[m[0].svc.kind].icon)}<span>${esc(m[0].svc.name)}</span><span class="xs faint">${esc(envPath(m[0].svc.env))}</span>` : m[0].prot ? `${ic("lock")}<span>Forge &amp; system</span>` : `${ic("server")}<span>System</span>`), aside: (k, m) => `<span class="badge b-line">${m.reduce((a, p) => a + p.cpu, 0).toFixed(1)}% · ${kmb(m.reduce((a, p) => a + p.mem, 0))}</span>` }],
        onRow: procDrawer,
        cols: [
          { h: "Name", r: (p) => `<span class="tm-name" style="padding-left:${Math.min(depth(p), 3) * 12}px">${depth(p) ? '<span class="faint">└</span> ' : ""}<b class="nm">${esc(p.name)}</b>${p.prot ? ` <span class="faint" title="Protected">${ic("lock")}</span>` : ""}</span><div class="xs faint ell tm-cmdline">${esc(p.cmd)}</div>`, sort: (p) => p.name },
          { h: "PID", r: (p) => `<span class="mono">${p.pid}</span>`, sort: (p) => p.pid, w: "70px" },
          { h: "CPU", r: (p) => `<span class="mono" data-lv="p${p.pid}c">${p.cpu.toFixed(1)}%</span>`, sort: (p) => -p.cpu, w: "70px" },
          { h: "Memory", r: (p) => `<span class="mono" data-lv="p${p.pid}m">${kmb(p.mem)}</span>`, sort: (p) => -p.mem, w: "90px" },
          { h: "Disk", r: (p) => `<span class="mono sm">${p.io} KB/s</span>`, sort: (p) => -p.io, hide: true },
          { h: "Threads", r: (p) => p.threads, sort: (p) => -p.threads, hide: true },
          { h: "User", r: (p) => `<span class="mono sm">${esc(p.user)}</span>`, sort: (p) => p.user },
          { h: "State", r: (p) => badge(stTone[STATE[p.state]], STATE[p.state]) },
          { h: win ? "Priority" : "Nice", r: (p) => `<span class="mono">${win ? "Normal" : p.nice}</span>`, hide: true },
          { h: "", r: (p) => `<div class="row" style="gap:2px">${p.prot ? `<span class="xs faint">protected</span>` : `<button class="btn sm ghost" aria-label="${p.state === "T" ? "Resume" : "Suspend"}" title="${p.state === "T" ? "Resume" : "Suspend"}" data-toast="${p.state === "T" ? "Resumed" : "Suspended"} ${p.pid}">${ic(p.state === "T" ? "play" : "pause")}</button><button class="btn sm ghost" aria-label="End process" title="End process" data-confirm="End ${esc(p.name)}|Send ${win ? "TerminateProcess" : "SIGTERM"} to PID ${p.pid}?${p.svc ? " Forge will restart it per the restart policy." : ""}|End process|danger">${ic("x")}</button>`}</div>` },
        ],
      });
    };
    const perf = (x) => {
      const core = Array.from({ length: n.cores }, (_, i) => Math.max(1, Math.min(99, Math.round((n.cpu || 4) + (rnd() - 0.5) * 40))));
      const m = { used: Math.round(n.ram * (n.mem || 10) * 0.7) / 100, cache: Math.round(n.ram * (n.mem || 10) * 0.25) / 100, buf: Math.round(n.ram * (n.mem || 10) * 0.05) / 100 };
      const free = Math.max(0, n.ram - m.used - m.cache - m.buf).toFixed(1);
      x.innerHTML = `<div class="split"><div class="col">${card("CPU · " + n.cores + " cores", chart(live.cpu, {}), { right: `<span class="xs muted">60 s</span>` })}${card("Per core", `<div class="tm-coregrid">${core.map((v, i) => `<div class="tm-cg"><div class="row xs"><span class="grow muted">cpu${i}</span><span class="mono" data-lv="core${i}">${v}%</span></div>${spark(series(20, v, 12, i + 2), "var(--accent)", 120, 22)}</div>`).join("")}</div>`)}${card("Disk", `<table class="t"><thead><tr><th>Device</th><th>Mount</th><th>Used</th><th>Read</th><th>Write</th><th>Busy</th></tr></thead><tbody>${(win ? [["C:", "C:\\", n.disk, 6, 2, 9], ["D:", "D:\\", 22, 0, 0, 1]] : [["nvme0n1p2", "/", n.disk, 9, 3, 14], ["nvme0n1p3", "/var/lib/docker", 48, 2, 6, 11], ["sdb1", "/backups", 61, 0, 0, 0]]).map(([d, mt, u, r, w, bz]) => `<tr><td data-label="Device" class="mono">${d}</td><td data-label="Mount" class="mono sm">${esc(mt)}</td><td data-label="Used">${bar(u)}</td><td data-label="Read">${r} MB/s</td><td data-label="Write">${w} MB/s</td><td data-label="Busy">${bz}%</td></tr>`).join("")}</tbody></table>`, { pad: false })}</div>
        <div class="col">${card("Memory", `${chart(live.mem, { color: "var(--accent-2)", h: 110 })}<div class="tm-seg mt"><i style="flex:${m.used};background:var(--accent)"></i><i style="flex:${m.cache};background:var(--accent-2)"></i><i style="flex:${m.buf};background:#7c6cf0"></i><i style="flex:${free};background:var(--line)"></i></div><dl class="dl mt"><dt>In use</dt><dd>${m.used} GB</dd><dt>Cache</dt><dd>${m.cache} GB <span class="xs faint">reclaimable</span></dd><dt>Buffers</dt><dd>${m.buf} GB</dd><dt>Free</dt><dd>${free} GB</dd><dt>${win ? "Page file" : "Swap"}</dt><dd>0.2 of 2 GB</dd></dl>`)}
        ${card("Network", `${chart(live.net, { color: "#1aa07a", h: 110, unit: " Mb/s" })}<dl class="dl mt">${n.ifaces.map((i) => `<dt class="mono">${i.dev}</dt><dd>rx ${Math.round(rnd() * 30)} · tx ${Math.round(rnd() * 12)} Mb/s <span class="xs faint">· ${i.speed}</span></dd>`).join("")}</dl>`)}
        ${win ? "" : card("Pressure (PSI)", `<dl class="dl"><dt>CPU some</dt><dd>${bar(Math.round((n.cpu || 4) / 6))}</dd><dt>Memory some</dt><dd>${bar(1)}</dd><dt>I/O some</dt><dd>${bar(3)}</dd></dl><p class="xs faint">Share of time tasks waited on the resource in the last 10 s.</p>`, { tip: ["Pressure stall information", "From /proc/pressure. Rising values mean work is waiting, even when usage looks normal."] })}</div></div>`;
    };
    const ports = (x) => {
      const rows = [];
      P.forEach((p) => {
        if (p.name === "sshd") rows.push({ proto: "tcp", addr: "0.0.0.0", port: 22, p });
        if (p.name === "forge-agent" || p.name === "ForgeAgent.exe") rows.push({ proto: "tcp", addr: "127.0.0.1", port: 9180, p, note: "metrics" });
        if (p.name === "dockerd") rows.push({ proto: "tcp", addr: n.ip, port: 2376, p, note: "mTLS" });
        if (p.name === "systemd-journald") rows.push({ proto: "udp", addr: "127.0.0.1", port: 514, p });
        if (p.name === "w3wp.exe") rows.push({ proto: "tcp", addr: "0.0.0.0", port: 80, p });
        if (p.svc && p.svc.port && !p.cmd.includes(":") && !p.name.startsWith("containerd") && !rows.some((r) => r.p.svc === p.svc)) rows.push({ proto: "tcp", addr: "0.0.0.0", port: +String(p.svc.port).split(/\D/)[0] || 8080, p, conns: Math.floor(rnd() * 40) });
      });
      table(x, { rows, noun: "listening sockets", text: (r) => `${r.port} ${r.p.name}`, sort: 1, quick: { get: (r) => r.proto }, facets: [{ label: "Bind", get: (r) => (r.addr === "127.0.0.1" ? "Loopback" : r.addr === "0.0.0.0" ? "All interfaces" : "One interface") }], cols: [{ h: "Proto", r: (r) => `<span class="badge b-line">${r.proto.toUpperCase()}</span>` }, { h: "Port", r: (r) => `<b class="mono">${r.port}</b>`, sort: (r) => r.port }, { h: "Address", r: (r) => `<span class="mono sm">${r.addr}</span>${r.addr === "0.0.0.0" ? ' <span class="xs faint">all</span>' : ""}` }, { h: "Process", r: (r) => `<span class="nm">${esc(r.p.name)}</span> <span class="mono xs faint">${r.p.pid}</span>` }, { h: "Service", r: (r) => (r.p.svc ? `<a href="${svcHref(r.p.svc)}">${esc(r.p.svc.name)}</a>` : `<span class="xs faint">${r.note || "system"}</span>`) }, { h: "Connections", r: (r) => (r.proto === "tcp" ? r.conns ?? Math.floor(rnd() * 4) : "—") }, { h: "Firewall", r: (r) => (r.addr === "127.0.0.1" ? '<span class="xs faint">local only</span>' : r.port === 22 || r.port === 2376 ? badge("ok", "allowed from cluster") : badge("ok", "open")) }], actions: info("Listening sockets", "From the kernel socket table (ss -ltnup). Use it to find which process holds a port before adding a controller or service.") });
    };
    const users = (x) => table(x, { rows: [{ u: win ? "Administrator" : "abdullah", via: "Forge terminal", from: "console", since: 0.3, idle: "now", forge: true }, { u: win ? "svc-backup" : "deploy", via: win ? "RDP" : "SSH", from: "192.0.2.40", since: 5, idle: "2 min", forge: false }, { u: win ? "SYSTEM" : "forge", via: "Forge SFTP gateway", from: "192.0.2.10", since: 1.2, idle: "40 s", forge: true }], noun: "sessions", text: (r) => r.u + r.from, cols: [{ h: "User", r: (r) => `<b class="mono nm">${r.u}</b>` }, { h: "Via", r: (r) => (r.forge ? `<span class="badge b-acc">${r.via}</span>` : r.via) }, { h: "From", r: (r) => `<span class="mono sm">${r.from}</span>` }, { h: "Signed in", r: (r) => r.since + " h ago" }, { h: "Idle", r: (r) => r.idle }, { h: "", r: (r) => `<button class="btn sm danger" data-confirm="Sign out ${r.u}|End this ${r.via} session and its processes?|Sign out|danger">Sign out</button>` }] });
    const startup = (x) => table(x, { rows: (win ? [["ForgeAgent", "Service", "Automatic", true, "high"], ["ErpSync", "Service", "Automatic (delayed)", true, "medium"], ["OneDrive", "Run key (HKLM)", "At sign-in", false, "low"], ["\\Forge\\PruneLogs", "Scheduled task", "Daily 03:00", true, "low"], ["SecurityHealth", "Run key (HKLM)", "At sign-in", true, "low"]] : [["forge-agent.service", "systemd unit", "multi-user.target", true, "high"], ["docker.service", "systemd unit", "multi-user.target", !!n.docker, "high"], ...ss.filter((s) => s.kind === "daemon").map((s) => [`forge-${s.name}.service`, "systemd unit", "multi-user.target", true, "medium"]), ["@reboot /opt/scripts/warm-cache.sh", "crontab (deploy)", "at boot", true, "low"], ["snapd.service", "systemd unit", "multi-user.target", false, "low"], ["rc.local", "rc-local.service", "legacy", false, "low"]]).map(([name, type, when, on, impact]) => ({ name, type, when, on, impact })), noun: "startup items", text: (r) => r.name, quick: { get: (r) => (r.on ? "enabled" : "disabled") }, facets: [{ label: "Type", get: (r) => r.type }], cols: [{ h: "Name", r: (r) => `<span class="mono nm">${esc(r.name)}</span>` }, { h: "Type", r: (r) => r.type }, { h: "Runs", r: (r) => r.when }, { h: "Boot impact", r: (r) => badge(r.impact === "high" ? "degraded" : "ok", r.impact) }, { h: "Enabled", r: (r) => (r.name.startsWith("forge-agent") || r.name === "ForgeAgent" ? '<span class="xs faint">required</span>' : `<button class="switch ${r.on ? "on" : ""}" role="switch" aria-label="Enabled"></button>`) }] });
    tabs(b.querySelector("#tmt"), [
      { id: "proc", label: "Processes", icon: "cpu", count: P.length, render: procs },
      { id: "perf", label: "Performance", icon: "activity", render: perf },
      { id: "ports", label: "Ports", icon: "net", render: ports },
      { id: "users", label: win ? "Users & sessions" : "Sessions", icon: "user", render: users },
      { id: "startup", label: "Startup", icon: "power", render: startup },
    ]);

    /* Live refresh: nudge values in place; stop when the tab is left. */
    let timer = null;
    const tick = () => {
      if (!b.isConnected) { clearInterval(timer); return; }
      ["cpu", "mem", "disk", "net"].forEach((k) => { live[k].push(Math.max(1, Math.min(99, live[k][live[k].length - 1] + (rnd() - 0.5) * 8))); live[k].shift(); const sp = b.querySelector(`[data-sp="${k}"]`); if (sp) sp.innerHTML = spark(live[k], sp.dataset.c, 160, 30); });
      const set = (k, v) => b.querySelectorAll(`[data-lv="${k}"]`).forEach((e) => (e.textContent = v));
      set("cpu", Math.round(live.cpu.at(-1)) + "%"); set("mem", Math.round(live.mem.at(-1)) + "%"); set("disk", Math.round(live.disk.at(-1)) + " MB/s"); set("net", Math.round(live.net.at(-1)) + " Mb/s");
      P.forEach((p) => { if (p.state === "T" || p.state === "Z") return; p.cpu = Math.max(0, +(p.cpu + (rnd() - 0.5) * Math.max(0.6, p.cpu * 0.3)).toFixed(1)); set(`p${p.pid}c`, p.cpu.toFixed(1) + "%"); set(`p${p.pid}m`, kmb(p.mem + (rnd() - 0.5) * 2)); });
      for (let i = 0; i < n.cores; i++) { const e = b.querySelector(`[data-lv="core${i}"]`); if (e) e.textContent = Math.max(1, Math.min(99, parseInt(e.textContent) + Math.round((rnd() - 0.5) * 10))) + "%"; }
    };
    const start = (ms) => { clearInterval(timer); if (+ms && n.status !== "offline") timer = setInterval(tick, +ms); };
    b.querySelector("[data-iv]").addEventListener("change", (e) => start(e.target.value));
    start(2000);
  }
  function filesView(b, n) {
    const files = [["forge/", "—", "2d", null], ["postgresql/", "—", "30d", null], ["agent.toml", "1 KB", "2d", "toml"], ["placement.json", "2 KB", "1h", "json"], ["compose.yml", "1 KB", "3d", "yaml"], ["backup.sh", "2 KB", "40d", "shell"]];
    const content = { toml: '[agent]\nserver = "https://forge.example.com"\nnode_group = "data"\n\n[docker]\nprune = "weekly"\n', json: JSON.stringify({ node: n.name, group: groupOf(n.group)?.name, replicas: [{ service: "postgres", env: "production", slot: 1 }, { service: "redis", env: "production", slot: 1 }] }, null, 2), yaml: "services:\n  exporter:\n    image: prom/node-exporter:1.8.2\n", shell: "#!/bin/sh\npg_dump -Fc app > /backups/app-$(date +%F).dump\n" };
    b.innerHTML = `<div class="split"><div>${card(`<span class="mono">/etc/forge</span>`, `<table class="t"><tbody>${files.map(([f, s, m, l]) => `<tr class="${l ? "click" : ""}" data-f="${f}|${l || ""}"><td data-label="Name">${ic(f.endsWith("/") ? "folder" : "file")} <span class="mono">${f}</span></td><td data-label="Size">${s}</td><td data-label="Modified" class="muted">${m} ago</td></tr>`).join("")}</tbody></table>`, { pad: false, right: `<button class="btn sm">${ic("upload")}Upload</button>` })}</div><div id="fe">${card("", empty("file", "Open a file", "Click a file to edit it in the editor."))}</div></div>`;
    b.addEventListener("click", (e) => { const r = e.target.closest("[data-f]"); if (!r) return; const [f, l] = r.dataset.f.split("|"); if (!l) return; const fe = b.querySelector("#fe"); fe.innerHTML = `<div id="fed"></div><div class="row mt"><span class="grow"></span><button class="btn" data-toast="Reverted">Revert</button><button class="btn pri" data-toast="Saved ${f} on ${n.name}">Save</button></div>`; U.editor(fe.querySelector("#fed"), { value: content[l], language: l === "toml" ? "ini" : l, file: f, height: 360 }); });
  }

  /* ---------- Docker ---------- */
  /* Every container on the Docker nodes; the Docker page and the container page share this list. */
  const containers = () => {
    const ctrs = [];
    D.services.filter((s) => (s.kind === "container" || s.kind === "stack") && s.replicas[1]).forEach((s) => s.nodes.forEach((n, i) => ctrs.push({ id: `${s.id}.${i + 1}`, name: `${s.name}.${i + 1}`, full: `forge-${projOfSvc(s).name.toLowerCase().replace(/[^a-z0-9]+/g, "-")}-${envOf(s.env).name}-${s.name}-${i + 1}`, image: s.kind === "stack" ? "grafana/grafana:11.2.0" : s.image, node: n, state: s.status === "failed" || s.status === "stopped" ? "exited" : s.replicas[0] < s.replicas[1] && i === 0 ? "restarting" : "running", svc: s, ports: s.port || "", cpu: Math.round(s.cpu / s.nodes.length), mem: Math.round(s.mem / s.nodes.length) })));
    ctrs.push({ id: "portainer_agent", name: "portainer_agent", full: "portainer_agent", image: "portainer/agent:2.21", node: "n6", state: "running", svc: null, ports: "9001", cpu: 0, mem: 18 }, { id: "test-nginx", name: "test-nginx", full: "test-nginx", image: "nginx:alpine", node: "n4", state: "exited", svc: null, ports: "", cpu: 0, mem: 0 });
    return ctrs;
  };
  const ctrTone = { running: "running", exited: "stopped", restarting: "degraded" };
  const ctrHref = (c, tab) => `container.html?id=${encodeURIComponent(c.id)}${tab ? `#${tab}` : ""}`;

  function dockerView(b, nodeId) {
    const ctrs = containers();
    const f = (x) => !nodeId || x.node === nodeId;
    const nodeFacet = nodeId ? [] : [{ label: "Node", get: (x) => nodeOf(x.node).name }];
    const byNode = nodeId ? null : [{ label: "Node", get: (x) => nodeOf(x.node).name, render: (k, m) => `${ic("server")}<span>${esc(k)}</span>${grpChip(nodeOf(m[0].node).group)}`, aside: (k, m) => `<span class="xs faint">${clusterOf(nodeOf(m[0].node).cluster).name}</span>` }];
    b.innerHTML = `<div id="dk"></div>`;
    tabs(b.querySelector("#dk"), [
      { id: "containers", label: "Containers", icon: "box", count: ctrs.filter(f).length, render: (x) => table(x, { rows: ctrs.filter(f), noun: "containers", placeholder: "Search name or image", onRow: (r) => (location.href = ctrHref(r)), text: (r) => `${r.name} ${r.full} ${r.image}`, quick: { get: (r) => r.state }, facets: [...nodeFacet, { label: "Managed", get: (r) => (r.svc ? "Forge" : "Unmanaged") }, { label: "Project", get: (r) => (r.svc ? projOfSvc(r.svc).name : "—") }], groupBy: byNode, cols: [{ h: "Name", r: (r) => `<a class="mono nm" href="${ctrHref(r)}" title="${esc(r.full)}">${esc(r.name)}</a>`, sort: (r) => r.name }, { h: "State", r: (r) => badge(ctrTone[r.state], r.state) }, { h: "Image", r: (r) => `<span class="mono sm">${esc(r.image)}</span>` }, { h: "Ports", r: (r) => `<span class="mono sm">${r.ports}</span>` }, { h: "CPU", r: (r) => r.cpu + "%", sort: (r) => r.cpu }, { h: "Mem", r: (r) => mb(r.mem), sort: (r) => r.mem }, { h: "Service", r: (r) => (r.svc ? `<a href="${svcHref(r.svc)}">${esc(r.svc.name)}</a> <span class="xs faint">${esc(envOf(r.svc.env).name)}</span>` : `<button class="btn sm" data-toast="Adopt: choose an environment">Adopt</button>`) }, { h: "", r: (r) => `<div class="row" style="gap:2px"><a class="btn sm ghost" aria-label="Logs" href="${ctrHref(r, "logs")}">${ic("logs")}</a><button class="btn sm ghost" aria-label="Exec">${ic("terminal")}</button><button class="btn sm ghost" aria-label="Restart" data-toast="docker restart queued">${ic("restart")}</button></div>` }] }) },
      { id: "images", label: "Images", icon: "image", count: D.images.filter(f).length, render: (x) => table(x, { rows: D.images.filter(f), noun: "images", text: (r) => r.repo + r.tag, quick: { get: (r) => (r.used ? "in use" : "unused") }, facets: nodeFacet, groupBy: byNode, cols: [{ h: "Repository", r: (r) => `<span class="mono nm">${esc(r.repo)}</span>`, sort: (r) => r.repo }, { h: "Tag", r: (r) => `<span class="mono">${esc(r.tag)}</span>` }, { h: "Size", r: (r) => r.size + " MB", sort: (r) => r.size }, { h: "Created", r: (r) => ago(r.created) }, { h: "", r: (r) => (r.used ? '<span class="badge b-ok">in use</span>' : `<button class="btn sm danger" data-toast="docker image rm queued">Remove</button>`) }], actions: `<button class="btn sm" data-confirm="Prune unused images|Remove ${D.images.filter((i) => !i.used).length} unused images?|Prune">Prune</button>` }) },
      { id: "volumes", label: "Volumes", icon: "hdd", count: D.volumes.filter(f).length, render: (x) => table(x, { rows: D.volumes.filter(f), noun: "volumes", text: (r) => r.name, quick: { get: (r) => (r.svc ? "attached" : "orphan") }, facets: nodeFacet, groupBy: byNode, cols: [{ h: "Name", r: (r) => `<span class="mono nm">${r.name}</span>` }, { h: "Driver", r: (r) => r.driver }, { h: "Size", r: (r) => r.size }, { h: "Used by", r: (r) => (r.svc ? `<a href="${svcHref(svcOf(r.svc))}">${svcOf(r.svc).name}</a>` : '<span class="badge b-warn">orphan</span>') }, { h: "Backup", r: (r) => r.backup }, { h: "", r: () => `<button class="btn sm" data-toast="Backup queued">Back up</button>` }] }) },
      { id: "networks", label: "Networks", icon: "net", count: D.dnets.filter(f).length, render: (x) => table(x, { rows: D.dnets.filter(f), noun: "networks", text: (r) => r.name, quick: { get: (r) => r.scope }, facets: [...nodeFacet, { label: "Driver", get: (r) => r.driver }], groupBy: byNode, cols: [{ h: "Name", r: (r) => `<span class="mono nm">${r.name}</span>` }, { h: "Driver", r: (r) => r.driver }, { h: "Scope", r: (r) => r.scope }, { h: "Subnet", r: (r) => `<span class="mono">${r.subnet}</span>` }, { h: "Containers", r: (r) => r.attached }], actions: info(...TIP.dockernets) }) },
    ]);
  }
  pages.docker = () => {
    const p = shell({ nav: "docker", crumbs: [["Docker"]] });
    p.innerHTML = `${phead("Docker", "Containers, images, volumes and networks on every Docker node, nested by node. Forge runs the docker CLI through each agent.")}<div id="dv"></div>`;
    dockerView(p.querySelector("#dv"));
  };

  /* ---------- Container ---------- */
  // Range: [label, points, minutes]
  const RANGES = { "1h": ["60m ago", 60, 60], "6h": ["6h ago", 72, 360], "24h": ["24h ago", 96, 1440], "7d": ["7d ago", 84, 10080] };
  const copyBtn = (what) => `<button type="button" class="vbtn" data-toast="Copied ${what}" title="Copy ${what}" aria-label="Copy ${what}">${ic("copy")}</button>`;

  /* One metric over time. lines: [{ label, color, vals, now }] on a shared scale. */
  const histChart = (title, lines, max, from) => {
    const w = 600, h = 110, mx = Math.max(...lines.flatMap((l) => l.vals), 0.1) * 1.2;
    const pts = (v) => v.map((x, i) => `${((i / (v.length - 1)) * w).toFixed(1)},${(h - (x / mx) * h).toFixed(1)}`).join(" ");
    return `<div class="ct-hist"><div class="ct-hist-h"><b>${title}</b>${lines.map((l) => `<span><i style="background:${l.color}"></i>${l.label ? `${l.label} ` : ""}<span class="mono">${l.now}</span></span>`).join("")}</div>
      <svg viewBox="0 0 ${w} ${h}" preserveAspectRatio="none" role="img" aria-label="${title} history">${[0.02, 0.5, 0.98].map((g) => `<line x1="0" x2="${w}" y1="${h * g}" y2="${h * g}" stroke="var(--line)" stroke-dasharray="3 4" vector-effect="non-scaling-stroke"/>`).join("")}${lines.map((l) => `<polyline points="0,${h} ${pts(l.vals)} ${w},${h}" fill="${l.color}" fill-opacity=".08"/><polyline points="${pts(l.vals)}" fill="none" stroke="${l.color}" stroke-width="1.8" vector-effect="non-scaling-stroke"/>`).join("")}</svg>
      <div class="ct-hist-f"><span>${from}</span><span>peak ${max(Math.max(...lines.flatMap((l) => l.vals)))}</span><span>now</span></div></div>`;
  };

  /* A container's output as a console: oldest first, on the newest line until you scroll up. `note` says why it is not stored. */
  const LIVE_LINES = [["INF", "lv-inf", "worker.control: sync with worker@lab-l"], ["INF", "lv-inf", "worker.consumer: heartbeat received from worker@lab-m"], ["INF", "lv-inf", "Task parse_document succeeded in 1.84 s"], ["WRN", "lv-wrn", "worker.consumer: missed heartbeat from worker@lab-m"], ["DBG", "lv-dbg", "Prefetch count set to 4"], ["ERR", "lv-err", "Task parse_document failed: file is not a valid PDF"]];
  function liveLog(b, k, { note, running }) {
    const pick = [0, 1, 2, 0, 3, 2, 0, 4, 2, 1, 0, 5, 2];
    const lines = Array.from({ length: 80 }, (_, i) => ({ ts: Date.now() - (running ? 0 : 26 * 60000) - i * 47000, l: LIVE_LINES[pick[i % pick.length]] })).reverse();
    let q = "", follow = running, n = 0;
    b.innerHTML = `${note ? `<div class="mb ct-env">${hint(note, "", "info")}</div>` : ""}<section class="card seq"><div class="seq-top">
        <label class="fsearch seq-q">${ic("search")}<input data-lq placeholder="Filter lines" aria-label="Filter lines"></label>
        <div class="seq-ctl">${note ? "" : `<a class="fbtn" href="logs.html">${ic("ext")}<span>Open in Logs</span></a>`}<select class="input" aria-label="Lines"><option>Last 500 lines</option><option>Last 100 lines</option><option>Last 2000 lines</option><option>Last 5000 lines</option></select><button type="button" class="fbtn live" data-follow ${running ? "" : 'disabled title="The container is not running"'}><span class="ldot"></span><span>Live</span></button><button type="button" class="fbtn" data-toast="Copied the lines shown">${ic("copy")}<span>Copy</span></button></div></div>
      <div class="ct-out" data-ll role="log" tabindex="0" aria-label="Output"></div><div class="pager"><span class="muted sm" data-lc></span></div></section>`;
    const draw = () => {
      const shown = lines.filter((x) => x.l[2].toLowerCase().includes(q));
      b.querySelector("[data-follow]").classList.toggle("on", follow);
      const out = b.querySelector("[data-ll]"), end = out.scrollHeight - out.scrollTop - out.clientHeight < 40;
      out.innerHTML = shown.map((x) => `<div class="ct-row ${x.l[1]}"><time>${new Date(x.ts).toLocaleTimeString([], { hour12: false })}</time><b>${x.l[0]}</b><span>${esc(x.l[2])}</span></div>`).join("") || `<div class="ct-row"><span>No lines match.</span></div>`;
      if (end) out.scrollTop = out.scrollHeight;
      b.querySelector("[data-lc]").innerHTML = `Showing <b>${shown.length}</b> of ${lines.length} lines${note ? ", read from the node" : ""}${follow ? " · live" : ""}`;
    };
    b.querySelector("[data-lq]").addEventListener("input", (e) => { q = e.target.value.trim().toLowerCase(); draw(); });
    b.querySelector("[data-follow]").addEventListener("click", () => { follow = !follow; draw(); });
    const iv = setInterval(() => {
      if (!document.body.contains(b)) return clearInterval(iv);
      if (!follow) return;
      lines.push({ ts: Date.now(), l: LIVE_LINES[pick[n++ % pick.length]] });
      draw();
    }, 2500);
    draw();
  }

  pages.container = () => {
    const all = containers();
    const k = all.find((x) => x.id === (qs("id") || "w3.1"));
    const n = k && nodeOf(k.node);
    const p = shell({ nav: "nodes", crumbs: [["Nodes", "nodes.html"], ...(n ? [[n.name, `node.html?id=${n.id}#docker`]] : []), [k ? k.full : "Container"]] });
    if (!k) { p.innerHTML = card("", empty("box", "Container not found", "It was removed, or it is not a container on this node.", `<a class="btn" href="docker.html">Back to Docker</a>`)); return; }

    const s = k.svc, e = s && envOf(s.env), pr = e && projOf(e.project);
    const offline = n.status === "offline", state = qs("state") || k.state;
    const up = state === "running" && !offline, exited = state === "exited";
    const hash = [...k.full].reduce((a, c) => (a * 31 + c.charCodeAt(0)) >>> 0, 7);
    const cid = (hash.toString(16) + (hash * 7919 % 0xffffffff).toString(16)).padEnd(12, "0").slice(0, 12);
    const stack = s && s.kind === "stack", vols = s ? D.volumes.filter((v) => v.svc === s.id) : [];
    const port = String(k.ports || "");
    const mounts = [...vols.map((v) => ["volume", v.name, "/data", "rw"]), ...(s ? [["volume", `${s.name}_cache`, "/app/.cache", "rw"], ["bind", `/etc/forge/${s.name}/config.yml`, "/app/config.yml", "ro"]] : [])];
    const nets = s ? [[`forge-${pr.id}-${e.id}`, "bridge", "172.20.0.14"], ["forge-mesh", "wireguard", "198.51.100.14"]] : [["bridge", "bridge", "172.17.0.3"]];
    const labels = [
      ...(s ? [["forge.managed", "true", "Forge"], [stack ? "forge.stack" : "forge.app", `${e.name}/${s.name}`, "Forge"], ["forge.release", "42", "Forge"], ["com.docker.compose.project", `forge-${e.name}-${s.name}`, "Compose"], ["com.docker.compose.service", s.name, "Compose"], ["com.docker.compose.container-number", k.id.split(".")[1], "Compose"]] : []),
      ["org.opencontainers.image.source", `https://example.com/${k.image.split(":")[0].split("/").pop()}`, "Image"], ["org.opencontainers.image.version", k.image.split(":")[1] || "latest", "Image"], ["org.opencontainers.image.licenses", "Apache-2.0", "Image"],
    ];
    const env = s ? [["APP_ENV", e.name], ["DATABASE_URL", "postgres://app@postgres:5432/app"], ["LOG_LEVEL", "info"], ["PORT", port || "8080"], ["REDIS_URL", "redis://redis:6379"], ["S3_ENDPOINT", "http://rustfs:9000"], ["TZ", "UTC"], ["WORKER_CONCURRENCY", "8"]] : [["NGINX_VERSION", "1.27.2"], ["PATH", "/usr/local/sbin:/usr/local/bin:/usr/bin"]];

    const off = offline ? `disabled title="${n.name} is offline"` : "";
    p.innerHTML = `<div class="phead ct-head"><div class="ph-t"><h1>${tile(s ? s.name[0].toUpperCase() : "", pr ? pr.color : "var(--muted)", s ? "" : "box")}<span class="ct-name">${esc(k.full)}</span> ${offline ? badge("offline", "node offline") : badge(ctrTone[state], state)}</h1>
        <p class="row wrap">${s ? (stack ? kind("stack") : kind("container")) : `<span class="badge b-line">${ic("box")}Unmanaged</span>`}<span class="mono sm ct-img">${esc(k.image)}</span><span class="ct-id"><span class="mono sm">${cid}</span>${copyBtn("container ID")}</span><span class="sm faint">${exited ? "stopped 26m ago" : state === "restarting" ? "started 40s ago" : "started 5d ago"}</span></p></div>
      <div class="acts">${exited ? `<button class="btn" data-toast="docker start queued" ${off}>${ic("play")}Start</button>` : `<button class="btn" data-confirm="Stop ${esc(k.full)}?|Anything that connects to it loses this upstream until it is started again.|Stop" ${off}>${ic("stop")}Stop</button>`}<button class="btn" data-confirm="Restart ${esc(k.full)}?|Expect a short outage of this container.|Restart" ${off}>${ic("restart")}Restart</button><div class="btngroup"><button class="btn" id="cterm" ${off || (up ? 'title="Open a shell in the container (docked)"' : 'disabled title="The container is not running"')}>${ic("terminal")}Terminal</button><button class="btn" id="clogs" title="Tail logs (docked)" ${off}>${ic("logs")}Logs</button></div><button class="btn danger" data-confirm="Remove ${esc(k.full)}?|Stops and deletes the container on ${n.name}. Volumes and bind-mounted data are kept.${s ? ` Deploy ${esc(s.name)} again to recreate it.` : ""}|Remove|danger" ${off}>${ic("trash")}Remove</button></div></div>
      ${offline ? "" : exited ? `<div class="mb">${hint(`Exited with code <b>1</b> 26 minutes ago. Check the last lines of the log before starting it again.`, "bad", "alert")}</div>` : state === "restarting" ? `<div class="mb">${hint(`Restarted 6 times in the last 10 minutes. The last exit code was <b>137</b> (killed, usually out of memory).`, "warn", "alert")}</div>` : ""}
      ${s || offline ? "" : `<div class="mb">${hint(`Forge did not create this container. Adopt it to manage it as a service, with deploys, variables and alerts.<div class="row mt"><button class="btn sm" data-toast="Adopt: choose an environment">${ic("plus")}Adopt</button></div>`, "", "info")}</div>`}<div id="ctb"></div>`;
    if (offline) { p.querySelector("#ctb").innerHTML = card("", empty("server", `${n.name} is offline`, "The node's agent must be online to inspect, log into or control its containers.", `<a class="btn" href="node.html?id=${n.id}">Open node</a>`)); return; }

    // Forge keeps the output of services marked "Collect output in Forge" (D-191); anything else is read from the node.
    const stored = s && !stack && qs("logs") !== "off";
    const logNote = stack ? "<span class=\"grow\"><b>Read from the node, not stored.</b> Forge does not keep the output of stack containers. Lines are gone when the container is removed.</span>" : s ? `<span class="grow"><b>Read from the node, not stored.</b> Collection is off for ${esc(s.name)}. Turn it on to search older lines and keep them after a deploy.</span><button type="button" class="btn sm" data-toast="Collecting output of ${esc(s.name)}">${ic("logs")}Collect output</button>` : '<span class="grow"><b>Read from the node, not stored.</b> Forge keeps output only for services. Adopt this container to collect it.</span>';
    const target = [{ id: k.id, label: `${k.full} on ${n.name}` }];
    p.querySelector("#cterm").onclick = () => U.dock.open({ kind: "term", title: k.name, targets: target, prompt: "/app #", banner: `docker exec -it ${k.full} /bin/sh` });
    p.querySelector("#clogs").onclick = () => U.dock.open({ kind: "logs", title: k.name, targets: target });

    const line = (icon, title, sub, right) => `<div class="ct-line">${ic(icon, "faint")}<div class="grow"><div class="mono trunc" title="${esc(title)}">${esc(title)}</div>${sub ? `<div class="xs faint">${sub}</div>` : ""}</div>${right || ""}</div>`;
    const cpu = Math.max(k.cpu, 1), mem = Math.max(k.mem, 12);
    const live = (vals, color, cap, unit) => U.viz.mini({ vals, color, cap, unit });
    const overview = (b) => {
      const facts = [
        ...(s ? [["Service", `<a href="${svcHref(s)}">${esc(s.name)}</a>`], ["Environment", `<a href="project.html?id=${pr.id}">${esc(pr.name)}</a> <span class="faint">/</span> <a href="environment.html?id=${e.id}">${esc(e.name)}</a>`]] : [["Service", '<span class="muted">Not managed by Forge</span>']]),
        ["Node", `<a href="node.html?id=${n.id}">${n.name}</a> ${grpChip(n.group)}`],
        ["Health", exited ? "—" : s ? badge(state === "restarting" ? "unhealthy" : "healthy") : '<span class="muted">No health check</span>'],
        ["Restart policy", `<span class="mono">${s ? "unless-stopped" : "no"}</span>`],
        [exited ? "Stopped" : "Started", exited ? "26m ago" : state === "restarting" ? "40s ago" : "5d ago"], ["Created", "5d ago"],
        ...(exited ? [] : [["PID", '<span class="mono">9645</span>']]),
      ];
      b.innerHTML = `<div class="split ct"><div class="col">
          <div class="grid g3">${up ? kpi("CPU", `${k.cpu}%`, "100% = one core", "cpu", "", live(series(24, cpu, Math.max(4, cpu / 2), 3), "acc", "CPU · 24h", "%")) + kpi("Memory", mb(k.mem), `of ${n.ram} GB`, "db", "", live(series(24, mem, mem / 8, 5), "acc2", "Memory · 24h", " MB")) + kpi("Network in", "1.9 KB/s", "out 800 B/s", "net", "", live(series(24, 19, 12, 9), "ok", "Network in · 24h", "")) : ["CPU|cpu", "Memory|db", "Network in|net"].map((x) => { const [l, i] = x.split("|"); return `<div class="card kpi"><div class="k-txt"><div class="l"><span class="k-ic">${ic(i)}</span>${l}</div><div class="v faint">—</div><div class="s">${exited ? "not running" : "restarting"}</div></div></div>`; }).join("")}</div>
          <div id="cth"></div>
          ${card(`Mounts <span class="badge">${mounts.length}</span>`, mounts.length ? `<div class="ct-mounts">${mounts.map(([t, src, dst, m]) => `<div class="ct-mount"><span class="badge ${t === "volume" ? "b-acc" : "b-line"}">${ic(t === "volume" ? "hdd" : "folder")}${t}</span><span class="ct-src"><span class="mono trunc" title="${esc(src)}">${esc(src)}</span>${copyBtn("source")}</span><span class="ct-dst">${ic("right", "faint")}<span class="mono trunc" title="${esc(dst)}">${esc(dst)}</span></span><span class="badge b-line" title="${m === "ro" ? "Read-only" : "Read and write"}">${m === "ro" ? `${ic("lock")}read-only` : "read-write"}</span></div>`).join("")}</div>` : empty("hdd", "No mounts", "Data written inside the container is lost when it is removed."), { icon: "hdd", pad: !mounts.length })}
        </div><div class="col">
          ${card("Details", `<dl class="dl">${facts.map(([a, v]) => `<dt>${a}</dt><dd>${v}</dd>`).join("")}</dl>`, { icon: "info" })}
          ${card("Ports", port ? line("ext", `${port} → ${port}`, "tcp · all interfaces", copyBtn("host port")) : '<span class="muted sm">No published ports. Reachable only on its networks.</span>', { icon: "globe" })}
          ${card(`Networks <span class="badge">${nets.length}</span>`, nets.map(([a, d, ip]) => line("net", a, d, exited ? "" : `<span class="mono sm muted">${ip}</span>${copyBtn("IP address")}`)).join(""), { icon: "net" })}
        </div></div>`;
      const hist = (r) => {
        const [from, pts, mins] = RANGES[r], seed = pts, one = (v) => v.toFixed(1);
        // An exited container stopped 26 minutes ago: nothing after that
        const past = (...a) => series(pts, ...a).map((v, i) => (exited && (pts - 1 - i) * (mins / pts) < 26 ? 0 : v));
        b.querySelector("#cth").innerHTML = card("Resource history", `<div class="ct-hists">${histChart("CPU", [{ color: "var(--accent)", vals: past(cpu, Math.max(4, cpu / 2), seed), now: up ? `${k.cpu}%` : "—" }], (v) => `${v}%`, from)}${histChart("Memory", [{ color: "var(--accent-2)", vals: past(mem, mem / 8, seed + 1), now: up ? mb(k.mem) : "—" }], mb, from)}${histChart("Network", [{ label: "in", color: "var(--ok)", vals: past(19, 14, seed + 2).map((x) => x / 10), now: up ? "1.9 KB/s" : "—" }, { label: "out", color: "var(--violet)", vals: past(8, 6, seed + 3).map((x) => x / 10), now: up ? "0.8 KB/s" : "—" }], (v) => `${one(v)} KB/s`, from)}</div>`, { icon: "activity", right: `<div class="seg" aria-label="Time range">${Object.keys(RANGES).map((x) => `<button type="button" data-hr="${x}" class="${x === r ? "on" : ""}">${x}</button>`).join("")}</div>` });
      };
      b.addEventListener("click", (ev) => { const r = ev.target.closest("[data-hr]"); if (r) hist(r.dataset.hr); });
      hist("6h");
    };

    const environment = (b) => {
      let shown = false;
      const draw = () => {
        b.innerHTML = `<div class="mb ct-env">${hint(`<span class="grow">${s ? `These are the values the container started with. Change them on <a href="${svcHref(s)}#vars">${esc(s.name)} › Variables</a>, then deploy.` : "These are the values the container started with. They cannot be changed on a running container."}</span><button type="button" class="btn sm" data-reveal>${ic(shown ? "lock" : "eye")}${shown ? "Hide values" : "Reveal values"}</button>`, "", "info")}</div><div data-et></div>`;
        table(b.querySelector("[data-et]"), { rows: env, noun: "variables", placeholder: "Search names", text: (r) => r[0], cols: [{ h: "Name", r: (r) => `<span class="mono nm">${esc(r[0])}</span>`, sort: (r) => r[0] }, { h: "Value", r: (r) => (shown ? `<span class="mono ct-wrap">${esc(r[1])}</span>` : '<span class="mono faint">••••••••••••</span>') }, { h: "", w: "48px", r: (r) => (shown ? copyBtn(r[0]) : "") }] });
      };
      b.addEventListener("click", (ev) => { if (!ev.target.closest("[data-reveal]")) return; shown = !shown; if (shown) toast("Values revealed (audited)", "eye"); draw(); });
      draw();
    };

    tabs("#ctb", [
      { id: "overview", label: "Overview", icon: "eye", render: overview },
      { id: "logs", label: "Logs", icon: "logs", render: (b) => liveLog(b, k, { note: stored ? "" : logNote, running: up }) },
      { id: "environment", label: "Environment", icon: "key", count: env.length, render: environment },
      { id: "labels", label: "Labels", icon: "tag", count: labels.length, render: (b) => table(b, { rows: labels, noun: "labels", placeholder: "Search labels", text: (r) => `${r[0]} ${r[1]}`, quick: { get: (r) => r[2] }, cols: [{ h: "Label", r: (r) => `<span class="mono nm">${esc(r[0])}</span>`, sort: (r) => r[0] }, { h: "Value", r: (r) => `<span class="mono ct-wrap">${esc(r[1])}</span>` }, { h: "Set by", r: (r) => `<span class="badge ${r[2] === "Forge" ? "b-acc" : "b-line"}">${r[2]}</span>`, sort: (r) => r[2] }, { h: "", w: "48px", r: () => copyBtn("value") }] }) },
    ]);
  };

  /* ---------- Logs (Seq-style) ---------- */
  pages.logs = () => {
    const p = shell({ nav: "logs", crumbs: [["Logs"]] });
    p.innerHTML = `${phead("Logs", "Structured events from every service: CLEF/Seq ingest, container output, journald and the Windows event log.", `<button class="btn" data-toast="Saved as signal">${ic("bell")}Alert on this search</button>`, ["Searching logs", "<p>Type text, or a property query like <code>StatusCode=\"503\"</code>, and press Enter.</p><p>Click a level to filter, a histogram bar to zoom into that minute, or <b>= filter</b> on any property of an event.</p>"])}<div id="lg"></div>`;
    U.logView(p.querySelector("#lg"), { services: D.services.filter((s) => s.replicas[1] && s.nodes.length), nodeName: (id) => nodeOf(id).name, groupsForTree: treeGroups(D.services.filter((s) => s.nodes.length)) });
  };

  /* ---------- Domains ---------- */
  const domainsTable = (el, rows) => table(el, { rows, noun: "domains", text: (d) => d.host, quick: { get: (d) => d.tls }, facets: [{ label: "Project", get: (d) => projOfSvc(svcOf(d.svc)).name }, { label: "DNS", get: (d) => d.dns }, { label: "Proxy", get: (d) => d.proxy }], cols: [{ h: "Domain", r: (d) => `<a class="nm" href="#">${d.host}</a>`, sort: (d) => d.host }, { h: "Service", r: (d) => { const s = svcOf(d.svc); return `<a href="${svcHref(s)}">${esc(s.name)}</a> <span class="xs faint">${esc(envPath(s.env))}</span>`; } }, { h: "TLS", r: (d) => badge(d.tls) + (d.days != null ? ` <span class="xs faint">${d.days}d</span>` : "") }, { h: "DNS", r: (d) => badge(d.dns, d.dns === "ok" ? "resolves" : "points elsewhere") }, { h: "Proxy", r: (d) => d.proxy }], actions: `<button class="btn sm pri" id="adddom">${ic("plus")}<span class="hide-phone">Add domain</span></button>` });
  pages.domains = () => {
    const p = shell({ nav: "domains", crumbs: [["Domains & TLS"]] });
    p.innerHTML = `${phead("Domains & TLS", "Public hostnames routed by the Caddy ingress, with automatic certificates.")}<div class="grid g4 mb">${kpi("Domains", D.domains.length, "", "globe")}${kpi("Certificates valid", D.domains.filter((d) => d.tls === "valid").length, "auto-renew", "lock")}${kpi("Renew soon", D.domains.filter((d) => d.days != null && d.days < 14).length, "< 14 days", "clock", "warn")}${kpi("DNS issues", D.domains.filter((d) => d.dns !== "ok").length, "", "alert", "bad")}</div><div id="dt"></div>`;
    domainsTable("#dt", D.domains);
    p.addEventListener("click", (e) => { if (e.target.closest("#adddom")) drawer("Add domain", `<div class="field"><label>Hostname</label><input class="input" placeholder="app.example.com"></div><div class="field"><label>Service</label><select class="input">${D.services.filter((s) => s.port).map((s) => `<option>${envPath(s.env)} / ${s.name}</option>`)}</select></div><div class="field"><label>Port</label><input class="input mono" value="8080"></div><div class="setrow"><div class="grow"><b>Automatic TLS</b></div><button class="switch on" role="switch" aria-label="TLS"></button></div>${hint("Point an A record at an edge node (203.0.113.5). Forge checks DNS before requesting the certificate.", "", "info")}`, `<button class="btn" data-close>Cancel</button><button class="btn pri" data-close data-toast="Domain added; checking DNS">Add</button>`); });
  };

  /* ---------- Ingress (traffic): controllers + routes in one view ---------- */
  const ENG = { caddy: { label: "Caddy", color: "#1f9e5c", note: "Automatic HTTPS, simple config" }, traefik: { label: "Traefik", color: "#24a1c1", note: "Dynamic config, middlewares" }, nginx: { label: "Nginx", color: "#009639", note: "Proven, fine-grained tuning" } };
  const engBadge = (e) => `<span class="eng" style="--c:${ENG[e].color}"><b>${ENG[e].label[0]}</b>${ENG[e].label}</span>`;
  const ING = [
    { id: "i-srv", name: "forge-server", scope: "server", engine: "caddy", nodes: [], where: "Forge instance · 192.0.2.5", ports: "80, 443", tls: "ACME (Let's Encrypt)", status: "running", def: true },
    { id: "i-prod", name: "prod-eu-edge", scope: "cluster", cluster: "c-prod", engine: "traefik", nodes: ["n10"], where: "group edge · lab-j", ports: "80, 443", tls: "ACME DNS-01 (wildcard)", status: "running" },
    { id: "i-wp", name: "workpilot-ingress", scope: "cluster", cluster: "c-wp", engine: "nginx", nodes: ["n12", "n13"], where: "group app · lab-l, lab-m · VIP 203.0.113.10", ports: "80, 443", tls: "ACME (Let's Encrypt)", status: "running", ha: true },
    { id: "i-edge", name: "edge-native", scope: "cluster", cluster: "c-edge", engine: "caddy", nodes: ["n6"], where: "group linux · lab-f", ports: "80, 443", tls: "ACME + 1 uploaded", status: "degraded" },
  ];
  const up = (svc, port, w) => ({ kind: "service", svc, port, w: w || 100 });
  const raw = (addr, w) => ({ kind: "endpoint", addr, w: w || 100 });
  const ROUTES = [
    { ing: "i-srv", host: "forge.example.com", tls: "valid", days: 74, dns: "ok", paths: [{ p: "/", ups: [raw("127.0.0.1:55130")], opts: ["websockets"] }] },
    { ing: "i-srv", host: "docs.example.com", tls: "valid", days: 74, dns: "ok", paths: [{ p: "/", ups: [raw("127.0.0.1:4321")], opts: ["cache 1h"] }] },
    { ing: "i-prod", host: "shop.example.com", tls: "valid", days: 61, dns: "ok", paths: [{ p: "/", ups: [up("s1", 3000)], opts: ["compress"] }, { p: "/api", ups: [up("s2", 8080)], opts: ["strip prefix", "rate limit 50/s"] }, { p: "/ws", ups: [up("s2", 8081)], opts: ["websockets"] }] },
    { ing: "i-prod", host: "api.example.com", tls: "valid", days: 61, dns: "ok", paths: [{ p: "/", ups: [up("s2", 8080, 90), up("s8", 8080, 10)], opts: ["canary 10% → staging"] }] },
    { ing: "i-prod", host: "grafana.example.com", tls: "valid", days: 61, dns: "ok", paths: [{ p: "/", ups: [up("s6", 3000)], opts: ["basic auth", "IP allow-list"] }] },
    { ing: "i-prod", host: "staging.shop.example.com", tls: "valid", days: 44, dns: "ok", paths: [{ p: "/", ups: [up("s7", 3000)], opts: [] }, { p: "/api", ups: [up("s8", 8080)], opts: ["strip prefix"] }] },
    { ing: "i-wp", host: "app.workpilot.example.com", tls: "valid", days: 70, dns: "ok", paths: [{ p: "/", ups: [up("w2", 3000)], opts: ["compress"] }, { p: "/api", ups: [up("w1", 8080)], opts: ["strip prefix", "timeout 60s"] }, { p: "/files", ups: [up("w6", 9000)], opts: ["max body 100 MB"] }] },
    { ing: "i-wp", host: "api.workpilot.example.com", tls: "valid", days: 70, dns: "ok", paths: [{ p: "/", ups: [up("w1", 8080)], opts: ["CORS"] }] },
    { ing: "i-wp", host: "staging.workpilot.example.com", tls: "valid", days: 52, dns: "ok", paths: [{ p: "/", ups: [up("w10", 3000)], opts: [] }, { p: "/api", ups: [up("w9", 8080)], opts: ["strip prefix"] }] },
    { ing: "i-edge", host: "wiki.example.com", tls: "valid", days: 12, dns: "ok", paths: [{ p: "/", ups: [up("s11", 3000)], opts: [] }] },
    { ing: "i-edge", host: "invoices.example.com", tls: "valid", days: 77, dns: "mismatch", paths: [{ p: "/", ups: [raw("192.0.2.141:443"), raw("192.0.2.143:443")], opts: ["upstream HTTPS"] }] },
  ];
  const upChip = (u) => (u.kind === "service" ? `<a class="upc" href="${svcHref(svcOf(u.svc))}">${ic(KIND[svcOf(u.svc).kind].icon)}<b>${esc(svcOf(u.svc).name)}</b><span class="mono">:${u.port}</span><span class="faint xs">${esc(envOf(svcOf(u.svc).env).name)}</span>${u.w < 100 ? `<span class="badge b-or">${u.w}%</span>` : ""}</a>` : `<span class="upc raw">${ic("link")}<span class="mono">${esc(u.addr)}</span>${u.w < 100 ? `<span class="badge b-or">${u.w}%</span>` : ""}</span>`);
  const genConfig = (ing) => {
    const rs = ROUTES.filter((r) => r.ing === ing.id);
    const target = (u) => (u.kind === "service" ? `${svcOf(u.svc).name}.${envOf(svcOf(u.svc).env).name}.forge:${u.port}` : u.addr);
    if (ing.engine === "caddy") return `# Generated by Forge for ${ing.name}. Do not edit; change routes in the UI.\n` + rs.map((r) => `${r.host} {\n${r.paths.map((p) => `  handle${p.p === "/" ? "" : ` ${p.p}*`} {\n${p.opts.includes("strip prefix") ? `    uri strip_prefix ${p.p}\n` : ""}    reverse_proxy ${p.ups.map(target).join(" ")}${p.ups.length > 1 ? " {\n      lb_policy weighted_round_robin " + p.ups.map((u) => u.w).join(" ") + "\n    }" : ""}\n  }`).join("\n")}\n}`).join("\n\n") + "\n";
    if (ing.engine === "nginx") return `# Generated by Forge for ${ing.name}\n` + rs.map((r) => `server {\n  listen 443 ssl;\n  server_name ${r.host};\n  ssl_certificate /etc/forge/certs/${r.host}.pem;\n${r.paths.map((p, i) => `\n  location ${p.p} {\n    proxy_pass http://up_${r.host.split(".")[0]}_${i}${p.opts.includes("strip prefix") ? "/" : ""};\n${p.opts.includes("max body 100 MB") ? "    client_max_body_size 100m;\n" : ""}${p.opts.includes("timeout 60s") ? "    proxy_read_timeout 60s;\n" : ""}    proxy_set_header Host $host;\n  }`).join("\n")}\n}`).join("\n\n") + "\n";
    return `# Generated by Forge for ${ing.name} (Traefik dynamic config)\nhttp:\n  routers:\n${rs.flatMap((r) => r.paths.map((p, i) => `    ${r.host.split(".")[0]}-${i}:\n      rule: "Host(\`${r.host}\`)${p.p === "/" ? "" : ` && PathPrefix(\`${p.p}\`)`}"\n      service: ${r.host.split(".")[0]}-${i}\n      tls: { certResolver: forge }\n${p.opts.includes("strip prefix") ? `      middlewares: [strip-${i}]\n` : ""}`)).join("")}  services:\n${rs.flatMap((r) => r.paths.map((p, i) => `    ${r.host.split(".")[0]}-${i}:\n      loadBalancer:\n        servers:\n${p.ups.map((u) => `          - url: http://${target(u)}`).join("\n")}\n`)).join("")}`;
  };

  function routeDrawer(r, ing) {
    const R = r || { host: "", paths: [{ p: "/", ups: [up("w2", 3000)], opts: [] }] };
    const OPTS = [["strip prefix", "Remove the matched path before proxying"], ["websockets", "Allow Upgrade: websocket"], ["sticky", "Pin a client to one member (cookie)"], ["compress", "gzip / zstd responses"], ["basic auth", "Ask for a username and password"], ["rate limit", "100 req/s per client IP"], ["CORS", "Answer preflight requests"], ["max body 100 MB", "Largest request body accepted"], ["timeout 60s", "Upstream read timeout"]];
    const svcOpts = (sel, raw) => D.services.filter((s) => s.port).map((s) => `<option ${s.id === sel ? "selected" : ""}>${esc(envPath(s.env))} / ${esc(s.name)}</option>`).join("") + `<option ${raw ? "selected" : ""}>Raw endpoint (ip:port)…</option>`;
    const epRow = (u) => `<div class="uprow">${ic("right", "faint")}<select class="input" aria-label="Target">${svcOpts(u.svc, u.kind !== "service")}</select><input class="input mono" value="${u.kind === "service" ? u.port : esc(u.addr.split(":")[1])}" aria-label="Port"><label class="upw"><input class="input mono" value="${u.w}" aria-label="Weight"><span>%</span></label><button type="button" class="vbtn del" data-rmep aria-label="Remove endpoint" title="Remove endpoint">${ic("x")}</button></div>`;
    const pathCard = (p, i) => `<div class="pathcard">
      <div class="pc-h"><span class="pc-n">${i + 1}</span><label class="pc-path">${ic("link")}<input class="input mono" value="${esc(p.p)}" aria-label="Path" placeholder="/api"></label><button type="button" class="vbtn del" data-rmpath aria-label="Remove path rule" title="Remove path rule">${ic("trash")}</button></div>
      <div class="pc-sec"><div class="pc-l">Endpoints <span class="faint">· traffic is split by weight</span></div><div class="uphead"><span></span><span>Target</span><span>Port</span><span>Weight</span><span></span></div><div class="ups">${p.ups.map(epRow).join("")}</div><button type="button" class="pc-add" data-addep>${ic("plus")}Add endpoint</button></div>
      <div class="grid g2 pc-sec"><div class="field"><label>Load balancing</label><select class="input"><option>Ingress default (${ALGO.rr[0]})</option>${Object.values(ALGO).map(([l]) => `<option ${ALGO[POOL_OVERRIDE[p.p]]?.[0] === l ? "selected" : ""}>${l}</option>`).join("")}</select></div><div class="field"><label>Health check</label><select class="input" data-hc><option>Default (GET /health)</option><option>Custom path…</option><option>TCP connect only</option><option>Off</option></select><input class="input mono mt" data-hcp placeholder="/ready" hidden></div></div>
      <div class="pc-sec"><div class="pc-l">Options</div><div class="chips">${OPTS.map(([o, tip]) => { const on = p.opts.some((x) => x.startsWith(o)); return `<button type="button" class="chip ${on ? "on" : ""}" aria-pressed="${on}" title="${tip}">${ic("check")}${esc(o)}</button>`; }).join("")}</div></div>
    </div>`;
    const s = drawer(r ? `Route · ${r.host}` : "New route", `<div class="field"><label>Hostname</label><input class="input mono" value="${esc(R.host)}" placeholder="app.example.com"></div>
      <div class="grid g2"><div class="field"><label>TLS</label><select class="input"><option>Automatic (ACME)</option><option>Uploaded certificate</option><option>Off (HTTP only)</option></select></div><div class="field"><label>Redirect HTTP → HTTPS</label><div class="row" style="height:34px"><button class="switch on" role="switch" aria-label="Redirect"></button></div></div></div>
      <div class="flabel mb">Path rules <span class="badge" data-pcount>${R.paths.length}</span> ${info("Path rules", "<p>The longest matching path wins. Each rule sends traffic to one or more internal endpoints: a Forge service (resolved to its healthy replicas) or a raw address.</p><p>With several endpoints, traffic is split by weight, which is handy for canaries.</p>")}</div>
      <div data-pcs>${R.paths.map(pathCard).join("")}</div>
      <button type="button" class="vadd" data-addpath>${ic("plus")}Add path rule</button>`,
      `${r ? `<button class="btn danger" data-confirm="Delete route|Remove ${esc(r.host)} and its ${r.paths.length} path rule(s)? ${ENG[ing.engine].label} reloads without it.|Delete|danger">${ic("trash")}Delete</button><span class="grow"></span>` : ""}<button class="btn" data-close>Cancel</button><button class="btn pri" data-close data-toast="Route saved; ${ENG[ing.engine].label} reloaded with zero downtime">${ic("check")}Save & reload</button>`, `${ing.name} · ${ENG[ing.engine].label}`);
    const pcs = s.querySelector("[data-pcs]");
    const renumber = () => { pcs.querySelectorAll(".pc-n").forEach((n, i) => (n.textContent = i + 1)); s.querySelector("[data-pcount]").textContent = pcs.children.length; };
    s.addEventListener("click", (e) => {
      const t = e.target;
      const chip = t.closest(".chip");
      if (chip) { chip.classList.toggle("on"); chip.setAttribute("aria-pressed", chip.classList.contains("on")); return; }
      if (t.closest("[data-addep]")) { const ups = t.closest(".pathcard").querySelector(".ups"); ups.insertAdjacentHTML("beforeend", epRow(up("w2", 3000, 10))); ups.lastElementChild.querySelector("input").focus(); return; }
      if (t.closest("[data-rmep]")) { const ups = t.closest(".ups"); if (ups.children.length < 2) return toast("A path rule needs at least one endpoint"); t.closest(".uprow").remove(); return; }
      if (t.closest("[data-rmpath]")) { if (pcs.children.length < 2) return toast("A route needs at least one path rule"); t.closest(".pathcard").remove(); renumber(); return; }
      if (t.closest("[data-addpath]")) { pcs.insertAdjacentHTML("beforeend", pathCard({ p: "", ups: [up("w1", 8080)], opts: [] }, pcs.children.length)); renumber(); pcs.lastElementChild.querySelector(".pc-path input").focus(); }
    });
    s.addEventListener("change", (e) => { const hc = e.target.closest("[data-hc]"); if (hc) hc.parentElement.querySelector("[data-hcp]").hidden = !hc.value.startsWith("Custom"); });
  }
  function addIngressDrawer() {
    drawer("Add ingress", `<div class="field"><label>Where</label><div class="col" style="gap:8px"><div class="pick" data-group="isc">${ic("server")}<div><b>Forge instance</b><p>Runs next to the control plane. One per install.</p></div></div><div class="pick on" data-group="isc">${ic("cluster")}<div><b>Cluster nodes</b><p>Dedicated to one cluster; pick a node group or nodes.</p></div></div></div></div>
      <div class="field"><label>Cluster</label><select class="input">${D.clusters.map((c) => `<option ${c.id === "c-prod" ? "selected" : ""}>${c.name}</option>`)}</select></div>
      <div class="field"><label>Nodes ${info("Port conflicts", "<p>A node that already runs an ingress on the same ports cannot run a second one there. Pick other nodes, or use different ports for this controller.</p>")}</label><div class="nodepick">${D.nodes.filter((n) => n.cluster === "c-prod").map((n) => { const busy = ING.find((i) => i.nodes.includes(n.id)); return `<label class="cbx ${busy ? "busy" : ""}" title="${busy ? "Ports 80, 443 in use" : ""}"><input type="checkbox" ${busy ? "disabled" : ""}><span class="box">${ic("check")}</span><span class="grow"><b>${n.name}</b> ${grpChip(n.group)}</span>${busy ? `<span class="xs muted">80, 443 used by <b>${esc(busy.name)}</b></span>` : `<span class="xs faint">${n.ip}</span>`}</label>`; }).join("")}</div><span class="help">Nodes already serving 80/443 through another ingress are not selectable.</span></div>
      <div class="field"><label>Engine</label><div class="grid g3">${Object.entries(ENG).map(([k, e], i) => `<div class="pick ${i === 0 ? "on" : ""}" data-group="eng" style="flex-direction:column;gap:6px">${engBadge(k)}<p>${e.note}</p></div>`).join("")}</div></div>
      <div class="grid g2"><div class="field"><label>Ports</label><input class="input mono" value="80, 443"></div><div class="field"><label>Certificates</label><select class="input"><option>ACME HTTP-01</option><option>ACME DNS-01 (wildcard)</option><option>Upload only</option></select></div></div>
      <div class="setrow"><div class="grow"><b>High availability</b><p>2+ nodes share a virtual IP (keepalived).</p></div><button class="switch" role="switch" aria-label="HA"></button></div>`, `<button class="btn" data-close>Cancel</button><button class="btn pri" data-close data-toast="Installing Caddy on lab-j (job j-9930)">Install</button>`);
  }

  /* Load balancing, two levels: in front of the ingress instances, and behind them (upstream pools) */
  const ALGO = { rr: ["Round robin", { nginx: "(default)", traefik: "wrr", caddy: "lb_policy round_robin" }], least: ["Least connections", { nginx: "least_conn", traefik: "— (wrr only)", caddy: "lb_policy least_conn" }], iphash: ["Client IP hash", { nginx: "ip_hash", traefik: "sticky cookie", caddy: "lb_policy ip_hash" }], weighted: ["Weighted", { nginx: "server … weight=n", traefik: "weighted services", caddy: "lb_policy weighted_round_robin" }], random2: ["Random of two", { nginx: "random two least_conn", traefik: "p2c", caddy: "lb_policy random_choose 2" }] };
  const POOL_OVERRIDE = { "/api": "least", "/ws": "iphash", "/files": "least" };
  const poolsOf = (rs) => rs.flatMap((r) => r.paths.map((pp) => {
    const members = [];
    pp.ups.forEach((u) => {
      if (u.kind === "endpoint") return members.push({ name: u.addr, node: "—", addr: u.addr, healthy: !u.addr.endsWith("143:443"), w: u.w, svc: null });
      const s = svcOf(u.svc);
      s.nodes.forEach((n, i) => members.push({ name: `${s.name}.${i + 1}`, node: nodeOf(n).name, addr: `10.30.${s.env.replace(/\D/g, "") || 1}.${10 + i}:${u.port}`, healthy: !(s.status === "failed" || (s.replicas[0] < s.replicas[1] && i === 0)), w: u.w, svc: s }));
    });
    const tot = members.filter((m) => m.healthy).reduce((a, m) => a + m.w, 0) || 1;
    members.forEach((m) => (m.share = m.healthy ? Math.round((m.w / tot) * 100) : 0));
    return { name: `${r.host}${pp.p === "/" ? "" : pp.p}`, algo: POOL_OVERRIDE[pp.p] || "rr", sticky: pp.p === "/ws", members, opts: pp.opts };
  }));
  function upstreamsView(b, ing, rs) {
    const rows = poolsOf(rs).flatMap((pl) => pl.members.map((m) => ({ ...m, pool: pl })));
    table(b, { rows, noun: "members", placeholder: "Search pool, replica, node…", text: (m) => m.pool.name + m.name + m.node, quick: { get: (m) => (m.healthy ? "healthy" : "unhealthy") }, facets: [{ label: "Algorithm", get: (m) => ALGO[m.pool.algo][0] }, { label: "Node", get: (m) => m.node }],
      groupBy: [{ label: "Pool", get: (m) => m.pool.name, render: (k) => `${ic("scale")}<span class="mono">${esc(k)}</span>`, aside: (k, m) => `<span class="badge b-ind">${ALGO[m[0].pool.algo][0]}</span>${m[0].pool.sticky ? '<span class="badge b-vio">sticky</span>' : ""}${badge(m.every((x) => x.healthy) ? "ok" : "warning", `${m.filter((x) => x.healthy).length}/${m.length} healthy`)}` }],
      cols: [{ h: "Member", r: (m) => `<span class="row">${m.svc ? ic(KIND[m.svc.kind].icon) : ic("link")}<span class="mono nm">${esc(m.name)}</span></span>` }, { h: "Node", r: (m) => esc(m.node) }, { h: "Address", r: (m) => `<span class="mono sm">${esc(m.addr)}</span>` }, { h: "Health", r: (m) => (m.healthy ? badge("ok", "passing") : badge("failed", "failing")) }, { h: "Weight", r: (m) => `<span class="mono">${m.w}</span>` }, { h: "Traffic share", w: "170px", r: (m) => `<div class="meter"><div class="bar"><i style="width:${m.share}%"></i></div><span>${m.share}%</span></div>`, sort: (m) => m.share }, { h: "Active conns", r: (m) => (m.healthy ? (m.name.length * 13) % 90 : 0) }, { h: "", r: (m) => `<button class="btn sm ghost" data-toast="${esc(m.name)} draining: no new connections">Drain</button>` }] });
  }
  function lbView(b, ing) {
    const e = ing.engine, nodes = ing.scope === "server" ? [{ name: "forge-server", ip: "192.0.2.5" }] : ing.nodes.map((n) => ({ name: nodeOf(n).name, ip: nodeOf(n).ip }));
    const mode = ing.ha ? "vip" : "single";
    b.innerHTML = `<div class="col">
      ${card(`In front of ${ENG[e].label}`, `<p class="sm muted" style="margin-top:0">How clients reach the ${nodes.length} ${ENG[e].label} instance${nodes.length > 1 ? "s" : ""}.</p>
        <div class="grid g4 lbmodes">${[["single", "server", "Single node", "One instance; simplest."], ["vip", "shield", "Floating VIP", "keepalived moves the VIP to a healthy node."], ["active", "scale", "Active-active", "DNS round robin over all nodes."], ["external", "globe", "External LB", "Cloud or hardware LB in front."]].map(([k, i, t, d]) => `<div class="pick ${k === mode ? "on" : ""}" data-group="lbm">${ic(i)}<div><b>${t}</b><p>${d}</p></div></div>`).join("")}</div>
        ${ing.ha ? `<div class="grid g3 mt"><div class="field"><label>Virtual IP</label><input class="input mono" value="203.0.113.10"></div><div class="field"><label>Failover after</label><select class="input"><option>3 missed checks (3s)</option><option>5 missed checks</option></select></div><div class="field"><label>Preempt</label><select class="input"><option>Return to primary when healthy</option><option>Stay on current node</option></select></div></div>` : ""}
        <div class="tscroll mt"><table class="t"><thead><tr><th>Instance</th><th>Address</th><th>Role</th><th>Health</th><th>Weight</th><th>Req/s</th><th>Share</th></tr></thead><tbody>${nodes.map((n, i) => `<tr><td data-label="Instance"><span class="row">${engBadge(e)}<b>${n.name}</b></span></td><td data-label="Address" class="mono sm">${n.ip}</td><td data-label="Role">${ing.ha ? (i === 0 ? '<span class="badge b-acc">holds VIP</span>' : '<span class="badge">standby</span>') : '<span class="badge">active</span>'}</td><td data-label="Health">${badge(ing.status === "degraded" ? "warning" : "ok", ing.status === "degraded" ? "1 check failing" : "passing")}</td><td data-label="Weight"><input class="input" value="100" style="width:70px"></td><td data-label="Req/s">${V.mini({ vals: series(20, ing.ha && i ? 5 : 900, ing.ha && i ? 4 : 300, i + 3), unit: " req/s", color: "teal" })}</td><td data-label="Share">${ing.ha ? (i === 0 ? "100%" : "0%") : Math.round(100 / nodes.length) + "%"}</td></tr>`).join("")}</tbody></table></div>
        <div class="grid g3 mt"><div class="field"><label>Health probe</label><input class="input mono" value="GET /forge-health"></div><div class="field"><label>Interval</label><input class="input" value="1s"></div><div class="field"><label>Max connections / instance</label><input class="input" value="10000"></div></div>`, { icon: "shield", tip: ["Entry load balancing", "<p>This is the layer in <b>front</b> of the ingress: how traffic reaches the proxy instances themselves.</p><ul><li><b>Floating VIP</b>: one active node holds the IP; keepalived moves it on failure.</li><li><b>Active-active</b>: every node serves; DNS returns all addresses.</li><li><b>External LB</b>: point a cloud or hardware balancer at the instances; Forge exposes the health probe.</li></ul>"] })}
      ${card(`Behind ${ENG[e].label}: upstream defaults`, `<p class="sm muted" style="margin-top:0">Apply to every pool; a path rule can override them. See the <b>Upstreams</b> tab for live members.</p>
        <div class="field"><label>Algorithm</label><div class="grid g3 lbmodes">${Object.entries(ALGO).map(([k, [l, map]], i) => `<div class="pick ${i === 0 ? "on" : ""}" data-group="algo"><div><b>${l}</b><p class="mono">${esc(map[e])}</p></div></div>`).join("")}</div></div>
        <div class="grid g2"><div>${'<h3 class="mb">Health checks</h3>'}<div class="grid g2"><div class="field"><label>Active check path</label><input class="input mono" value="/health"></div><div class="field"><label>Interval</label><input class="input" value="5s"></div><div class="field"><label>Unhealthy after</label><input class="input" value="3 fails"></div><div class="field"><label>Healthy after</label><input class="input" value="2 passes"></div></div><div class="setrow"><div class="grow"><b>Passive checks</b><p>Mark a member down after 3 errors in 30s.</p></div><button class="switch on" role="switch" aria-label="Passive checks"></button></div></div>
        <div>${'<h3 class="mb">Resilience</h3>'}<div class="grid g2"><div class="field"><label>Retries</label><select class="input"><option>2 tries, on error/timeout/502/503</option><option>Off</option></select></div><div class="field"><label>Slow start</label><input class="input" value="30s"></div><div class="field"><label>Connect / read timeout</label><input class="input" value="5s / 60s"></div><div class="field"><label>Keep-alive pool</label><input class="input" value="64 per member"></div></div><div class="setrow"><div class="grow"><b>Sticky sessions</b><p>Cookie <span class="mono">forge_sticky</span>, 1h.</p></div><button class="switch" role="switch" aria-label="Sticky"></button></div></div></div>
        <div class="row mt"><span class="grow"></span><button class="btn" data-toast="Preview: ${ENG[e].label} config diff opened">${ic("eye")}Preview config</button><button class="btn pri" data-toast="Saved; ${ENG[e].label} reloaded with zero downtime">Save & reload</button></div>`, { icon: "scale", tip: ["Upstream load balancing", "<p>This is the layer <b>behind</b> the ingress: how each path spreads requests across its members (service replicas or raw endpoints).</p><p>Forge keeps pool members in sync with healthy replicas, so scaling a service or draining a node updates the proxy automatically.</p>"] })}
    </div>`;
  }

  pages.ingress = () => {
    const p = shell({ nav: "ingress", crumbs: [["Ingress"]] });
    let cur = ING[2];
    p.innerHTML = `${phead("Ingress", "Public entry points: which ingress controller serves which hostname, and where each path goes.", `<button class="btn" id="addi">${ic("plus")}Ingress</button><button class="btn pri" id="addr">${ic("plus")}Route</button>`, ["Ingress", "<p>An <b>ingress</b> is a reverse proxy (Caddy, Traefik or Nginx) that Forge installs and configures. Use the default one on the Forge instance, or dedicated ones on chosen nodes of a cluster.</p><p>A <b>route</b> is a hostname with path rules; each path proxies to internal endpoints: Forge services (their healthy replicas) or raw addresses.</p><p>Forge writes the engine's config and reloads it without dropping connections.</p>"])}
      <div class="grid g4 mb">${kpi("Ingresses", ING.length, "1 server · 3 cluster", "globe", null, V.segbar([{ v: 1, c: "acc", l: "server" }, { v: 3, c: "teal", l: "cluster" }]))}${kpi("Routes", ROUTES.length, ROUTES.reduce((a, r) => a + r.paths.length, 0) + " path rules", "link", null, V.minibars(ING.map((i) => ROUTES.filter((r) => r.ing === i.id).length), [], { labels: ING.map((i) => i.name), unit: " routes", cap: "Routes per ingress" }))}${kpi("Certificates", ROUTES.filter((r) => r.tls === "valid").length + "/" + ROUTES.length, "1 renews in 12 days", "lock", null, V.minibars(ROUTES.map((r) => r.days), ROUTES.map((r) => (r.days < 14 ? "warn" : "ok")), { labels: ROUTES.map((r) => r.host), unit: " days left", cap: "Days left per certificate" }))}${kpi("Requests / s", "1.8k", "p95 42 ms · 0.2% 5xx", "activity", null, V.mini({ vals: series(24, 1800, 900, 11), unit: " req/s", color: "teal", cap: "Requests per second · 24h" }))}</div>
      <div class="ing"><aside class="ing-list" id="il"></aside><section class="ing-main" id="im"></section></div>`;
    const list = () => {
      // One compact list grouped by scope; each row: engine tile, name + status dot, where, routes, traffic
      const item = (i) => {
        const n = ROUTES.filter((r) => r.ing === i.id).length;
        const where = i.scope === "server" ? "192.0.2.5" : i.nodes.map((x) => nodeOf(x).name).join(", ");
        const seed = i.id.length * 7 + n;
        return `<button class="ingi ${i === cur ? "on" : ""}" data-ing="${i.id}"><span class="ingi-t" style="--c:${ENG[i.engine].color}" title="${ENG[i.engine].label}">${ENG[i.engine].label[0]}</span>
          <span class="ingi-m"><span class="ingi-n"><b class="trunc">${esc(i.name)}</b><span class="dot t-${i.status === "running" ? "ok" : "warn"}" title="${i.status}"></span></span><span class="ingi-s trunc">${ENG[i.engine].label} · ${esc(where)}${i.ha ? " · HA" : ""}</span></span>
          <span class="ingi-r"><span class="ingi-c">${n}<small>routes</small></span>${spark(series(14, 10, 8, seed), ENG[i.engine].color, 56, 16)}</span></button>`;
      };
      const groups = [["Forge instance", ING.filter((i) => i.scope === "server")], ...D.clusters.map((c) => [c.name, ING.filter((i) => i.cluster === c.id)]).filter(([, l]) => l.length)];
      p.querySelector("#il").innerHTML = `<div class="card ingl"><div class="ingl-h"><b>Controllers</b><span class="badge">${ING.length}</span><span class="grow"></span><button class="btn sm ghost" id="addi2" title="Add ingress" aria-label="Add ingress">${ic("plus")}</button></div>${groups.map(([g, l]) => `<div class="ingl-g">${g === "Forge instance" ? ic("server") : ic("cluster")}${esc(g)}</div>${l.map(item).join("")}`).join("")}</div>`;
    };
    const main = () => {
      const rs = ROUTES.filter((r) => r.ing === cur.id);
      const rows = rs.flatMap((r) => r.paths.map((pp, k) => ({ r, pp, k })));
      p.querySelector("#im").innerHTML = `<div class="card ing-head"><div class="row wrap">${engBadge(cur.engine)}<b style="font-size:15px">${cur.name}</b>${badge(cur.status)}<span class="grow"></span><button class="btn sm" data-toast="Config reloaded with zero downtime">${ic("restart")}Reload</button><button class="btn sm" data-toast="Opening ${cur.name} settings">${ic("cog")}Settings</button></div>
        <div class="ing-facts"><span>${ic(cur.scope === "server" ? "server" : "cluster")}${cur.scope === "server" ? "Forge instance" : clusterOf(cur.cluster).name}</span><span>${ic("tag")}${esc(cur.where)}</span><span>${ic("net")}ports ${cur.ports}</span><span>${ic("lock")}${esc(cur.tls)}</span></div>
        ${cur.status === "degraded" ? hint("DNS for <b>invoices.example.com</b> points to 198.51.100.20, not this ingress (192.0.2.142). Requests may bypass it.", "warn", "alert") : ""}</div><div id="it"></div>`;
      tabs(p.querySelector("#it"), [
        { id: "routes", label: "Routes", icon: "link", count: rs.length, render: (b) => table(b, { rows, noun: "path rules", placeholder: "Search host, path, service…", text: (x) => x.r.host + x.pp.p + x.pp.ups.map((u) => (u.kind === "service" ? svcOf(u.svc).name : u.addr)).join(" "), quick: { get: (x) => (x.r.dns !== "ok" ? "dns issue" : x.r.days < 14 ? "renewing" : "healthy") }, facets: [{ label: "Target", get: (x) => (x.pp.ups[0].kind === "service" ? "Forge service" : "Raw endpoint") }, { label: "Option", get: (x) => x.pp.opts[0] || "none" }],
          groupBy: [{ label: "Host", get: (x) => x.r.host, render: (k, m) => `${ic("globe")}<span class="mono">${esc(k)}</span>`, aside: (k, m) => `${badge(m[0].r.tls, `TLS ${m[0].r.days}d`)}${badge(m[0].r.dns, m[0].r.dns === "ok" ? "DNS ok" : "DNS mismatch")}` }],
          cols: [{ h: "Path", r: (x) => `<span class="pathbadge mono">${esc(x.pp.p)}</span>`, sort: (x) => x.pp.p }, { h: "Proxies to", r: (x) => `<div class="row wrap" style="gap:4px">${x.pp.ups.map(upChip).join("")}</div>` }, { h: "Options", r: (x) => x.pp.opts.map((o) => `<span class="badge b-line">${esc(o)}</span>`).join(" ") || '<span class="faint">—</span>' }, { h: "Req/s", r: (x) => `<span class="sm">${(x.r.host.length * 7 + x.k * 13) % 400}</span>` }, { h: "", r: (x) => `<button class="btn sm ghost" data-edit="${ROUTES.indexOf(x.r)}" aria-label="Edit">${ic("cog")}</button>` }],
          actions: `<button class="btn sm pri" data-newroute>${ic("plus")}<span>Route</span></button>` }) },
        { id: "upstreams", label: "Upstreams", icon: "scale", count: rs.reduce((a, r) => a + r.paths.length, 0), render: (b) => upstreamsView(b, cur, rs) },
        { id: "lb", label: "Load balancing", icon: "sliders", render: (b) => lbView(b, cur) },
        { id: "certs", label: "Certificates", icon: "lock", count: rs.length, render: (b) => table(b, { rows: rs, noun: "certificates", text: (r) => r.host, quick: { get: (r) => (r.days < 14 ? "renewing" : "valid") }, cols: [{ h: "Hostname", r: (r) => `<span class="mono nm">${r.host}</span>` }, { h: "Issuer", r: (r) => (r.host.startsWith("invoices") ? "Uploaded" : "Let's Encrypt") }, { h: "Expires", r: (r) => `${bar(Math.round((r.days / 90) * 100)).replace(/<span>.*<\/span>/, `<span>${r.days}d</span>`)}`, sort: (r) => r.days }, { h: "Auto-renew", r: (r) => (r.host.startsWith("invoices") ? badge("warning", "manual") : badge("ok", "on")) }, { h: "", r: () => `<button class="btn sm" data-toast="Renewal started">Renew</button>` }] }) },
        { id: "config", label: `${ENG[cur.engine].label} config`, icon: "file", render: (b) => { b.innerHTML = `<div class="row mb"><span class="grow sm muted">Generated from the routes above; read-only. Forge validates it before reload.</span><button class="btn sm" data-toast="Config valid">${ic("check")}Validate</button></div><div id="ed"></div>`; U.editor(b.querySelector("#ed"), { value: genConfig(cur), language: cur.engine === "traefik" ? "yaml" : cur.engine === "nginx" ? "ini" : "plaintext", file: cur.engine === "caddy" ? "Caddyfile" : cur.engine === "nginx" ? `${cur.name}.conf` : "dynamic.yml", height: 420, readOnly: true }); } },
      ]);
    };
    p.addEventListener("click", (e) => {
      const i = e.target.closest("[data-ing]");
      if (i) { cur = ING.find((x) => x.id === i.dataset.ing); list(); main(); if (U.isPhone()) p.querySelector("#im").scrollIntoView({ behavior: "smooth" }); return; }
      const ed = e.target.closest("[data-edit]");
      if (ed) { routeDrawer(ROUTES[+ed.dataset.edit], cur); return; }
      if (e.target.closest("[data-newroute]") || e.target.closest("#addr")) { routeDrawer(null, cur); return; }
      if (e.target.closest("#addi") || e.target.closest("#addi2")) addIngressDrawer();
    });
    list();
    main();
  };
  pages.domains = pages.ingress;

  /* ---------- Jobs, alerts, audit ---------- */
  pages.jobs = () => {
    const p = shell({ nav: "jobs", crumbs: [["Jobs"]] });
    p.innerHTML = `${phead("Jobs", "Every change runs as a durable job that resumes after a restart.")}<div id="jt"></div>`;
    table("#jt", { rows: D.jobs, noun: "jobs", text: (j) => j.kind + j.target + j.id, quick: { get: (j) => j.status }, facets: [{ label: "Kind", get: (j) => j.kind }, { label: "Started by", get: (j) => j.by }], sort: 6, cols: [{ h: "ID", r: (j) => `<span class="mono">${j.id}</span>` }, { h: "Kind", r: (j) => `<span class="mono sm">${j.kind}</span>` }, { h: "Target", r: (j) => esc(j.target) }, { h: "Status", r: (j) => badge(j.status === "running" ? "deploying" : j.status, j.status) }, { h: "Step", r: (j) => `<span class="sm muted">${j.step}</span>` }, { h: "By", r: (j) => j.by }, { h: "Started", r: (j) => ago(j.at), sort: (j) => -j.at }, { h: "Took", r: (j) => (j.dur ? j.dur + "s" : "…") }], onRow: (j) => drawer(`Job ${j.id}`, `<dl class="dl mb"><dt>Kind</dt><dd class="mono">${j.kind}</dd><dt>Target</dt><dd>${esc(j.target)}</dd><dt>Status</dt><dd>${badge(j.status)}</dd></dl><div class="timeline">${["Authorize", "Resolve placement", "Pull image", "Rolling update", "Wait healthy"].map((s, i) => `<div class="ev2 ${j.status === "failed" && i === 4 ? "bad" : j.status === "success" || i < 2 ? "ok" : ""}"><b>${i + 1}. ${s}</b><div class="sm muted">${j.status === "failed" && i === 4 ? "Timed out after 60s: bind: address already in use" : i < 3 || j.status === "success" ? "done in " + (i + 2) + "s" : "pending"}</div></div>`).join("")}</div>`, `${j.status === "failed" ? `<button class="btn" data-close data-toast="Job retried">${ic("restart")}Retry</button>` : ""}${j.status === "running" || j.status === "queued" ? `<button class="btn danger" data-close data-toast="Job cancelled">Cancel</button>` : ""}<button class="btn" data-close>Close</button>`, j.kind) });
  };
  /* ---------- Alerts: alarms, rules, policies, channels, delivery history, silences ----------
     Same model as the wired console: rules raise alarms; policies route alarms to channels. */
  const CHANNELS = [
    { id: "ch1", type: "email", name: "Ops email", target: "ops@example.com, 2 users", on: true, used: 3, last: "delivered" },
    { id: "ch2", type: "webhook", name: "Ops webhook", target: "https://hooks.example.com/forge", on: true, used: 2, last: "delivered", signed: true },
    { id: "ch3", type: "email", name: "Finance IT", target: "finance-it@example.com", on: true, used: 1, last: "delivered" },
    { id: "ch4", type: "slack", name: "Platform chat", target: "https://chat.example.com/hooks/T0…", on: true, used: 2, last: "failed" },
  ];
  const CHT = { email: ["Email", "bell", "b-acc", "#1f6fc4"], webhook: ["Webhook", "link", "b-vio", "#7048c8"], slack: ["Slack-compatible", "users", "b-teal", "#0f8a8a"] };
  const TRIG = { at_once: "At once", sustained: "For a duration", repeated: "Repeatedly in a window", any_in_window: "Any spike in a window" };
  const RULES = [
    { id: "r1", name: "Service not running", kind: "state", subject: "service.state", cmp: "is not one of", val: "running", trig: "sustained", dur: "1m", scope: "Whole workspace", sev: "critical", on: true, fired: 3 },
    { id: "r2", name: "Replicas below desired", kind: "threshold", subject: "service.replicas_missing", cmp: ">", val: "0", trig: "sustained", dur: "5m", scope: "Whole workspace", sev: "warning", on: true, fired: 6 },
    { id: "r3", name: "Node CPU high", kind: "threshold", subject: "node.cpu_percent", cmp: ">", val: "90", trig: "sustained", dur: "10m", scope: "Cluster prod-eu", sev: "warning", on: true, fired: 4 },
    { id: "r4", name: "Node disk filling", kind: "threshold", subject: "node.disk_percent", cmp: ">", val: "80", trig: "at_once", dur: "", scope: "Nodes: all", sev: "warning", on: true, fired: 2 },
    { id: "r5", name: "Mesh link down", kind: "state", subject: "net.link", cmp: "is one of", val: "down", trig: "sustained", dur: "2m", scope: "Cluster prod-eu", sev: "critical", on: true, fired: 1 },
    { id: "r6", name: "Health check flapping", kind: "state", subject: "health:api", cmp: "is one of", val: "unhealthy", trig: "repeated", dur: "3× in 10m", scope: "Environment WorkPilot / production", sev: "warning", on: true, fired: 2 },
    { id: "r7", name: "5xx spike", kind: "threshold", subject: "ingress.5xx_rate", cmp: ">", val: "2", trig: "any_in_window", dur: "5m", scope: "Services: api, ui", sev: "critical", on: true, fired: 0 },
    { id: "r8", name: "ERP sync errors", kind: "threshold", subject: "logs.count{Service=erp-sync,Level=Error}", cmp: ">", val: "10", trig: "sustained", dur: "10m", scope: "Environment ERP Bridge / production", sev: "warning", on: false, fired: 5 },
  ];
  const POLICIES = [
    { id: "p1", name: "Critical to on-call", min: "critical", max: "critical", scope: "Whole workspace", ch: ["ch1", "ch2", "ch4"], hold: "0s", spacing: "1m", repeat: "30m", resolve: true, on: true },
    { id: "p2", name: "Warnings to ops", min: "warning", max: "warning", scope: "Whole workspace", ch: ["ch1"], hold: "2m", spacing: "5m", repeat: "4h", resolve: true, on: true },
    { id: "p3", name: "ERP Bridge to finance", min: "info", max: "critical", scope: "Environment ERP Bridge / production", ch: ["ch3"], hold: "0s", spacing: "10m", repeat: "never", resolve: false, on: true },
  ];
  const SILENCES = [
    { id: "si1", match: [["cluster", "is one of", "prod-eu"], ["rule", "is one of", "Node CPU high"]], start: "now", end: "in 1h 20m", note: "Load test on lab-d", by: "abdullah", state: "active" },
    { id: "si2", match: [["environment", "is one of", "Storefront / preview-pr-412"]], start: "yesterday", end: "in 2d", note: "Preview env parked", by: "jonas", state: "active" },
    { id: "si3", match: [["node", "is one of", "lab-g"]], start: "Sun 02:00", end: "Sun 04:00", note: "Maintenance window", by: "system", state: "scheduled" },
    { id: "si4", match: [["severity", "is not one of", "critical"], ["project", "is one of", "Internal Tools"]], start: "3d ago", end: "1d ago", note: "Migration", by: "amira", state: "expired" },
  ];
  const DELIV = [];
  ["invoice-api failed to start", "lab-d CPU above 90% for 10m", "worker running 1 of 2 replicas", "Disk 81% on lab-c", "lab-g offline", "Test message"].forEach((t, i) => {
    [["ch1", "delivered"], ["ch2", i === 1 ? "retrying" : "delivered"], ["ch4", i < 2 ? "failed" : i === 4 ? "skipped" : "delivered"]].forEach(([ch, st], k) => {
      if (i === 5 && k) return;
      DELIV.push({ id: `dl-${300 - DELIV.length}`, at: Date.now() - (i * 47 + k * 2 + 1) * 60000, alarm: t, ch, event: i === 5 ? "test" : i === 3 && k === 0 ? "resolved" : "firing", status: st, attempts: st === "failed" ? 3 : st === "retrying" ? 2 : 1, ms: 120 + ((i * 37 + k * 91) % 700), err: st === "failed" ? "HTTP 410 Gone: webhook URL no longer valid" : st === "skipped" ? "Within minimum spacing (5m) of the previous message" : "" });
    });
  });
  const chChip = (id) => { const c = CHANNELS.find((x) => x.id === id); return `<span class="badge ${CHT[c.type][2]}">${ic(CHT[c.type][1])}${esc(c.name)}</span>`; };
  const SEVS = ["info", "warning", "critical"];

  function ruleDrawer(r) {
    const R = r || { name: "", kind: "threshold", subject: "service.cpu_percent", cmp: ">", val: "80", trig: "sustained", dur: "5m", scope: "Whole workspace", sev: "warning" };
    const s = drawer(r ? `Rule · ${r.name}` : "New rule", `<div class="field"><label>Name</label><input class="input" value="${esc(R.name)}" placeholder="API latency high"></div>
      <div class="field"><label>Condition kind</label><div class="seg" style="width:100%" data-ck><button class="${R.kind === "threshold" ? "on" : ""}" data-k="threshold" style="flex:1">${ic("activity")}Number</button><button class="${R.kind === "state" ? "on" : ""}" data-k="state" style="flex:1">${ic("check")}State</button></div></div>
      <div class="field"><label>Subject ${info("Subjects", "<p>A subject is what the rule watches: a metric (<code>node.cpu_percent</code>), a state (<code>service.state</code>), a health check (<code>health:api</code>) or a log query (<code>logs.count{Level=Error}</code>).</p>")}</label><select class="input">${["service.cpu_percent", "service.memory_percent", "service.state", "service.replicas_missing", "service.restarts", "node.cpu_percent", "node.disk_percent", "node.state", "net.link", "ingress.5xx_rate", "ingress.p95_ms", "cert.days_left", "health:api", "logs.count{…}"].map((x) => `<option ${x === R.subject ? "selected" : ""}>${x}</option>`).join("")}<option>Type a subject…</option></select></div>
      <div data-cmp></div>
      <div class="field"><label>When</label><select class="input" data-trig>${Object.entries(TRIG).map(([k, l]) => `<option value="${k}" ${k === R.trig ? "selected" : ""}>${l}</option>`).join("")}</select></div><div data-win></div>
      <div class="field"><label>Applies to</label><select class="input">${["Whole workspace", "Cluster", "Environment", "Nodes", "Services"].map((x) => `<option ${R.scope.startsWith(x.split(" ")[0]) ? "selected" : ""}>${x}</option>`).join("")}</select><span class="help">${esc(R.scope)}</span></div>
      <div class="field"><label>Severity</label><div class="seg" style="width:100%">${SEVS.map((v) => `<button class="${v === R.sev ? "on" : ""}" style="flex:1">${badge(v)}</button>`).join("")}</div></div>
      <div class="rprev">${spark(series(30, 60, 30, 4), "var(--accent)", 380, 54)}<span class="rline" style="bottom:70%"></span><span class="xs faint">Last 24h against this condition: would have fired 2 times</span></div>
      ${hint("Rules raise alarms. Who gets notified is decided by <b>policies</b>.", "", "info")}`,
      `${r ? `<button class="btn danger" data-close data-toast="Rule deleted">Delete</button><span class="grow"></span>` : ""}<button class="btn" data-close>Cancel</button><button class="btn pri" data-close data-toast="Rule saved">Save rule</button>`, "Alert rule");
    const cmp = (k) => (k === "threshold" ? `<div class="cond"><span class="cond-k">COMPARE</span><select class="input" style="flex:0 1 120px"><option>&gt;</option><option>&ge;</option><option>&lt;</option><option>&le;</option><option>=</option></select><input class="input mono" value="${esc(R.kind === "threshold" ? R.val : "80")}" style="width:90px" aria-label="Threshold"><select class="input" style="flex:0 1 160px"><option>Latest value</option><option>Window average</option></select></div>` : `<div class="cond"><span class="cond-k">STATE</span><select class="input" style="flex:0 1 150px"><option>is one of</option><option ${R.cmp === "is not one of" ? "selected" : ""}>is not one of</option></select><input class="input mono" value="${esc(R.kind === "state" ? R.val : "unhealthy")}" aria-label="States"></div>`);
    const win = (t) => (t === "at_once" ? "" : `<div class="cond"><span class="cond-k">${t === "sustained" ? "FOR" : "WINDOW"}</span>${t === "repeated" ? `<input class="input" value="3" style="width:60px" aria-label="Times"><span class="sm muted">times in</span>` : ""}<input class="input" value="${t === "sustained" ? "5" : "10"}" style="width:70px" aria-label="Duration"><select class="input" style="flex:0 1 120px"><option>seconds</option><option selected>minutes</option><option>hours</option></select></div>`);
    s.querySelector("[data-cmp]").innerHTML = cmp(R.kind);
    s.querySelector("[data-win]").innerHTML = win(R.trig);
    s.addEventListener("click", (e) => { const k = e.target.closest("[data-k]"); if (k) s.querySelector("[data-cmp]").innerHTML = cmp(k.dataset.k); });
    s.addEventListener("change", (e) => { if (e.target.matches("[data-trig]")) s.querySelector("[data-win]").innerHTML = win(e.target.value); });
  }
  function policyDrawer(pl) {
    const P = pl || { name: "", min: "warning", max: "critical", scope: "Whole workspace", ch: ["ch1"], hold: "0s", spacing: "5m", repeat: "4h", resolve: true };
    drawer(pl ? `Policy · ${pl.name}` : "New policy", `<div class="field"><label>Name</label><input class="input" value="${esc(P.name)}" placeholder="Critical to on-call"></div>
      <div class="flabel mb">Match alarms ${info("Policies", "<p>A policy picks alarms by severity and where they come from, then sends them to channels.</p><ul><li><b>Hold</b> waits before the first message, so short blips never notify.</li><li><b>Minimum spacing</b> stops two messages to the same channel arriving too close together.</li><li><b>Repeat</b> reminds while the alarm keeps firing.</li></ul>")}</div>
      <div class="grid g2"><div class="field"><label>Lowest severity</label><select class="input">${SEVS.map((v) => `<option ${v === P.min ? "selected" : ""}>${v}</option>`).join("")}</select></div><div class="field"><label>Highest severity</label><select class="input">${SEVS.map((v) => `<option ${v === P.max ? "selected" : ""}>${v}</option>`).join("")}</select></div></div>
      <div class="field"><label>From</label><select class="input">${["Whole workspace", "Cluster", "Environment", "Nodes", "Services"].map((x) => `<option ${P.scope.startsWith(x.split(" ")[0]) ? "selected" : ""}>${x}</option>`).join("")}</select><span class="help">${esc(P.scope)}</span></div>
      <div class="field"><label>Send to</label><div class="col" style="gap:6px">${CHANNELS.map((c) => `<label class="cbx" style="border:1px solid var(--line);border-radius:10px"><input type="checkbox" ${P.ch.includes(c.id) ? "checked" : ""}><span class="box">${ic("check")}</span><span class="grow">${chChip(c.id)} <span class="xs faint">${esc(c.target)}</span></span></label>`).join("")}</div></div>
      <div class="grid g3"><div class="field"><label>Hold</label><input class="input" value="${P.hold}"></div><div class="field"><label>Minimum spacing</label><input class="input" value="${P.spacing}"></div><div class="field"><label>Repeat</label><select class="input"><option ${P.repeat === "30m" ? "selected" : ""}>every 30m</option><option ${P.repeat === "4h" ? "selected" : ""}>every 4h</option><option ${P.repeat === "never" ? "selected" : ""}>never</option></select></div></div>
      <div class="setrow"><div class="grow"><b>Send when resolved</b></div><button class="switch ${P.resolve ? "on" : ""}" role="switch" aria-label="Send resolved"></button></div>`,
      `${pl ? `<button class="btn danger" data-close data-toast="Policy deleted">Delete</button><span class="grow"></span>` : ""}<button class="btn" data-close>Cancel</button><button class="btn pri" data-close data-toast="Policy saved">Save policy</button>`, "Notification policy");
  }
  function channelDrawer(c) {
    const C = c || { type: "email", name: "", target: "" };
    const body = (t) => ({
      email: `<div class="field"><label>Email people</label><select class="input" multiple>${D.members.filter((m) => !m.token).map((m) => `<option ${m.user === "abdullah" ? "selected" : ""}>${m.name}</option>`).join("")}</select></div><div class="field"><label>Also to</label><input class="input" placeholder="ops@example.com"></div><div class="field"><label>Subject prefix</label><input class="input" value="[Forge]"></div><div class="field"><label>Sent through</label><div class="row"><span class="badge b-line">${ic("server")}smtp.example.com:587 · STARTTLS</span><a class="sm" href="settings.html#email">Change</a></div></div>`,
      webhook: `<div class="field"><label>URL</label><input class="input mono" value="${esc(C.type === "webhook" ? C.target : "")}" placeholder="https://hooks.example.com/…"></div><div class="setrow"><div class="grow"><b>Sign requests</b><p>HMAC-SHA256 in <span class="mono">X-Forge-Signature</span>.</p></div><button class="switch on" role="switch" aria-label="Sign"></button></div><div class="field"><label>Signing secret</label><select class="input"><option>Vault: OPS_WEBHOOK_SECRET</option><option>Choose a vault item…</option></select></div><div class="field"><label>Template</label><div data-wb></div></div>`,
      slack: `<div class="field"><label>Incoming webhook URL</label><input class="input mono" value="${esc(C.type === "slack" ? C.target : "")}" placeholder="https://chat.example.com/hooks/…"></div><div class="field"><label>Mention on critical</label><input class="input" placeholder="@oncall"></div>${hint("Works with any Slack-compatible incoming webhook (Slack, Mattermost, Rocket.Chat…).", "", "info")}`,
    }[t]);
    const s = drawer(c ? `Channel · ${c.name}` : "New channel", `<div class="field"><label>Kind</label><div class="grid g3">${Object.entries(CHT).map(([k, v]) => `<div class="pick ${k === C.type ? "on" : ""}" data-group="cht" data-cht="${k}" style="flex-direction:column;gap:6px;padding:12px">${ic(v[1])}<b style="font-size:12.5px">${v[0]}</b></div>`).join("")}</div></div><div class="field"><label>Name</label><input class="input" value="${esc(C.name)}" placeholder="Ops email"></div><div data-chb></div><div class="setrow"><div class="grow"><b>Enabled</b></div><button class="switch on" role="switch" aria-label="Enabled"></button></div>`,
      `${c ? `<button class="btn danger" data-close data-toast="Channel deleted">Delete</button><span class="grow"></span>` : ""}<button class="btn" data-toast="Test message delivered (204 in 182 ms)">${ic("zap")}Send test</button><button class="btn pri" data-close data-toast="Channel saved">Save</button>`, "Notification channel");
    const mount = (t) => { s.querySelector("[data-chb]").innerHTML = body(t); const wb = s.querySelector("[data-wb]"); if (wb) U.editor(wb, { value: '{\n  "title": "{{ alarm.title }}",\n  "severity": "{{ alarm.severity }}",\n  "state": "{{ event }}",\n  "url": "{{ alarm.url }}"\n}\n', language: "json", file: "template.json", height: 150 }); };
    s.addEventListener("click", (e) => { const p = e.target.closest("[data-cht]"); if (p) mount(p.dataset.cht); });
    mount(C.type);
  }
  function silenceDrawer(si) {
    const S = si || { match: [["cluster", "is one of", ""]], start: "now", end: "in 1h", note: "" };
    drawer(si ? "Edit silence" : "New silence", `<div class="flabel mb">Mute alarms where ${info("Silences", "<p>While a silence is active, matching alarms still fire and show on the Alarms tab, but no messages are sent. All matchers must match.</p>")}</div>
      ${S.match.map(([f, op, v]) => `<div class="cond"><select class="input" style="flex:0 1 140px">${["rule", "severity", "project", "environment", "cluster", "node", "service"].map((x) => `<option ${x === f ? "selected" : ""}>${x}</option>`).join("")}</select><select class="input" style="flex:0 1 140px"><option>is one of</option><option ${op === "is not one of" ? "selected" : ""}>is not one of</option></select><input class="input" value="${esc(v)}" placeholder="value, value"><button class="vbtn del" aria-label="Remove">${ic("trash")}</button></div>`).join("")}
      <button class="vadd mb">${ic("plus")}Add matcher</button>
      <div class="grid g2 mt"><div class="field"><label>Starts</label><select class="input"><option>Now</option><option>At a time…</option></select></div><div class="field"><label>Ends</label><select class="input"><option>After 1 hour</option><option>After 4 hours</option><option>After 1 day</option><option>At a time…</option></select></div></div>
      <div class="field"><label>Note</label><input class="input" value="${esc(S.note)}" placeholder="Why this is silenced"></div>${hint("Matches 2 alarms that are firing now.", "", "info")}`,
      `${si ? `<button class="btn" data-close data-toast="Silence ended">End now</button><button class="btn" data-close data-toast="Extended by 1h">Extend 1h</button><span class="grow"></span>` : ""}<button class="btn" data-close>Cancel</button><button class="btn pri" data-close data-toast="Silence saved">Save</button>`, "Silence");
  }
  function alarmDrawer(a) {
    const ds = DELIV.filter((d) => d.alarm === a.title);
    drawer(a.title, `<div class="row wrap mb">${badge(a.sev)}${badge(a.state)}<span class="xs faint mono">${esc(a.rule)}</span></div><dl class="dl mb"><dt>Target</dt><dd>${esc(a.target)}</dd><dt>Since</dt><dd>${ago(a.at)}</dd><dt>Rule</dt><dd><a href="#rules">${esc(RULES.find((r) => a.rule.startsWith(r.subject.split(".")[0]))?.name || "Service not running")}</a></dd><dt>Policy</dt><dd>${a.sev === "critical" ? "Critical to on-call" : "Warnings to ops"}</dd></dl>
      <h3 class="mb">Timeline</h3><div class="timeline">${[["bad", "Firing", ago(a.at)], ["", "Notified 3 channels", ago(a.at - 60000)], ...(a.state === "acknowledged" ? [["warn", "Acknowledged by abdullah", "4h ago"]] : []), ...(a.state === "resolved" ? [["ok", "Resolved", "2d ago"]] : [])].map(([t, x, w]) => `<div class="ev2 ${t}"><b>${x}</b><div class="sm muted">${w}</div></div>`).join("")}</div>
      <h3 class="mb mt">Notifications</h3>${ds.length ? ds.map((d) => `<div class="row" style="padding:5px 0">${chChip(d.ch)}<span class="grow xs faint">${ago(d.at)}</span>${badge(d.status === "delivered" ? "ok" : d.status === "failed" ? "failed" : "pending", d.status)}</div>`).join("") : '<span class="muted sm">None sent yet</span>'}`,
      `${a.state === "open" ? `<button class="btn" data-close data-toast="Silenced for 1h">Silence 1h</button><button class="btn pri" data-close data-toast="Acknowledged">Acknowledge</button>` : `<button class="btn" data-close>Close</button>`}`, "Alarm");
  }
  pages.alerts = () => {
    const p = shell({ nav: "alerts", crumbs: [["Alerts"]] });
    const open = D.alerts.filter((a) => a.state === "open");
    p.innerHTML = `${phead("Alerts", "Rules raise alarms; policies decide who hears about them and through which channel.", `<button class="btn" id="nsi">${ic("clock")}Silence</button><button class="btn pri" id="nru">${ic("plus")}Rule</button>`, ["How alerting works", "<ol><li>A <b>rule</b> watches a subject and raises an <b>alarm</b>.</li><li>A <b>policy</b> matches alarms by severity and scope and sends them to <b>channels</b>.</li><li>A <b>silence</b> mutes matching alarms for a while.</li><li><b>Delivery history</b> shows every message, its attempts and errors.</li></ol>"])}
      <div class="grid g4 mb">${kpi("Firing", open.length, open.filter((a) => a.sev === "critical").length + " critical", "bell", "bad", V.minibars([1, 0, 0, 2, 1, 3, 4], ["mute", "mute", "mute", "warn", "warn", "bad", "bad"], { unit: " firing", cap: "Alarms firing per day" }))}${kpi("Rules", RULES.length, RULES.filter((r) => r.on).length + " enabled", "sliders", null, V.minibars(RULES.map((r) => r.fired), RULES.map((r) => (r.sev === "critical" ? "bad" : "warn")), { labels: RULES.map((r) => r.name), unit: " fired (7d)", cap: "Times fired per rule · 7d" }))}${kpi("Deliveries (24h)", DELIV.length, DELIV.filter((d) => d.status === "failed").length + " failed", "link", null, V.segbar(["delivered", "retrying", "skipped", "failed"].map((s, i) => ({ v: DELIV.filter((d) => d.status === s).length, c: ["ok", "warn", "mute", "bad"][i], l: s }))))}${kpi("Time to resolve", "18m", "7-day median", "clock", null, V.mini({ vals: [32, 25, 28, 19, 22, 17, 18], labels: V.DAYS7(), unit: " min", color: "ok", cap: "Median per day" }))}</div><div id="at"></div>`;
    tabs("#at", [
      { id: "alarms", label: "Alarms", icon: "bell", count: open.length, render: (b) => table(b, { rows: D.alerts, noun: "alarms", text: (a) => a.title + a.target, quick: { get: (a) => a.state }, facets: [{ label: "Severity", get: (a) => a.sev }], sort: 0, cols: [{ h: "Severity", r: (a) => badge(a.sev), sort: (a) => SEVS.indexOf(a.sev) * -1 }, { h: "Alarm", r: (a) => `<b>${esc(a.title)}</b><div class="xs faint mono">${a.rule}</div>` }, { h: "Target", r: (a) => esc(a.target) }, { h: "State", r: (a) => badge(a.state) }, { h: "Since", r: (a) => ago(a.at), sort: (a) => -a.at }, { h: "", r: (a) => (a.state === "open" ? `<button class="btn sm" data-toast="Acknowledged">Ack</button>` : "") }], onRow: alarmDrawer }) },
      { id: "rules", label: "Rules", icon: "sliders", count: RULES.length, render: (b) => table(b, { rows: RULES, noun: "rules", text: (r) => r.name + r.subject + r.scope, quick: { get: (r) => r.sev }, facets: [{ label: "Kind", get: (r) => (r.kind === "state" ? "State" : "Number") }, { label: "When", get: (r) => TRIG[r.trig] }, { label: "Enabled", get: (r) => (r.on ? "yes" : "no") }], cols: [{ h: "On", w: "52px", r: (r) => `<button class="switch ${r.on ? "on" : ""}" role="switch" aria-label="Enabled"></button>` }, { h: "Rule", r: (r) => `<b>${esc(r.name)}</b><div class="xs faint">${esc(r.scope)}</div>`, sort: (r) => r.name }, { h: "Condition", r: (r) => `<span class="mono sm">${esc(r.subject)} <b>${esc(r.cmp)}</b> ${esc(r.val)}</span>` }, { h: "When", r: (r) => `<span class="sm">${TRIG[r.trig]}${r.dur ? ` · ${esc(r.dur)}` : ""}</span>` }, { h: "Severity", r: (r) => badge(r.sev) }, { h: "Fired 7d", r: (r) => r.fired, sort: (r) => r.fired }, { h: "", r: (r) => `<button class="btn sm ghost" data-rule="${r.id}" aria-label="Edit">${ic("cog")}</button>` }], onRow: ruleDrawer, actions: `<button class="btn sm pri" data-newrule title="New rule">${ic("plus")}<span>Rule</span></button>` }) },
      { id: "policies", label: "Policies", icon: "swap", count: POLICIES.length, render: (b) => { b.innerHTML = `<div class="col">${POLICIES.map((pl) => `<article class="card pol" data-pol="${pl.id}"><div class="pol-flow"><div class="pol-c"><span class="xs faint">MATCH</span><div class="row wrap">${pl.min === pl.max ? badge(pl.min) : `${badge(pl.min)}<span class="faint">→</span>${badge(pl.max)}`}</div><span class="sm muted">${esc(pl.scope)}</span></div><span class="pol-arrow">${ic("right")}</span><div class="pol-c"><span class="xs faint">TIMING</span><span class="sm">hold <b>${pl.hold}</b> · spacing <b>${pl.spacing}</b></span><span class="sm">repeat <b>${pl.repeat}</b>${pl.resolve ? " · resolved" : ""}</span></div><span class="pol-arrow">${ic("right")}</span><div class="pol-c"><span class="xs faint">SEND TO</span><div class="row wrap" style="gap:4px">${pl.ch.map(chChip).join("")}</div></div></div><div class="pol-h"><button class="switch ${pl.on ? "on" : ""}" role="switch" aria-label="Enabled"></button><b>${esc(pl.name)}</b><span class="grow"></span><button class="btn sm ghost" data-poledit="${pl.id}">${ic("cog")}Edit</button></div></article>`).join("")}<button class="vadd" data-newpol>${ic("plus")}Add policy</button></div>`; } },
      { id: "channels", label: "Channels", icon: "link", count: CHANNELS.length, render: (b) => { b.innerHTML = `<div class="grid gauto">${CHANNELS.map((c) => `<article class="card chc"><div class="row"><span class="tile" style="--c:${CHT[c.type][3]}">${ic(CHT[c.type][1])}</span><div class="grow"><b>${esc(c.name)}</b><div class="xs faint">${CHT[c.type][0]}${c.signed ? " · signed" : ""}</div></div><button class="switch ${c.on ? "on" : ""}" role="switch" aria-label="Enabled"></button></div><div class="mono xs muted trunc">${esc(c.target)}</div><div class="row xs"><span class="muted">In ${c.used} polic${c.used === 1 ? "y" : "ies"}</span><span class="grow"></span>${c.last === "delivered" ? badge("ok", "last delivered") : badge("failed", "last failed")}</div><div class="row"><button class="btn sm" data-toast="Test sent to ${esc(c.name)}">${ic("zap")}Test</button><button class="btn sm ghost" data-chedit="${c.id}">${ic("cog")}Edit</button></div></article>`).join("")}<button class="card click empty" data-newch style="border-style:dashed;font:inherit">${ic("plus")}<div>Add channel</div><div class="xs faint">Email, webhook, Slack-compatible</div></button></div>`; } },
      { id: "deliveries", label: "Delivery history", icon: "activity", count: DELIV.length, render: (b) => table(b, { rows: DELIV, noun: "deliveries", text: (d) => d.alarm + d.id, quick: { get: (d) => d.status }, facets: [{ label: "Channel", get: (d) => CHANNELS.find((c) => c.id === d.ch).name }, { label: "Event", get: (d) => d.event }], sort: 0, cols: [{ h: "When", r: (d) => `<span class="sm">${ago(d.at)}</span>`, sort: (d) => -d.at }, { h: "Alarm", r: (d) => esc(d.alarm) }, { h: "Event", r: (d) => `<span class="badge b-line">${d.event}</span>` }, { h: "Channel", r: (d) => chChip(d.ch) }, { h: "Status", r: (d) => badge(d.status === "delivered" ? "ok" : d.status === "failed" ? "failed" : d.status === "retrying" ? "pending" : "stopped", d.status) }, { h: "Attempts", r: (d) => d.attempts }, { h: "Latency", r: (d) => `<span class="mono sm">${d.ms} ms</span>` }], onRow: (d) => drawer(`Delivery ${d.id}`, `<dl class="dl mb"><dt>Alarm</dt><dd>${esc(d.alarm)}</dd><dt>Channel</dt><dd>${chChip(d.ch)}</dd><dt>Status</dt><dd>${badge(d.status === "delivered" ? "ok" : "failed", d.status)}</dd><dt>Attempts</dt><dd>${d.attempts}</dd></dl>${d.err ? hint(esc(d.err), d.status === "skipped" ? "" : "bad", "alert") : ""}<h3 class="mb mt">Attempts</h3><div class="timeline">${Array.from({ length: d.attempts }, (_, i) => `<div class="ev2 ${i === d.attempts - 1 && d.status === "delivered" ? "ok" : d.status === "failed" ? "bad" : ""}"><b>Attempt ${i + 1}</b><div class="sm muted mono">${d.status === "delivered" && i === d.attempts - 1 ? `204 No Content · ${d.ms} ms` : d.status === "skipped" ? "not sent" : "410 Gone · 88 ms"}</div></div>`).join("")}</div>`, `${d.status === "failed" ? `<button class="btn pri" data-close data-toast="Retry queued">${ic("restart")}Retry</button>` : ""}<button class="btn" data-close>Close</button>`, "Delivery") }) },
      { id: "silences", label: "Silences", icon: "clock", count: SILENCES.filter((s) => s.state !== "expired").length, render: (b) => table(b, { rows: SILENCES, noun: "silences", text: (s) => s.note + s.match.flat().join(" "), quick: { get: (s) => s.state }, cols: [{ h: "Matches", r: (s) => `<div class="row wrap" style="gap:4px">${s.match.map(([f, op, v]) => `<span class="tok mono" style="padding-right:10px">${f} <b>${op === "is one of" ? "=" : "≠"}</b> ${esc(v)}</span>`).join("")}</div>` }, { h: "Starts", r: (s) => s.start }, { h: "Ends", r: (s) => s.end }, { h: "Note", r: (s) => `<span class="sm muted">${esc(s.note)}</span>` }, { h: "By", r: (s) => s.by }, { h: "State", r: (s) => badge(s.state === "active" ? "ok" : s.state === "scheduled" ? "pending" : "stopped", s.state) }, { h: "", r: (s) => (s.state !== "expired" ? `<button class="btn sm" data-toast="Extended by 1h">Extend</button>` : "") }], onRow: silenceDrawer, actions: `<button class="btn sm pri" data-newsil title="New silence">${ic("plus")}<span>Silence</span></button>` }) },
    ]);
    p.addEventListener("click", (e) => {
      if (e.target.closest("#nru") || e.target.closest("[data-newrule]")) return ruleDrawer();
      if (e.target.closest("#nsi") || e.target.closest("[data-newsil]")) return silenceDrawer();
      if (e.target.closest("[data-newch]")) return channelDrawer();
      if (e.target.closest("[data-newpol]")) return policyDrawer();
      const r = e.target.closest("[data-rule]"); if (r) return ruleDrawer(RULES.find((x) => x.id === r.dataset.rule));
      const c = e.target.closest("[data-chedit]"); if (c) return channelDrawer(CHANNELS.find((x) => x.id === c.dataset.chedit));
      const pl = e.target.closest("[data-poledit]"); if (pl) return policyDrawer(POLICIES.find((x) => x.id === pl.dataset.poledit));
    });
  };
  pages.audit = () => {
    const p = shell({ nav: "audit", crumbs: [["Audit log"]] });
    p.innerHTML = `${phead("Audit log", "Every action, allowed or denied. Hash-chained and tamper-evident.", `<button class="btn">${ic("download")}Export</button><span class="badge b-ok" style="align-self:center">${ic("check")}chain verified</span>`)}<div id="aut"></div>`;
    table("#aut", { rows: D.audit, noun: "events", text: (a) => a.who + a.act + a.target, quick: { get: (a) => a.res }, facets: [{ label: "Actor", get: (a) => a.who }, { label: "Action", get: (a) => a.act }], sort: 0, cols: [{ h: "When", r: (a) => `<span class="sm">${ago(a.at)}</span>`, sort: (a) => -a.at }, { h: "Actor", r: (a) => `<b>${a.who}</b>` }, { h: "Action", r: (a) => `<span class="mono sm">${a.act}</span>` }, { h: "Target", r: (a) => esc(a.target) }, { h: "Result", r: (a) => badge(a.res) }, { h: "Source", r: (a) => `<span class="mono sm muted">${a.ip}</span>` }] });
  };

  /* ---------- Team, secrets & registries, settings ---------- */
  pages.team = () => {
    const p = shell({ nav: "team", crumbs: [["Team & access"]] });
    p.innerHTML = `${phead("Team & access", "People and tokens, with a role per project or environment.", `<button class="btn" data-toast="API token created (shown once)">${ic("key")}API token</button><button class="btn pri" id="inv" data-drawer-test>${ic("plus")}Invite</button>`)}<div id="tt"></div>`;
    tabs("#tt", [
      { id: "members", label: "Members", icon: "users", render: (b) => table(b, { rows: D.members, noun: "members", text: (m) => m.name + m.email, quick: { get: (m) => m.role }, cols: [{ h: "Name", r: (m) => `<div class="row"><div class="avatar">${m.token ? ic("key") : m.name.split(" ").map((x) => x[0]).join("")}</div><div><b>${m.name}</b><div class="xs faint">${m.token ? "API token" : m.email}</div></div></div>`, sort: (m) => m.name }, { h: "Role", r: (m) => badge("info", m.role) }, { h: "Scope", r: (m) => `<span class="sm">${m.scope}</span>` }, { h: "MFA", r: (m) => (m.mfa == null ? "—" : m.mfa ? badge("ok", "on") : badge("warning", "off")) }, { h: "Last active", r: (m) => (m.invited ? badge("invited") : ago(m.last)) }] }) },
      { id: "roles", label: "Roles", icon: "shield", render: (b) => { const acts = ["View", "Deploy", "Edit config", "Read secrets", "Terminal", "Manage nodes", "Manage team"]; const roles = { Owner: [1, 1, 1, 1, 1, 1, 1], Operator: [1, 1, 1, 1, 1, 1, 0], Developer: [1, 1, 1, 0, 0, 0, 0], Deployer: [1, 1, 0, 0, 0, 0, 0], Viewer: [1, 0, 0, 0, 0, 0, 0] }; b.innerHTML = card("Role permissions", `<div class="tscroll"><table class="mx"><thead><tr><th></th>${acts.map((a) => `<th>${a}</th>`).join("")}</tr></thead><tbody>${Object.entries(roles).map(([r, v]) => `<tr><th class="rh">${r}</th>${v.map((x) => `<td class="${x ? "ok" : "na"}">${x ? "✓" : "—"}</td>`).join("")}</tr>`).join("")}</tbody></table></div>`, { right: `<span class="sm muted">Enforced by Cedar on the server and agents</span>` }); } },
    ]);
    p.querySelector("#inv").onclick = () => drawer("Invite member", `<div class="field"><label>Email</label><input class="input" placeholder="name@example.com" type="email"></div><div class="field"><label>Role</label><select class="input"><option>Developer</option><option>Operator</option><option>Viewer</option><option>Owner</option></select></div><div class="field"><label>Scope</label><select class="input"><option>Whole organization</option>${D.projects.map((x) => `<option>${x.name}</option>`)}${D.envs.map((e) => `<option>${envPath(e.id)}</option>`)}</select></div><div class="setrow"><div class="grow"><b>Require MFA</b></div><button class="switch on" role="switch" aria-label="MFA"></button></div>`, `<button class="btn" data-close>Cancel</button><button class="btn pri" data-close data-toast="Invitation sent">Send invite</button>`);
  };

  const REGT = { dockerhub: ["Docker Hub", "docker.io"], ghcr: ["GitHub (GHCR)", "ghcr.io"], gitlab: ["GitLab", "registry.gitlab.com"], ecr: ["AWS ECR", "<account>.dkr.ecr.<region>.amazonaws.com"], harbor: ["Harbor", "harbor.example.com"], generic: ["Other (v2 API)", "registry.example.com"] };
  function secretDrawer() {
    drawer("New secret", `<div class="field"><label>Key</label><input class="input mono" placeholder="STRIPE_SECRET" oninput="this.value=this.value.toUpperCase().replace(/[^A-Z0-9_]/g,'_')"></div><div class="field"><label>Value</label><textarea class="input" rows="3" placeholder="paste the value; multi-line is fine"></textarea><span class="help">Encrypted at rest; never shown in logs. Reveal is audited.</span></div><div class="field"><label>Scope</label><select class="input"><option>Organization (all projects)</option>${D.projects.map((x) => `<option>${x.name}</option>`)}${D.envs.map((e) => `<option>${envPath(e.id)}</option>`)}</select></div><div class="field"><label>Expose to services as</label><div class="seg" style="width:100%"><button class="on" style="flex:1">Env variable</button><button style="flex:1">File (/run/secrets)</button></div></div><div class="setrow"><div class="grow"><b>Rotate reminder</b><p>Alert when older than…</p></div><select class="input"><option>Never</option><option>90 days</option><option>1 year</option></select></div>`, `<button class="btn" data-close>Cancel</button><button class="btn pri" data-close data-toast="Secret saved">Save secret</button>`, "Secrets");
  }
  function registryDrawer() {
    const s = drawer("Add registry", `<div class="field"><label>Provider</label><div class="grid g3">${Object.entries(REGT).map(([k, [l]], i) => `<div class="pick ${i === 1 ? "on" : ""}" data-group="rg" data-rg="${k}" style="padding:10px"><div><b style="font-size:12.5px">${l}</b></div></div>`).join("")}</div></div><div class="field"><label>Registry URL</label><input class="input mono" data-rgurl value="ghcr.io"></div><div class="grid g2"><div class="field"><label>Username</label><input class="input" placeholder="robot account"></div><div class="field"><label>Password / token</label><input class="input mono" type="password" value="xxxxxxxx"></div></div><div class="field"><label>Use for</label><select class="input" multiple><option selected>All projects</option>${D.projects.map((x) => `<option>${x.name}</option>`)}</select></div><div class="setrow"><div class="grow"><b>Allow insecure (HTTP / self-signed)</b><p>Only for registries on a private network.</p></div><button class="switch" role="switch" aria-label="Insecure"></button></div>`, `<button class="btn" data-toast="docker login from lab-a: Login Succeeded">${ic("zap")}Test login</button><button class="btn pri" data-close data-toast="Registry added">Add registry</button>`, "Image registries");
    s.addEventListener("click", (e) => { const p = e.target.closest("[data-rg]"); if (p) s.querySelector("[data-rgurl]").value = REGT[p.dataset.rg][1]; });
  }
  pages.secrets = () => {
    const p = shell({ nav: "secrets", crumbs: [["Secrets & registries"]] });
    p.innerHTML = `${phead("Secrets & registries", "Encrypted values services read at deploy time, and the image registries nodes pull from.", `<button class="btn" id="nrg">${ic("plus")}Registry</button><button class="btn pri" id="nsc">${ic("plus")}Secret</button>`)}<div id="sct"></div>`;
    tabs("#sct", [
      { id: "secrets", label: "Secrets", icon: "key", count: D.secrets.length, render: (b) => table(b, { rows: D.secrets, noun: "secrets", text: (s) => s.key + s.scope, facets: [{ label: "Scope", get: (s) => s.scope }], cols: [{ h: "Key", r: (s) => `<span class="row"><span class="vlock">${ic("lock")}</span><span class="mono nm">${s.key}</span></span>` }, { h: "Value", r: () => `<span class="mono faint">••••••••</span> <button class="btn sm ghost" data-toast="Reveal is audited" aria-label="Reveal">${ic("eye")}</button>` }, { h: "Scope", r: (s) => s.scope }, { h: "Used by", r: (s) => `${s.used} services` }, { h: "Updated", r: (s) => `${ago(s.updated)} by ${s.by}` }], actions: `<button class="btn sm pri" data-newsec title="New secret">${ic("plus")}<span>Secret</span></button>` }) },
      { id: "registries", label: "Registries", icon: "box", count: D.registries.length, render: (b) => table(b, { rows: D.registries, noun: "registries", text: (r) => r.host, quick: { get: (r) => r.status }, cols: [{ h: "Registry", r: (r) => `<span class="mono nm">${r.host}</span>` }, { h: "User", r: (r) => r.user }, { h: "Status", r: (r) => badge(r.status) }, { h: "Used by", r: (r) => r.used + " services" }, { h: "", r: () => `<button class="btn sm" data-toast="docker login tested: OK">Test</button>` }], actions: `<button class="btn sm pri" data-newreg title="Add registry">${ic("plus")}<span>Registry</span></button>` }) },
    ]);
    p.addEventListener("click", (e) => {
      if (e.target.closest("#nsc") || e.target.closest("[data-newsec]")) secretDrawer();
      if (e.target.closest("#nrg") || e.target.closest("[data-newreg]")) registryDrawer();
    });
  };

  /* Branding: stored locally in the mockup so the shell picks it up on every page */
  const brand = () => JSON.parse(localStorage.getItem("forge-brand") || "null") || { name: "Orbyn Forge", sub: "control plane", color: "#1f6fc4", color2: "#3bb8d6", login: "Sign in to your control plane", logo: "" };
  const SMTP = { custom: ["Custom", "", 587, "starttls"], gmail: ["Google Workspace", "smtp.gmail.com", 587, "starttls"], o365: ["Microsoft 365", "smtp.office365.com", 587, "starttls"], ses: ["Amazon SES", "email-smtp.eu-west-1.amazonaws.com", 587, "starttls"], sendgrid: ["SendGrid", "smtp.sendgrid.net", 587, "starttls"], mailgun: ["Mailgun", "smtp.mailgun.org", 465, "tls"], postmark: ["Postmark", "smtp.postmarkapp.com", 587, "starttls"] };
  pages.settings = () => {
    const p = shell({ nav: "settings", crumbs: [["Settings"]] });
    p.innerHTML = `${phead("Settings", "Server-wide configuration.")}<div id="sg"></div>`;
    const sec = (rows) => card("", rows.map(([t, d, ctl]) => `<div class="setrow"><div class="grow"><b>${t}</b><p>${d}</p></div>${ctl}</div>`).join(""));
    tabs("#sg", [
      { id: "general", label: "General", icon: "cog", render: (b) => { b.innerHTML = sec([["Organization name", "Shown in the sidebar.", '<input class="input" value="Acme Inc">'], ["Public URL", "Agents and webhooks use this.", '<input class="input mono" value="https://forge.example.com">'], ["Theme", "Ocean light or dark.", '<div class="seg"><button class="on">Light</button><button onclick="UI.theme()">Dark</button></div>'], ["Time zone", "For schedules and reports.", '<select class="input"><option>UTC</option><option>Europe/Amsterdam</option></select>']]); } },
      { id: "branding", label: "Branding", icon: "sparkles", render: (b) => {
        const B = brand();
        b.innerHTML = `<div class="split"><div class="col">${card("Identity", `<div class="grid g2"><div class="field"><label>Product name</label><input class="input" data-b="name" value="${esc(B.name)}"></div><div class="field"><label>Tagline</label><input class="input" data-b="sub" value="${esc(B.sub)}"></div></div>
          <div class="field"><label>Logo</label><div class="row wrap"><div class="logo-drop" data-drop>${B.logo ? `<img src="${B.logo}" alt="">` : ic("upload")}<span class="xs muted">PNG or SVG, square, 256px+</span></div><input type="file" accept="image/*" data-logo hidden><button class="btn sm" data-pick>${ic("upload")}Upload</button>${B.logo ? `<button class="btn sm ghost" data-nologo>Remove</button>` : ""}</div></div>
          <div class="field"><label>Browser title</label><input class="input" value="${esc(B.name)} · %page%"></div><div class="field"><label>Login page message</label><input class="input" data-b="login" value="${esc(B.login)}"></div>`, { icon: "sparkles" })}
          ${card("Colours", `<div class="field"><label>Accent</label><div class="row wrap">${[["#1f6fc4", "#3bb8d6", "Ocean"], ["#16865f", "#3bb8a0", "Forest"], ["#7048c8", "#a07ae8", "Violet"], ["#c05a14", "#e8a04a", "Ember"], ["#c63d4f", "#ef7f8c", "Ruby"], ["#334155", "#64748b", "Slate"]].map(([a, c2, n]) => `<button class="swatch ${a === B.color ? "on" : ""}" data-sw="${a}|${c2}" title="${n}" style="background:linear-gradient(135deg,${a},${c2})"></button>`).join("")}<label class="row sm muted">Custom <input type="color" value="${B.color}" data-custom></label></div></div><div class="setrow"><div class="grow"><b>Hide "Powered by Orbyn Forge"</b><p>On the login page and in emails.</p></div><button class="switch" role="switch" aria-label="Hide powered by"></button></div>`, { icon: "grid" })}
          <div class="row"><button class="btn" data-breset>Reset to default</button><span class="grow"></span><button class="btn pri" data-bsave>${ic("check")}Apply branding</button></div></div>
          <div class="col" style="position:sticky;top:76px">${card("Preview", `<div class="bprev" data-prev></div>`, { icon: "eye" })}</div></div>`;
        const st = { ...B };
        const prev = () => {
          b.querySelector("[data-prev]").innerHTML = `<div class="bp-side" style="--a:${st.color};--a2:${st.color2}"><div class="bp-brand"><div class="bp-logo">${st.logo ? `<img src="${st.logo}" alt="">` : ic("zap")}</div><div><b>${esc(st.name)}</b><small>${esc(st.sub)}</small></div></div><div class="bp-nav on">${ic("home")}Overview</div><div class="bp-nav">${ic("folder")}Projects</div><div class="bp-nav">${ic("server")}Nodes</div></div><div class="bp-login" style="--a:${st.color};--a2:${st.color2}"><div class="bp-logo">${st.logo ? `<img src="${st.logo}" alt="">` : ic("zap")}</div><b>${esc(st.name)}</b><span class="xs muted">${esc(st.login)}</span><span class="bp-btn">Sign in</span></div>`;
        };
        b.addEventListener("input", (e) => { if (e.target.dataset.b) { st[e.target.dataset.b] = e.target.value; prev(); } if (e.target.matches("[data-custom]")) { st.color = e.target.value; st.color2 = e.target.value; prev(); } });
        b.addEventListener("click", (e) => {
          const sw = e.target.closest("[data-sw]");
          if (sw) { [st.color, st.color2] = sw.dataset.sw.split("|"); b.querySelectorAll(".swatch").forEach((x) => x.classList.toggle("on", x === sw)); prev(); }
          if (e.target.closest("[data-pick]") || e.target.closest("[data-drop]")) b.querySelector("[data-logo]").click();
          if (e.target.closest("[data-nologo]")) { st.logo = ""; prev(); }
          if (e.target.closest("[data-bsave]")) { localStorage.setItem("forge-brand", JSON.stringify(st)); toast("Branding applied"); setTimeout(() => location.reload(), 500); }
          if (e.target.closest("[data-breset]")) { localStorage.removeItem("forge-brand"); location.reload(); }
        });
        b.querySelector("[data-logo]").addEventListener("change", (e) => { const f = e.target.files[0]; if (!f) return; const r = new FileReader(); r.onload = () => { st.logo = r.result; b.querySelector("[data-drop]").innerHTML = `<img src="${st.logo}" alt="">`; prev(); }; r.readAsDataURL(f); });
        prev();
      } },
      { id: "security", label: "Security", icon: "shield", render: (b) => { b.innerHTML = sec([["Require MFA", "Every user enrols an authenticator.", '<button class="switch on" role="switch" aria-label="MFA"></button>'], ["Login CAPTCHA", "Self-hosted proof-of-work after failed logins.", '<button class="switch on" role="switch" aria-label="CAPTCHA"></button>'], ["Session lifetime", "", '<select class="input"><option>12 hours</option><option>7 days</option></select>'], ["Deploy approvals", "Protected environments need approval from", '<select class="input"><option>1 Operator or Owner</option><option>2 people</option></select>']]); } },
      { id: "email", label: "Email (SMTP)", icon: "bell", render: (b) => {
        b.innerHTML = `<div class="split"><div class="col">${card("Provider", `<div class="smtp-pre">${Object.entries(SMTP).map(([k, [l]], i) => `<button class="pick ${i === 0 ? "on" : ""}" data-group="smtp" data-sp="${k}">${l}</button>`).join("")}</div>`, { icon: "globe", tip: ["SMTP presets", "<p>A preset fills in host, port and security. Any SMTP server works with <b>Custom</b>.</p><p>Port 587 normally uses <b>STARTTLS</b>, 465 uses implicit <b>TLS</b>, and 25 is usually plain inside a private network.</p>"] })}
          ${card("Server", `<div class="grid g3"><div class="field" style="grid-column:span 2"><label>SMTP host</label><input class="input mono" data-sh value="smtp.example.com"></div><div class="field"><label>Port</label><input class="input mono" data-spt type="number" value="587"></div></div>
            <div class="field"><label>Security</label><div class="seg" style="width:100%" data-ssec>${[["none", "None"], ["starttls", "STARTTLS"], ["tls", "TLS / SSL"]].map(([k, l]) => `<button class="${k === "starttls" ? "on" : ""}" data-sec="${k}" style="flex:1">${l}</button>`).join("")}</div></div>
            <div class="grid g2"><div class="field"><label>Authentication</label><select class="input"><option>LOGIN / PLAIN</option><option>CRAM-MD5</option><option>XOAUTH2</option><option>None (relay)</option></select></div><div class="field"><label>Timeout</label><select class="input"><option>10 seconds</option><option>30 seconds</option></select></div><div class="field"><label>Username</label><input class="input" value="forge@example.com" autocomplete="off"></div><div class="field"><label>Password / API key</label><input class="input mono" type="password" value="xxxxxxxxxxxx" autocomplete="new-password"><span class="help">Stored encrypted.</span></div></div>
            <div class="setrow"><div class="grow"><b>Verify server certificate</b><p>Turn off only for a private relay with a self-signed certificate.</p></div><button class="switch on" role="switch" aria-label="Verify certificate"></button></div><div class="setrow"><div class="grow"><b>HELO / EHLO name</b></div><input class="input mono" value="forge.example.com"></div>`, { icon: "server" })}
          ${card("Sender", `<div class="grid g2"><div class="field"><label>From name</label><input class="input" value="Orbyn Forge"></div><div class="field"><label>From address</label><input class="input" value="forge@example.com"></div><div class="field"><label>Reply-to</label><input class="input" placeholder="ops@example.com"></div><div class="field"><label>BCC every message to</label><input class="input" placeholder="optional, for archiving"></div></div>
            <div class="setrow"><div class="grow"><b>Used for</b><p>Password recovery, invitations, alert channels of type email, weekly reports.</p></div></div>`, { icon: "users" })}
          <div class="row"><span class="grow"></span><button class="btn pri" data-toast="SMTP settings saved">${ic("check")}Save</button></div></div>
          <div class="col" style="position:sticky;top:76px">${card("Send a test", `<div class="field"><label>To</label><input class="input" value="abdullah@orbyntech.com"></div><button class="btn" style="width:100%" data-smtptest>${ic("zap")}Send test email</button><div class="smtp-log" data-slog><span class="faint">The SMTP conversation appears here.</span></div>`, { icon: "terminal" })}</div></div>`;
        b.addEventListener("click", (e) => {
          const sp = e.target.closest("[data-sp]");
          if (sp) { const [, h, port, sec2] = SMTP[sp.dataset.sp]; if (h) b.querySelector("[data-sh]").value = h; b.querySelector("[data-spt]").value = port; b.querySelectorAll("[data-sec]").forEach((x) => x.classList.toggle("on", x.dataset.sec === sec2)); }
          if (e.target.closest("[data-smtptest]")) {
            const lg = b.querySelector("[data-slog]"), host = b.querySelector("[data-sh]").value, port = b.querySelector("[data-spt]").value;
            const lines = [["→", `connect ${host}:${port}`], ["←", `220 ${host} ESMTP ready`], ["→", "EHLO forge.example.com"], ["←", "250-STARTTLS 250 AUTH LOGIN PLAIN"], ["→", "STARTTLS"], ["←", "220 2.0.0 Ready to start TLS"], ["✓", "TLS 1.3 · certificate valid"], ["→", "AUTH LOGIN ••••"], ["←", "235 2.7.0 Authentication successful"], ["→", "MAIL FROM / RCPT TO / DATA"], ["←", "250 2.0.0 OK queued"], ["✓", "Delivered in 842 ms"]];
            lg.innerHTML = "";
            lines.forEach(([d, t], i) => setTimeout(() => { lg.insertAdjacentHTML("beforeend", `<div class="${d === "✓" ? "t-ok" : d === "←" ? "muted" : ""}"><b>${d}</b> ${esc(t)}</div>`); lg.scrollTop = lg.scrollHeight; }, i * 120));
          }
        });
      } },
      { id: "logging", label: "Logging", icon: "logs", render: (b) => {
        // Log storage engines: DuckDB (embedded default), chDB (embedded ClickHouse), ClickHouse (external)
        const ENGS = {
          duckdb: { name: "DuckDB", tag: "embedded · default", color: "#c9a227", desc: "A single file next to the Forge instance. Zero setup; good up to a few million events a day.", stats: ["2.1 GB on disk", "18.4M events", "9.8× compression"] },
          chdb: { name: "chDB", tag: "embedded ClickHouse", color: "#e8562a", desc: "ClickHouse's engine inside the Forge process. Faster aggregations on bigger volumes, still no server to run.", stats: ["—", "—", "—"] },
          clickhouse: { name: "ClickHouse", tag: "external server", color: "#f5a623", desc: "Your own ClickHouse server or cluster. For high volume, replication and long retention.", stats: ["—", "—", "—"] },
        };
        let cur = "duckdb";
        const cfg = {
          duckdb: `<div class="grid g2"><div class="field"><label>Database file</label><input class="input mono" value="/var/lib/forge/logs.duckdb"></div><div class="field"><label>Memory limit</label><input class="input" value="1 GB"></div><div class="field"><label>Threads</label><input class="input" value="4"></div><div class="field"><label>Checkpoint every</label><select class="input"><option>5 minutes</option><option>1 minute</option></select></div></div>`,
          chdb: `<div class="grid g2"><div class="field"><label>Data directory</label><input class="input mono" value="/var/lib/forge/chdb"></div><div class="field"><label>Memory limit</label><input class="input" value="2 GB"></div><div class="field"><label>Merge threads</label><input class="input" value="2"></div><div class="field"><label>Compression</label><select class="input"><option>ZSTD(3)</option><option>LZ4</option></select></div></div>`,
          clickhouse: `<div class="grid g2"><div class="field" style="grid-column:1/-1"><label>Servers</label><input class="input mono" value="https://ch-1.example.com:8443, https://ch-2.example.com:8443"><span class="help">HTTP(S) interface; several hosts are tried in order.</span></div><div class="field"><label>Database</label><input class="input mono" value="forge_logs"></div><div class="field"><label>Cluster (optional)</label><input class="input mono" placeholder="logs_cluster"><span class="help">Creates ReplicatedMergeTree tables ON CLUSTER.</span></div><div class="field"><label>User</label><input class="input" value="forge"></div><div class="field"><label>Password</label><select class="input"><option>Vault: CLICKHOUSE_PASSWORD</option><option>Choose a vault item…</option></select></div></div><div class="setrow"><div class="grid g2" style="flex:1"><div><b>TLS</b><p>Verify the server certificate.</p></div><div><button class="switch on" role="switch" aria-label="TLS"></button></div></div></div><div class="setrow"><div class="grow"><b>Insert batching</b><p>Flush every 2 s or 10,000 rows, whichever first.</p></div><input class="input" value="2s / 10000" style="width:140px"></div>`,
        };
        const draw = () => {
          const E = ENGS[cur];
          b.innerHTML = `<div class="split"><div class="col">
            ${card("Storage engine", `<div class="grid g3 lbmodes">${Object.entries(ENGS).map(([k, e]) => `<div class="pick ${k === cur ? "on" : ""}" data-eng="${k}" style="flex-direction:column;gap:6px"><span class="row"><span class="eng" style="--c:${e.color}"><b>${e.name[0]}</b>${e.name}</span></span><span class="badge b-line xs">${e.tag}</span><p>${e.desc}</p></div>`).join("")}</div>`, { icon: "db", tip: ["Log storage", "<p>All three store the same events with the same schema; the Logs page and alert rules work the same on each.</p><ul><li><b>DuckDB</b>: embedded, default.</li><li><b>chDB</b>: embedded ClickHouse engine, faster on large volumes.</li><li><b>ClickHouse</b>: external server or cluster for high volume and replication.</li></ul><p>Switching engines can copy existing events as a background job.</p>"] })}
            ${card(`${E.name} settings`, `${cfg[cur]}<div class="row mt"><button class="btn" data-toast="${E.name}: connected, schema v4 present, write + read OK (34 ms)">${ic("zap")}Test</button><span class="grow"></span>${cur !== "duckdb" ? `<button class="btn" data-confirm="Switch to ${E.name}|New events go to ${E.name} right away. Copy the last 14 days (18.4M events) from DuckDB in the background?|Switch and copy">${ic("swap")}Switch to ${E.name}</button>` : `<button class="btn pri" data-toast="Saved">Save</button>`}</div>`, { icon: "cog" })}
            ${card("Retention", ["Verbose / Debug", "Information", "Warning", "Error / Fatal"].map((l, i) => `<div class="setrow"><div class="grow"><b>${l}</b></div><select class="input"><option ${i === 0 ? "selected" : ""}>3 days</option><option ${i === 1 ? "selected" : ""}>14 days</option><option ${i === 2 ? "selected" : ""}>30 days</option><option ${i === 3 ? "selected" : ""}>90 days</option><option>1 year</option></select></div>`).join("") + `<div class="setrow"><div class="grow"><b>Size cap</b><p>Delete oldest events first when storage passes this.</p></div><input class="input" value="50 GB" style="width:120px"></div>`, { icon: "clock" })}
            ${card("Collection on this Forge instance", `${hint("These are instance-wide defaults. Each service inherits them and can turn its own console ingest on or off in <b>Service › Settings › Logging</b>.", "", "info")}<div class="setrow"><div class="grow"><b>Container output</b><p>stdout/stderr of every container</p></div><div class="seg"><button class="on">On for all services</button><button class="">Off for all</button></div></div><div class="setrow"><div class="grow"><b>journald</b><p>Linux daemons run by Forge</p></div><div class="seg"><button class="on">On for all services</button><button class="">Off for all</button></div></div><div class="setrow"><div class="grow"><b>Windows event log</b><p>Windows services run by Forge</p></div><div class="seg"><button class="on">On for all services</button><button class="">Off for all</button></div></div><div class="setrow"><div class="grow"><b>Structured events (CLEF / Seq API)</b><p>Accept events sent with an ingest key</p></div><div class="seg"><button class="on">On for all services</button><button class="">Off for all</button></div></div><div class="setrow"><div class="grow"><b>Syslog / GELF listeners</b><p>UDP 514 and 12201 on the instance</p></div><div class="seg"><button class="">On for all services</button><button class="on">Off for all</button></div></div><div class="setrow"><div class="grow"><b>Ingest keys</b><p>3 keys · last used 1 min ago.</p></div><button class="btn" data-toast="Ingest keys drawer">Manage keys</button></div><div class="setrow"><div class="grow"><b>Overrides</b><p>2 services opt out, 1 opts in.</p></div><a class="btn" href="services.html">See services</a></div>`, { icon: "download" })}
          </div><div class="col" style="position:sticky;top:76px">${card("Current store", `<div class="row mb"><span class="eng" style="--c:${ENGS.duckdb.color}"><b>D</b>DuckDB</span>${badge("ok", "healthy")}</div><dl class="dl"><dt>On disk</dt><dd>2.1 GB</dd><dt>Events</dt><dd>18.4M (14 days)</dd><dt>Compression</dt><dd>9.8×</dd><dt>Ingest</dt><dd>~21 events/s</dd><dt>Query p95</dt><dd>140 ms</dd></dl><div class="mt">${V.mini({ vals: series(24, 21, 12, 3), unit: " ev/s", color: "teal", cap: "Ingest rate · 24h" })}</div><div class="mt">${V.minibars([1.2, 1.4, 1.5, 1.7, 1.8, 2.0, 2.1], [], { unit: " GB", cap: "Size per day", labels: V.DAYS7() })}</div>`, { icon: "activity" })}</div></div>`;
        };
        b.addEventListener("click", (e) => { const p = e.target.closest("[data-eng]"); if (p) { cur = p.dataset.eng; draw(); } });
        draw();
      } },
      { id: "backups", label: "Backups", icon: "hdd", render: (b) => { b.innerHTML = sec([["Control plane backup", "Database and PKI, encrypted.", '<select class="input"><option>Daily 01:00</option></select>'], ["Destination", "S3-compatible bucket (e.g. RustFS).", '<input class="input mono" value="s3://forge-backups">'], ["Last backup", "2h ago · 48 MB", '<button class="btn" data-toast="Backup started">Back up now</button>']]); } },
      { id: "updates", label: "Updates", icon: "download", render: (b) => { b.innerHTML = sec([["Server version", "0.9.4 · up to date", badge("ok", "latest")], ["Release channel", "", '<select class="input"><option>stable</option><option>beta</option></select>'], ["Agents behind", "lab-d 0.9.3, lab-g 0.9.1", '<button class="btn" data-toast="Agent updates queued">Update all</button>']]); } },
      { id: "plugins", label: "Plugins", icon: "zap", render: (b) => { b.innerHTML = card("", `<div class="setrow"><div class="grow"><b>uptime-probe</b><p>Signed · v1.2.0 · HTTP checks from agents</p></div>${badge("active")}<button class="switch on" role="switch" aria-label="uptime-probe"></button></div><div class="setrow"><div class="grow"><b>analytics</b><p>Signed · v0.4.1 · usage dashboards</p></div>${badge("stopped", "disabled")}<button class="switch" role="switch" aria-label="analytics"></button></div>`); } },
    ]);
  };

  /* ---------- Applications (aaPanel-style launcher) ----------
     An app is a tile that opens a page: a built-in tool, a service's web UI proxied through Forge, or a plugin. */
  const APPS = [
    { id: "files", name: "File manager", kind: "builtin", icon: "folder", color: "#1f6fc4", desc: "Browse and edit files on any node" },
    { id: "terminal", name: "Terminal", kind: "builtin", icon: "terminal", color: "#172b45", desc: "Audited shell on any node" },
    { id: "db", name: "DB Studio", kind: "builtin", icon: "db", color: "#16865f", desc: "Every SQL database, signed in (CloudBeaver)", launch: "tool:studio" },
    { id: "cron", name: "Scheduled tasks", kind: "builtin", icon: "clock", color: "#c05a14", desc: "Cron jobs across nodes" },
    { id: "backups", name: "Backups", kind: "builtin", icon: "hdd", color: "#7048c8", desc: "Volume and database backups" },
    { id: "firewall", name: "Firewall", kind: "builtin", icon: "shield", color: "#c63d4f", desc: "Open ports and allow-lists per node" },
    { id: "grafana", name: "Grafana", kind: "service", svc: "s6", icon: "activity", color: "#f46800", desc: "Dashboards (observability stack)" },
    { id: "wiki", name: "Wiki.js", kind: "service", svc: "s11", icon: "book", color: "#1976d2", desc: "Team wiki" },
    { id: "workpilot", name: "WorkPilot", kind: "service", svc: "w2", icon: "grid", color: "#16865f", desc: "WorkPilot app (production)" },
    { id: "rustfs", name: "RustFS console", kind: "service", svc: "w6", icon: "hdd", color: "#c72c48", desc: "Buckets and objects" },
    { id: "uptime", name: "Uptime probe", kind: "plugin", icon: "zap", color: "#0f8a8a", desc: "Signed plugin · HTTP checks" },
    { id: "analytics", name: "Analytics", kind: "plugin", icon: "scale", color: "#3f55c6", desc: "Signed plugin · usage dashboards", off: true },
  ];
  const AK = { builtin: ["Built-in", "b-acc"], service: ["Service UI", "b-teal"], plugin: ["Plugin", "b-vio"] };
  const appTile = (a) => `<a class="apptile ${a.off ? "off" : ""}" href="${a.launch ? launchHref(a.launch) : `app.html?id=${a.id}`}"${a.launch ? ' target="_blank" rel="noopener"' : ""} title="${esc(a.desc)}">${a.kind === "service" && WEBUIS.some((w) => w.svc === a.svc && w.signin !== "own") ? `<span class="app-sso" title="Opens signed in">${ic("lock")}SSO</span>` : ""}<span class="app-ic" style="--c:${a.color}">${ic(a.icon)}</span><b>${esc(a.name)}</b><span class="xs faint trunc">${a.kind === "service" ? esc(envPath(svcOf(a.svc).env)) : AK[a.kind][0]}</span>${a.kind === "service" && svcOf(a.svc).status !== "running" ? '<span class="app-dot t-bad dot"></span>' : a.off ? '<span class="app-dot dot"></span>' : ""}</a>`;
  function addAppDrawer() {
    drawer("Add application", `<div class="field"><label>What kind</label><div class="col" style="gap:8px"><div class="pick on" data-group="ak">${ic("box")}<div><b>A service's web UI</b><p>Pick a service with an HTTP port; Forge proxies it behind your login.</p></div></div><div class="pick" data-group="ak">${ic("zap")}<div><b>Plugin</b><p>Install a signed plugin from the catalog or upload one.</p></div></div><div class="pick" data-group="ak">${ic("link")}<div><b>Bookmark</b><p>Any URL, opened in a new tab.</p></div></div></div></div>
      <div class="field"><label>Service</label><select class="input">${D.services.filter((s) => s.port).map((s) => `<option>${esc(envPath(s.env))} / ${esc(s.name)} :${s.port}</option>`).join("")}</select></div>
      <div class="grid g2"><div class="field"><label>Name</label><input class="input" placeholder="Grafana"></div><div class="field"><label>Icon colour</label><input type="color" class="input" value="#1f6fc4" style="padding:2px;width:60px"></div></div>
      <div class="field"><label>Who can open it</label><select class="input"><option>Anyone who can view the service</option><option>Operators and owners</option></select></div>`, `<button class="btn" data-close>Cancel</button><button class="btn pri" data-close data-toast="App added to the launcher">Add app</button>`, "Applications");
  }
  pages.apps = () => {
    const p = shell({ nav: "apps", crumbs: [["Applications"]] });
    p.innerHTML = `${phead("Applications", "Tools and app UIs in one place. Click a tile to open it.", `<button class="btn pri" id="aa">${ic("plus")}Add app</button>`, ["Applications", "<p>Three kinds of tiles: <b>built-in</b> tools (files, terminal, databases…), <b>service UIs</b> proxied through Forge with your login, and <b>plugins</b> (signed WebAssembly) that add their own pages.</p>"])}
      ${Object.entries(AK).map(([k, [l]]) => `<div class="secth"><h2>${l}${k === "plugin" ? "s" : k === "service" ? "s" : " tools"}</h2></div><div class="appgrid">${APPS.filter((a) => a.kind === k).map(appTile).join("")}${k === "plugin" ? `<button class="apptile add" data-addapp>${ic("plus")}<b>Add plugin</b><span class="xs faint">Catalog or upload</span></button>` : ""}</div>${k === "service" ? `<div class="secth"><h2>Databases</h2><a class="btn sm ghost" href="access.html#dbs">${ic("cog")}Manage</a></div><div class="appgrid">${DBS.map((d) => `<button type="button" class="apptile" data-dbtile="${d.id}" title="Open ${esc(d.s.name)} in ${d.clients.map(clientName).join(" or ")}"><span class="app-sso">${ic("lock")}SSO</span><span class="app-ic" style="--c:${ENGINFO[d.eng].color}">${ic(d.eng === "Redis" ? "zap" : "db")}</span><b>${esc(d.s.name)}</b><span class="xs faint trunc">${esc(envPath(d.s.env))} · ${d.eng}</span></button>`).join("")}</div>` : ""}`).join("")}`;
    p.addEventListener("click", (e) => { if (e.target.closest("#aa") || e.target.closest("[data-addapp]")) addAppDrawer(); const dt = e.target.closest("[data-dbtile]"); if (dt) openMenu(dt, DBS.find((d) => d.id === dt.dataset.dbtile).s); });
  };
  pages.app = () => {
    const a = APPS.find((x) => x.id === qs("id")) || APPS[0];
    const p = shell({ nav: "apps", crumbs: [["Applications", "apps.html"], [a.name]] });
    const s = a.svc ? svcOf(a.svc) : null;
    const others = APPS.filter((x) => x !== a).slice(0, 8);
    p.innerHTML = `<div class="phead"><div class="ph-t"><h1><span class="app-ic" style="--c:${a.color};width:40px;height:40px">${ic(a.icon)}</span>${esc(a.name)} <span class="badge ${AK[a.kind][1]}">${AK[a.kind][0]}</span></h1><p>${esc(a.desc)}${s ? ` · <a href="${svcHref(s)}">${esc(envPath(s.env))} / ${esc(s.name)}</a> ${badge(s.status)}` : ""}</p></div><div class="acts">${s ? `<a class="btn pri" href="${launchHref(`ui:${(WEBUIS.find((w) => w.svc === s.id) || { id: a.id }).id}`)}" target="_blank" rel="noopener">${ic("ext")}Open in new tab</a>` : ""}<button class="btn" data-toast="Pinned to the overview">${ic("tag")}Pin</button><button class="btn" data-toast="App settings">${ic("cog")}Settings</button></div></div>
      <div class="appdock">${others.map((o) => `<a href="app.html?id=${o.id}" title="${esc(o.name)}" class="app-ic sm" style="--c:${o.color}">${ic(o.icon)}</a>`).join("")}<a href="apps.html" class="app-ic sm more" title="All apps">${ic("grid")}</a></div>
      <div id="appb"></div>`;
    const b = p.querySelector("#appb");
    const N = D.nodes.filter((n) => n.status !== "offline");
    const nodePick = `<select class="input fsel">${N.map((n) => `<option>${n.name}</option>`).join("")}</select>`;
    if (a.id === "files") {
      b.innerHTML = card(`<span class="row">${nodePick}<span class="mono sm">/opt/forge</span></span>`, `<div class="fm"><div class="fm-tree">${["/", "etc", "opt", "  forge", "  postgresql", "srv", "var", "  log", "  lib/docker"].map((x, i) => `<div class="${i === 3 ? "on" : ""}" style="padding-left:${x.startsWith("  ") ? 26 : 10}px">${ic("folder")}${x.trim()}</div>`).join("")}</div><div class="fm-list"><table class="t"><thead><tr><th>Name</th><th>Size</th><th>Owner</th><th>Mode</th><th>Modified</th></tr></thead><tbody>${[["bin/", "—", "root", "755", "2d"], ["agent.toml", "1 KB", "forge", "640", "2d"], ["compose.yml", "1 KB", "forge", "644", "3d"], ["placement.json", "2 KB", "forge", "644", "1h"], ["backup.sh", "2 KB", "root", "750", "40d"]].map(([f, sz, o, m, t]) => `<tr class="click"><td data-label="Name">${ic(f.endsWith("/") ? "folder" : "file")} <span class="mono">${f}</span></td><td data-label="Size">${sz}</td><td data-label="Owner" class="mono sm">${o}</td><td data-label="Mode" class="mono sm">${m}</td><td data-label="Modified" class="muted">${t} ago</td></tr>`).join("")}</tbody></table></div></div>`, { pad: false, right: `<button class="btn sm">${ic("upload")}Upload</button><button class="btn sm">${ic("plus")}New</button>` });
    } else if (a.id === "terminal") {
      b.innerHTML = card(`<span class="row">${nodePick}<span class="badge b-warn">session is audited</span></span>`, `<div class="logs" style="height:440px;border-radius:0 0 var(--r) var(--r)">forge@lab-l:~$ docker ps --format '{{.Names}}  {{.Status}}'<br>api.1  Up 7 hours (healthy)<br>ui.1   Up 7 hours<br>worker.1  Up 7 hours<br>forge@lab-l:~$ <span style="background:#cfe1f3">&nbsp;</span></div>`, { pad: false, right: `<button class="btn sm">${ic("plus")}Tab</button>` });
    } else if (a.id === "db") {
      b.innerHTML = `<div class="split" style="grid-template-columns:260px minmax(0,1fr)">${card("Connections", D.services.filter((x) => /postgres|redis|clickhouse/.test(x.name)).map((x, i) => `<div class="row ${i === 0 ? "dbon" : ""}" style="padding:7px 4px">${ic("db")}<span class="grow"><b>${esc(x.name)}</b><div class="xs faint">${esc(envPath(x.env))}</div></span>${badge(x.status)}</div>`).join(""), { icon: "db" })}<div class="col">${card("Query · postgres (WorkPilot / production)", `<div id="sq"></div><div class="row mt"><span class="grow sm muted">Read-only role · 5 s timeout</span><button class="btn pri sm" data-toast="12 rows in 8 ms">${ic("play")}Run</button></div>`, { icon: "terminal" })}${card("Result", `<table class="t dense"><thead><tr><th>id</th><th>title</th><th>status</th><th>created_at</th></tr></thead><tbody>${[["1041", "Plan Q1 roadmap", "open"], ["1042", "Migrate storage to RustFS", "done"], ["1043", "Fix login redirect", "in progress"]].map((r) => `<tr>${r.map((c, k) => `<td data-label="${["id", "title", "status"][k]}" class="${k ? "" : "mono"}">${c}</td>`).join("")}<td class="mono xs">2026-12-0${r[0].slice(-1)}</td></tr>`).join("")}</tbody></table>`, { pad: false })}</div></div>`;
      U.editor(b.querySelector("#sq"), { value: "SELECT id, title, status, created_at\nFROM tasks\nWHERE project_id = 7\nORDER BY created_at DESC\nLIMIT 50;\n", language: "sql", file: "query.sql", height: 160 });
    } else if (a.id === "cron") {
      table(b, { rows: [["Nightly pg_dump", "0 2 * * *", "lab-n", "postgres", "ok", "6h ago"], ["Rotate logs", "0 * * * *", "all nodes", "root", "ok", "12m ago"], ["Purge preview envs", "30 3 * * *", "forge-server", "forge", "ok", "20h ago"], ["Sync ERP", "*/15 * * * *", "lab-e", "ErpSync", "failed", "8m ago"]].map(([n, c, w, u, s2, l]) => ({ n, c, w, u, s2, l })), noun: "tasks", text: (r) => r.n, quick: { get: (r) => r.s2 }, cols: [{ h: "Task", r: (r) => `<b>${r.n}</b>` }, { h: "Schedule", r: (r) => `<span class="mono">${r.c}</span>` }, { h: "Runs on", r: (r) => r.w }, { h: "As user", r: (r) => `<span class="mono sm">${r.u}</span>` }, { h: "Last run", r: (r) => `${badge(r.s2)} <span class="xs faint">${r.l}</span>` }, { h: "", r: () => `<button class="btn sm" data-toast="Run started">${ic("play")}Run now</button>` }], actions: `<button class="btn sm pri" data-toast="New task drawer">${ic("plus")}<span>Task</span></button>` });
    } else if (a.id === "backups" || a.id === "firewall") {
      table(b, a.id === "backups" ? { rows: D.volumes, noun: "volumes", text: (v) => v.name, cols: [{ h: "Volume", r: (v) => `<span class="mono nm">${v.name}</span>` }, { h: "Node", r: (v) => nodeOf(v.node).name }, { h: "Size", r: (v) => v.size }, { h: "Schedule", r: (v) => v.backup }, { h: "Last", r: (v) => (v.backup === "none" ? badge("warning", "never") : badge("ok", "2h ago")) }, { h: "", r: () => `<button class="btn sm" data-toast="Backup queued">Back up</button> <button class="btn sm ghost" data-toast="Restore drawer">Restore</button>` }] } : { rows: D.nodes.filter((n) => n.status !== "offline").flatMap((n) => [["22/tcp", "office-lan only"], ["80,443/tcp", n.group === "g-edge" || n.id === "n12" ? "anywhere" : "—"], ["51820/udp", "forge-mesh"]].filter((r) => r[1] !== "—").map(([port, from]) => ({ n, port, from }))), noun: "rules", text: (r) => r.n.name + r.port, facets: [{ label: "Node", get: (r) => r.n.name }], groupBy: [{ label: "Node", get: (r) => r.n.name, render: (k, m) => `${ic("server")}<span>${esc(k)}</span>${grpChip(m[0].n.group)}` }], cols: [{ h: "Port", r: (r) => `<span class="mono nm">${r.port}</span>` }, { h: "Allow from", r: (r) => r.from }, { h: "", r: () => `<button class="btn sm ghost">${ic("trash")}</button>` }] });
    } else {
      // Service UI or plugin: embedded through the Forge proxy
      b.innerHTML = `<div class="browser"><div class="br-bar"><span class="br-dots"><i></i><i></i><i></i></span><span class="br-url">${ic("lock")}<span class="mono">forge.example.com/apps/${a.id}/</span></span><span class="xs faint hide-phone">proxied with your Forge session</span><button class="btn sm ghost" data-toast="Reloaded">${ic("restart")}</button></div><div class="br-body"><div class="br-side">${Array.from({ length: 6 }, (_, i) => `<span style="width:${60 + ((i * 17) % 30)}%"></span>`).join("")}</div><div class="br-main"><div class="br-h"><span class="app-ic" style="--c:${a.color}">${ic(a.icon)}</span><b>${esc(a.name)}</b></div><div class="grid g3">${[0, 1, 2].map((i) => `<div class="card bd">${V.mini({ vals: series(24, 40 + i * 10, 20, i + 2), color: ["acc", "teal", "vio"][i], cap: ["Requests", "Latency", "Errors"][i] })}</div>`).join("")}</div><div class="br-lines">${Array.from({ length: 6 }, (_, i) => `<span style="width:${50 + ((i * 23) % 45)}%"></span>`).join("")}</div></div></div></div>`;
    }
  };

  /* ---------- Profile (from the account menu) ---------- */
  pages.profile = () => {
    const p = shell({ nav: "", crumbs: [["Profile"]] });
    p.innerHTML = `${phead(`<span class="avatar" style="width:44px;height:44px;font-size:15px">AB</span>Abdullah`, "abdullah@orbyntech.com · Owner of Acme Inc", `<a class="btn danger" href="login.html">${ic("out")}Sign out</a>`)}<div id="pf"></div>`;
    tabs("#pf", [
      { id: "profile", label: "Profile", icon: "users", render: (b) => { b.innerHTML = card("", `<div class="grid g2"><div class="field"><label>Name</label><input class="input" value="Abdullah"></div><div class="field"><label>Email</label><input class="input" value="abdullah@orbyntech.com"></div><div class="field"><label>Username</label><input class="input mono" value="abdullah" disabled></div><div class="field"><label>Time zone</label><select class="input"><option>Europe/Amsterdam</option><option>UTC</option></select></div></div><div class="row"><span class="grow"></span><button class="btn pri" data-toast="Profile saved">Save</button></div>`); } },
      { id: "security", label: "Security & MFA", icon: "shield", render: (b) => { b.innerHTML = card("", `<div class="setrow"><div class="grow"><b>Password</b><p>Changed 41 days ago.</p></div><button class="btn" data-toast="Password drawer">Change</button></div><div class="setrow"><div class="grow"><b>Authenticator app</b><p>Enrolled. 8 recovery codes left.</p></div>${badge("ok", "on")}<button class="btn" data-toast="Recovery codes regenerated">New recovery codes</button></div><div class="setrow"><div class="grow"><b>Sessions</b><p>2 active: this browser, and Firefox on 198.51.100.4.</p></div><button class="btn danger" data-toast="Other sessions signed out">Sign out others</button></div>`); } },
      { id: "tokens", label: "API tokens", icon: "key", render: (b) => table(b, { rows: [{ n: "ci-deploy", s: "Deploy · Storefront", c: "40d ago", u: "1m ago" }, { n: "laptop-cli", s: "Full (as me)", c: "9d ago", u: "2h ago" }], noun: "tokens", text: (t) => t.n, cols: [{ h: "Token", r: (t) => `<span class="mono nm">${t.n}</span>` }, { h: "Scope", r: (t) => t.s }, { h: "Created", r: (t) => t.c }, { h: "Last used", r: (t) => t.u }, { h: "", r: () => `<button class="btn sm danger" data-toast="Token revoked">Revoke</button>` }], actions: `<button class="btn sm pri" data-toast="Token created; shown once">${ic("plus")}<span>Token</span></button>` }) },
      { id: "prefs", label: "Preferences", icon: "cog", render: (b) => { b.innerHTML = card("", `<div class="setrow"><div class="grow"><b>Theme</b></div><div class="seg"><button class="on">Light</button><button onclick="UI.theme()">Dark</button><button>System</button></div></div><div class="setrow"><div class="grow"><b>Table density</b></div><div class="seg"><button class="on">Comfortable</button><button>Compact</button></div></div><div class="setrow"><div class="grow"><b>Email me about</b><p>Alarms from policies that include me, weekly summary.</p></div><button class="switch on" role="switch" aria-label="Email"></button></div>`); } },
    ]);
  };

  /* ================= App access: single sign-on into app web UIs and database clients (see app-sso-gateway.md) =================
     The console never talks to an app directly. "Open" mints a one-time ticket; the new tab lands on the gateway origin
     (apps.forge.example.com), which swaps the ticket for an app-scoped cookie, then proxies to the app and signs the user in
     with an identity header, a session hand-off or an injected vault credential. Passwords never reach the browser. */
  const GW = "apps.forge.example.com";
  const tsAgo = (m) => Date.now() - m * 60000;
  const SIGNIN = {
    header: ["Trusted header", "b-acc", "The gateway sets the user in a header and strips any copy sent by the browser. The app only accepts it from the gateway."],
    signon: ["Session hand-off", "b-ind", "The gateway opens the app's own session for the user (phpMyAdmin signon, Adminer login plugin)."],
    basic: ["Injected credential", "b-teal", "The gateway adds the vault credential to each request to the app. The browser never sees it."],
    gate: ["Gateway only", "b-vio", "The tool has no login of its own. It listens on 127.0.0.1 and the gateway is the only way in."],
    own: ["App's own login", "b-line", "Not managed. The page opens behind the gateway and the user signs in with an account in the app."],
  };
  const signBadge = (k) => `<span class="badge ${SIGNIN[k][1]}" title="${esc(SIGNIN[k][2])}">${SIGNIN[k][0]}</span>`;
  const TOOLS = [
    { id: "studio", name: "DB Studio", sub: "CloudBeaver Community", ver: "26.3", lic: "Apache-2.0", icon: "db", color: "#1f6fc4", port: 8978, user: "forge-cloudbeaver", mem: 610, status: "running", signin: "header", path: "studio", dbs: ["PostgreSQL", "MySQL", "MariaDB", "SQL Server", "ClickHouse", "Oracle", "SQLite", "DuckDB"], note: "The generic client for every SQL engine, and the one Forge opens for SQL Server, which has no web UI of its own." },
    { id: "pgadmin", name: "pgAdmin 4", sub: "pgAdmin Development Team", ver: "9.17", lic: "PostgreSQL", icon: "db", color: "#336791", port: 5050, user: "forge-pgadmin", mem: 240, status: "running", signin: "header", path: "pgadmin", dbs: ["PostgreSQL"], note: "Webserver authentication reads X-Forwarded-User. Forge writes the server list and a passfile per user tier." },
    { id: "pma", name: "phpMyAdmin", sub: "phpMyAdmin project", ver: "5.2", lic: "GPL-2.0", icon: "db", color: "#e77e23", port: 9081, user: "forge-pma", mem: 90, status: "running", signin: "signon", path: "phpmyadmin", dbs: ["MySQL", "MariaDB"], note: "auth_type = signon. A small Forge sign-on script opens the phpMyAdmin session; the password stays server-side." },
    { id: "rcmd", name: "Redis Commander", sub: "redis-commander", ver: "0.9", lic: "MIT", icon: "zap", color: "#c63d4f", port: 8081, user: "forge-rediscmd", mem: 70, status: "stopped", signin: "gate", path: "redis", dbs: ["Redis", "Valkey"], note: "Has no login of its own, so it binds to 127.0.0.1 and only the gateway can reach it. RedisInsight is SSPL, so it is not offered." },
    { id: "adminer", name: "Adminer", sub: "Jakub Vrána", ver: "5.4", lic: "Apache-2.0 / GPL-2.0", icon: "db", color: "#3f55c6", status: "available", signin: "signon", path: "adminer", dbs: ["MySQL", "PostgreSQL", "SQL Server", "SQLite", "Oracle"], note: "A one-file, low-memory alternative to DB Studio for small installs. SQL Server needs Microsoft's PHP drivers on the Forge host." },
  ];
  const toolOf = (id) => TOOLS.find((t) => t.id === id);
  const dbEngine = (s) => (/postgres/.test(s.image) ? "PostgreSQL" : /redis/.test(s.image) ? "Redis" : /clickhouse/.test(s.image) ? "ClickHouse" : /MSSQL|SQL Server/.test(s.image) ? "SQL Server" : /mariadb|mysql/i.test(s.image) ? "MariaDB" : null);
  const ENGINFO = {
    PostgreSQL: { admin: "postgres", clients: ["pgadmin", "studio"], color: "#336791" },
    MariaDB: { admin: "root", clients: ["pma", "studio"], color: "#b0603e" },
    "SQL Server": { admin: "sa", clients: ["studio"], color: "#a91d22" },
    ClickHouse: { admin: "default", clients: ["studio", "play"], color: "#b89400" },
    Redis: { admin: "default", clients: ["rcmd"], color: "#c63d4f" },
  };
  const TIER = { ro: ["Read-only", "forge_ro", "b-line", "eye"], rw: ["Read/write", "forge_rw", "b-teal", "file"], admin: ["Superuser", null, "b-or", "shield"] };
  const tierBadge = (k) => `<span class="badge ${TIER[k][2]}">${ic(TIER[k][3])}${TIER[k][0]}</span>`;
  const slugOf = (s) => `${envPath(s.env)}-${s.name}`.toLowerCase().replace(/[^a-z0-9]+/g, "-");
  const DBS = D.services.filter((s) => dbEngine(s)).map((s, i) => {
    const eng = dbEngine(s), e = ENGINFO[eng];
    return { id: "db-" + s.id, s, eng, clients: e.clients, admin: e.admin, item: `${slugOf(s)} · ${e.admin}`, rotated: [3, 12, 41, 9, 88, 2, 21, 5, 64, 17][i % 10], tiers: eng === "Redis" ? ["ro", "admin"] : ["ro", "rw", "admin"] };
  });
  const clientName = (c) => (c === "play" ? "ClickHouse Play" : toolOf(c).name);
  const WEBUIS = [
    { id: "grafana", name: "Grafana", svc: "s6", icon: "activity", color: "#f46800", signin: "header", path: "grafana", desc: "Dashboards for the observability stack", roles: { Owner: "Admin", Operator: "Editor", Deployer: "Editor", Developer: "Viewer", Viewer: "Viewer" }, appRoles: ["Viewer", "Editor", "Admin"] },
    { id: "loki", name: "Loki (Explore)", svc: "s6", icon: "logs", color: "#f2a33a", signin: "header", path: "grafana/explore", desc: "Loki has no UI; opens Grafana Explore on the Loki data source Forge provisioned", via: "grafana" },
    { id: "chplay", name: "ClickHouse Play", svc: "s17", icon: "db", color: "#b89400", signin: "basic", path: "clickhouse/play", desc: "ClickHouse's built-in query page", roles: { Owner: "default", Operator: "forge_rw", Deployer: "forge_ro", Developer: "forge_ro", Viewer: "forge_ro" }, appRoles: ["forge_ro", "forge_rw", "default"] },
    { id: "rustfs", name: "RustFS console", svc: "w6", icon: "hdd", color: "#c72c48", signin: "own", path: "rustfs", desc: "Buckets and objects; the console has its own login" },
    { id: "wiki", name: "Wiki.js", svc: "s11", icon: "book", color: "#1976d2", signin: "own", path: "wiki", desc: "Team wiki; users have their own accounts" },
  ];
  const SESS = [
    { u: "Abdullah", app: "DB Studio", tgt: "WorkPilot / production / postgres", tier: "admin", started: tsAgo(14), last: tsAgo(1), ip: "203.0.113.24", exp: "7h 46m" },
    { u: "Abdullah", app: "Grafana", tgt: "Storefront / production / observability", role: "Admin", started: tsAgo(52), last: tsAgo(6), ip: "203.0.113.24", exp: "7h 08m" },
    { u: "Amira Haddad", app: "DB Studio", tgt: "ERP Bridge / production / erp-db", tier: "rw", started: tsAgo(33), last: tsAgo(2), ip: "198.51.100.61", exp: "7h 27m" },
    { u: "Amira Haddad", app: "phpMyAdmin", tgt: "Internal Tools / production / wiki-db", tier: "ro", started: tsAgo(95), last: tsAgo(24), ip: "198.51.100.61", exp: "6h 25m", idle: true },
    { u: "Jonas Berg", app: "pgAdmin 4", tgt: "Storefront / staging / postgres", tier: "rw", started: tsAgo(8), last: tsAgo(0), ip: "192.0.2.77", exp: "7h 52m" },
    { u: "Jonas Berg", app: "ClickHouse Play", tgt: "Data Platform / production / clickhouse", role: "forge_ro", started: tsAgo(41), last: tsAgo(12), ip: "192.0.2.77", exp: "7h 19m" },
  ];
  const launchHref = (t) => `launch.html?t=${encodeURIComponent(t)}`;
  const accessOf = (s) => ({ uis: WEBUIS.filter((w) => w.svc === s.id), db: DBS.find((d) => d.s.id === s.id) });
  const hasAccess = (s) => { const a = accessOf(s); return a.uis.length > 0 || !!a.db; };

  // "Open ▾" menu for a service: its web UIs, then each database client with the tier the user would get
  function openMenu(anchor, s) {
    const { uis, db } = accessOf(s);
    const row = (href, icon, color, title, sub, right = "") => `<a class="menu-i oi" href="${href}" target="_blank" rel="noopener"><span class="app-ic xs" style="--c:${color}">${ic(icon)}</span><span class="grow"><b>${title}</b><span class="xs faint">${sub}</span></span>${right}${ic("ext", "faint")}</a>`;
    const html = `<div class="pop-h"><b>Open ${esc(s.name)}</b><span class="grow"></span><span class="xs faint">new tab · signed in</span></div><div class="pop-b oimenu">
      ${uis.map((w) => row(launchHref(`ui:${w.id}`), w.icon, w.color, esc(w.name), SIGNIN[w.signin][0])).join("")}
      ${db ? `${uis.length ? '<div class="oi-sep"></div>' : ""}<div class="oi-h">Database · ${db.eng}</div>${db.clients.filter((c) => !(c === "play" && uis.some((w) => w.id === "chplay"))).map((c) => row(launchHref(`db:${db.id}:${c}`), c === "play" ? "db" : toolOf(c).icon, c === "play" ? ENGINFO.ClickHouse.color : toolOf(c).color, clientName(c), c === "play" ? "Built-in query page" : `${toolOf(c).sub}${toolOf(c).status !== "running" ? " · stopped" : ""}`, tierBadge("rw"))).join("")}
        <div class="oi-foot xs muted">${ic("key")}<span>You get the <b>Read/write</b> tier as Owner on this environment. <a href="${launchHref(`db:${db.id}:${db.clients[0]}:admin`)}" target="_blank" rel="noopener">Open as superuser</a> (asks for MFA).</span></div>` : ""}
      </div>`;
    U.popover(anchor, html, { width: 340, cls: "oipop" });
  }

  // Flow strip: how one click becomes a signed-in tab
  const gwFlow = () => `<div class="gwflow">${[["user", "You click Open", "in the console"], ["key", "One-time ticket", "30 s, single use, POSTed"], ["globe", GW, "app-scoped cookie"], ["shield", "Gateway signs you in", "header, hand-off or vault credential"], ["server", "App on 127.0.0.1", "or on a node through a tunnel"]].map(([i, t, d], k) => `${k ? `<span class="gwf-ar">${ic("right")}</span>` : ""}<div class="gwf-s"><span class="gwf-i">${ic(i)}</span><div><b>${esc(t)}</b><span>${esc(d)}</span></div></div>`).join("")}</div>`;

  function uiDrawer(w) {
    const W = w || { name: "", svc: null, signin: "header", path: "", roles: { Owner: "Admin", Operator: "Editor", Deployer: "Editor", Developer: "Viewer", Viewer: "Viewer" }, appRoles: ["Viewer", "Editor", "Admin"] };
    const s = W.svc ? svcOf(W.svc) : null;
    const roles = W.roles ? Object.entries(W.roles) : [];
    drawer(w ? `Web UI · ${esc(w.name)}` : "Add web UI", `
      ${w ? "" : `<div class="field"><label>Service</label><select class="input">${D.services.filter((x) => x.port).map((x) => `<option>${esc(envPath(x.env))} / ${esc(x.name)} :${x.port}</option>`).join("")}</select><span class="help">Any service with an HTTP port. Catalog apps (Grafana, RabbitMQ, Prometheus…) are added automatically when installed.</span></div>`}
      <div class="grid g2"><div class="field"><label>Name</label><input class="input" value="${esc(W.name)}" placeholder="Grafana"></div><div class="field"><label>Preset</label><select class="input"><option>Grafana</option><option>Prometheus</option><option>RabbitMQ management</option><option>ClickHouse Play</option><option>Generic HTTP app</option></select></div></div>
      <div class="field"><label>Address ${info("Gateway address", `<p>Every web UI lives under a path on the gateway origin, <span class="mono">${GW}</span>, never on the console's own origin. Scripts in an app therefore cannot use your Forge session.</p><p>Apps that cannot run under a path can get their own subdomain in Gateway settings.</p>`)}</label><div class="pfx"><span class="mono">https://${GW}/</span><input class="input mono" value="${esc(W.path)}" placeholder="grafana"></div></div>
      <div class="field"><label>Sign-in</label><div class="col" style="gap:6px">${Object.entries(SIGNIN).map(([k, [l, , d]]) => `<div class="pick ${k === W.signin ? "on" : ""}" data-group="sgn">${signBadge(k)}<div><p style="margin:0">${esc(d)}</p></div></div>`).join("")}</div></div>
      ${roles.length ? `<div class="flabel mb">Role mapping ${info("Role mapping", "<p>Forge creates the user in the app on first open and sets the app role from the user's Forge role on this environment. Changing a Forge role takes effect on the next open.</p>")}</div><table class="t rolemap"><thead><tr><th>Forge role</th><th></th><th>Role in ${esc(W.name || "the app")}</th></tr></thead><tbody>${roles.map(([fr, ar]) => `<tr><td><b>${fr}</b></td><td class="faint">${ic("right")}</td><td><select class="input fsel">${W.appRoles.map((r) => `<option ${r === ar ? "selected" : ""}>${r}</option>`).join("")}<option>No access</option></select></td></tr>`).join("")}</tbody></table>` : ""}
      ${W.signin === "own" ? hint(`Not managed by Forge. Admins can reveal the app's admin password from the vault item <b class="mono">${s ? slugOf(s) : "…"} · admin</b>.`, "info", "key") : ""}
      <div class="grid g2 mt"><div class="field"><label>Who can open it</label><select class="input"><option>Anyone who can view the service</option><option>Operators and owners</option><option>Owners only</option></select></div><div class="field"><label>Idle timeout</label><select class="input"><option>Gateway default (30 min)</option><option>15 min</option><option>2 h</option></select></div></div>
      <div class="setrow"><div class="grow"><b>Show in Applications</b><p>Adds a tile to the launcher for everyone who can open it.</p></div><button class="switch on" role="switch" aria-label="Show in Applications"></button></div>`,
      `${w ? `<button class="btn danger" data-confirm="Remove ${esc(w.name)}|Remove this web UI from the gateway? Open sessions end; the service keeps running.|Remove|danger">${ic("trash")}Remove</button><span class="grow"></span>` : ""}<button class="btn" data-close>Cancel</button><button class="btn pri" data-close data-toast="Saved; gateway route reloaded">${ic("check")}Save</button>`, s ? `${esc(envPath(s.env))} / ${esc(s.name)}` : "App access");
  }

  function dbDrawer(d) {
    const s = d.s, n = nodeOf(s.nodes[0]), prot = envOf(s.env).protected;
    const map = { Owner: "admin", Operator: "rw", Deployer: "ro", Developer: d.tiers.includes("rw") ? "rw" : "ro", Viewer: "ro" };
    drawer(`${esc(s.name)} <span class="badge b-line">${d.eng}</span>`, `
      <div class="facts">${[["Environment", `${esc(envPath(s.env))}${prot ? ` ${ic("lock", "faint")}` : ""}`], ["Node", `${esc(n.name)} · <span class="mono">${n.ip}:${s.port}</span>`], ["Reached through", s.nodes[0] === "n5" ? "Port tunnel (agent dials out)" : "Cluster network"], ["Admin account", `<span class="mono">${d.admin}</span>`]].map(([k, v]) => `<div><span>${k}</span><b>${v}</b></div>`).join("")}</div>
      <div class="field mt"><label>Open with</label><div class="nodepick">${[...new Set([...d.clients, ...(["PostgreSQL", "MariaDB", "SQL Server", "ClickHouse"].includes(d.eng) && !d.clients.includes("studio") ? ["studio"] : [])])].map((c) => `<label class="cbx"><input type="checkbox" checked><span class="box">${ic("check")}</span><span class="grow"><b>${clientName(c)}</b></span><span class="xs faint">${c === "play" ? "built into ClickHouse" : `${toolOf(c).sub} · ${toolOf(c).status}`}</span></label>`).join("")}</div></div>
      <div class="flabel mb">Access tiers ${info("Access tiers", "<p>Forge keeps up to three database users per connection. The tier a person gets follows their Forge role on the environment. Passwords live in the vault and are injected by the gateway; nobody types or sees them.</p><p>The superuser tier always asks for MFA, and on protected environments also for a reason, which goes to the audit log.</p>")}</div>
      <table class="t tiers"><thead><tr><th>Tier</th><th>User · vault item</th><th>Rotated</th><th></th></tr></thead><tbody>${d.tiers.map((t) => `<tr><td>${tierBadge(t)}</td><td><span class="mono sm">${t === "admin" ? d.admin : TIER[t][1]}</span><div class="mono xs faint"><span class="trunc vitem" title="${t === "admin" ? esc(d.item) : `${slugOf(s)} · ${TIER[t][1]}`}">${t === "admin" ? esc(d.item) : `${slugOf(s)} · ${TIER[t][1]}`}</span></div></td><td class="sm ${t === "admin" && d.rotated > 60 ? "t-warn" : ""}">${t === "admin" ? d.rotated : Math.min(d.rotated, 7)}d ago</td><td><button class="btn sm ghost" data-confirm="Rotate ${TIER[t][0]} password|Forge sets a new password on ${esc(s.name)}, stores it in the vault and ends open sessions on this tier.|Rotate" title="Rotate now" aria-label="Rotate ${TIER[t][0]} password">${ic("restart")}</button></td></tr>`).join("")}</tbody></table>
      <div class="flabel mb mt">Who gets which tier</div>
      <table class="t rolemap"><thead><tr><th>Forge role</th><th></th><th>Tier</th></tr></thead><tbody>${Object.entries(map).map(([r, t]) => `<tr><td><b>${r}</b></td><td class="faint">${ic("right")}</td><td><select class="input fsel">${d.tiers.map((k) => `<option ${k === t ? "selected" : ""}>${TIER[k][0]}</option>`).join("")}<option>No access</option></select></td></tr>`).join("")}</tbody></table>
      <div class="grid g2 mt"><div class="field"><label>Rotate passwords</label><select class="input"><option>Every 30 days</option><option>Every 90 days</option><option>Manually</option></select></div><div class="field"><label>Read-only statement timeout</label><select class="input"><option>30 s</option><option>2 min</option><option>None</option></select></div></div>
      ${prot ? hint("Protected environment: superuser sessions need MFA and a reason, are limited to 1 hour and are flagged in the audit log.", "warn", "shield") : ""}`,
      `<button class="btn" data-toast="Connected as forge_ro in 42 ms">${ic("activity")}Test</button><span class="grow"></span><button class="btn" data-close>Cancel</button><button class="btn pri" data-close data-toast="Saved; DB Studio connection updated">${ic("check")}Save</button>`, `${esc(envPath(s.env))} · ${n.name}`);
  }

  function toolDrawer(t) {
    const inst = t.status !== "available";
    drawer(`${inst ? "" : "Install "}${esc(t.name)}`, `
      <div class="row mb"><span class="app-ic" style="--c:${t.color}">${ic(t.icon)}</span><div class="grow"><b>${esc(t.name)}</b> <span class="faint sm">${esc(t.sub)} · ${t.ver}</span><div class="xs muted">${esc(t.lic)} · ${signBadge(t.signin)}</div></div></div>
      <p class="sm muted" style="margin-top:0">${esc(t.note)}</p>
      <div class="field"><label>Where it runs</label><div class="col" style="gap:8px"><div class="pick on" data-group="tw">${ic("server")}<div><b>Beside the Forge server</b><p>Native install, its own system user, listens on 127.0.0.1 only.</p></div></div><div class="pick" data-group="tw">${ic("cluster")}<div><b>On a node</b><p>For large installs; the gateway reaches it through a tunnel.</p></div></div></div></div>
      <div class="grid g2"><div class="field"><label>Runs as</label><input class="input mono" value="${t.user || `forge-${t.id}`}"></div><div class="field"><label>Listens on</label><input class="input mono" value="127.0.0.1:${t.port || 8090}"></div></div>
      <div class="grid g2"><div class="field"><label>Memory limit</label><select class="input"><option>${t.id === "studio" ? "1 GB" : "256 MB"}</option><option>512 MB</option><option>2 GB</option></select></div><div class="field"><label>Updates</label><select class="input"><option>Follow the Forge release feed</option><option>Pin this version</option></select></div></div>
      <div class="field"><label>Gateway path</label><div class="pfx"><span class="mono">https://${GW}/</span><input class="input mono" value="${t.path}"></div></div>
      <div class="field"><label>Connections</label><div class="chips">${DBS.filter((d) => t.dbs.includes(d.eng === "MariaDB" ? "MariaDB" : d.eng)).map((d) => `<span class="chip on">${ic("check")}${esc(d.s.name)} <span class="faint">${esc(envOf(d.s.env).name)}</span></span>`).join("") || '<span class="xs faint">No matching databases yet. New ones are added when installed.</span>'}</div><span class="help">Forge adds every matching database, with its tiers, and keeps the list in sync.</span></div>`,
      inst ? `<button class="btn danger" data-confirm="Uninstall ${esc(t.name)}|Stop and remove ${esc(t.name)} from the Forge server? Its saved queries and settings are deleted.|Uninstall|danger">${ic("trash")}Uninstall</button><span class="grow"></span><button class="btn" data-close>Cancel</button><button class="btn pri" data-close data-toast="Saved; ${esc(t.name)} restarted">${ic("check")}Save</button>` : `<button class="btn" data-close>Cancel</button><button class="btn pri" data-close data-toast="Installing ${esc(t.name)} beside the Forge server (job j-9951)">${ic("download")}Install</button>`, "Companion tool");
  }

  pages.access = () => {
    const p = shell({ nav: "access", crumbs: [["App access"]] });
    const inst = TOOLS.filter((t) => t.status !== "available");
    p.innerHTML = `${phead("App access", "Open app web UIs and database clients in a new tab, already signed in. Credentials stay in the vault.", `<button class="btn" id="gws">${ic("cog")}Gateway</button><button class="btn pri" id="addui">${ic("plus")}Web UI</button>`, ["App access", `<p>Forge signs you into the web UIs of installed apps (Grafana, pgAdmin, phpMyAdmin…) and into <b>DB Studio</b>, a generic database client for engines without a good web UI, like SQL Server.</p><p>Everything opens on the gateway, <span class="mono">${GW}</span>. The gateway checks your Forge access, then signs you in. Admin passwords are kept in the vault and never reach the browser.</p>`])}
      <div class="grid g4 mb">${kpi("Web UIs", WEBUIS.length, `${WEBUIS.filter((w) => w.signin !== "own").length} with single sign-on`, "grid")}${kpi("Databases", DBS.length, `${new Set(DBS.map((d) => d.eng)).size} engines · ${DBS.filter((d) => d.rotated > 60).length} need rotation`, "db")}${kpi("Companion tools", `${inst.filter((t) => t.status === "running").length}/${inst.length}`, "running beside Forge", "box")}${kpi("Open sessions", SESS.length, `${new Set(SESS.map((x) => x.u)).size} people · idle 30 min`, "users")}</div>
      <div class="card mb gwcard"><div class="bd">${gwFlow()}</div></div>
      <div id="act"></div>`;
    tabs(p.querySelector("#act"), [
      { id: "uis", label: "Web UIs", icon: "grid", count: WEBUIS.length, render: (b) => table(b, { rows: WEBUIS, noun: "web UIs", placeholder: "Search app, service…", text: (w) => w.name + envPath(svcOf(w.svc).env) + svcOf(w.svc).name, quick: { get: (w) => (w.signin === "own" ? "not managed" : "single sign-on") }, facets: [{ label: "Sign-in", get: (w) => SIGNIN[w.signin][0] }, { label: "Project", get: (w) => envPath(svcOf(w.svc).env).split(" / ")[0] }],
        onRow: (w) => uiDrawer(w),
        cols: [
          { h: "App", r: (w) => `<span class="row"><span class="app-ic xs" style="--c:${w.color}">${ic(w.icon)}</span><span><b>${esc(w.name)}</b><div class="xs faint">${esc(w.desc)}</div></span></span>`, sort: (w) => w.name },
          { h: "Service", r: (w) => { const s = svcOf(w.svc); return `<a href="${svcHref(s)}">${esc(envPath(s.env))} / ${esc(s.name)}</a>`; } },
          { h: "Sign-in", r: (w) => signBadge(w.signin) },
          { h: "Address", r: (w) => `<span class="mono xs">${GW}/${w.path}/</span>` },
          { h: "Status", r: (w) => badge(svcOf(w.svc).status) },
          { h: "", r: (w) => `<a class="btn sm" href="${launchHref(`ui:${w.id}`)}" target="_blank" rel="noopener">${ic("ext")}Open</a>` },
        ], actions: `<button class="btn sm pri" data-addui>${ic("plus")}<span>Web UI</span></button>` }) },
      { id: "dbs", label: "Databases", icon: "db", count: DBS.length, render: (b) => table(b, { rows: DBS, noun: "databases", placeholder: "Search database, environment, node…", text: (d) => d.s.name + envPath(d.s.env) + d.eng + nodeOf(d.s.nodes[0]).name, quick: { get: (d) => (d.rotated > 60 ? "rotate soon" : "ok") }, facets: [{ label: "Engine", get: (d) => d.eng }, { label: "Client", get: (d) => clientName(d.clients[0]) }],
        groupBy: [{ label: "Engine", get: (d) => d.eng, render: (k) => `<span class="dbdot" style="--c:${ENGINFO[k].color}"></span><b>${esc(k)}</b>`, aside: (k, m) => `<span class="xs faint">opens in ${ENGINFO[k].clients.map(clientName).join(" or ")}</span>` }],
        onRow: (d) => dbDrawer(d),
        cols: [
          { h: "Database", r: (d) => `<span><b>${esc(d.s.name)}</b><div class="xs faint">${esc(envPath(d.s.env))}</div></span>`, sort: (d) => d.s.name },
          { h: "Node", r: (d) => `<span class="mono sm">${nodeOf(d.s.nodes[0]).name}:${d.s.port}</span>` },
          { h: "Opens in", r: (d) => d.clients.map((c) => `<span class="badge b-line">${clientName(c)}</span>`).join(" ") },
          { h: "Tiers", r: (d) => `<span class="row" style="gap:3px">${d.tiers.map(tierBadge).join("")}</span>` },
          { h: "Admin password", r: (d) => `<span class="row sm">${ic("key", "faint")}<span class="mono xs trunc vitem" title="${esc(d.item)}">${esc(d.item)}</span></span><div class="xs ${d.rotated > 60 ? "t-warn" : "faint"}">rotated ${d.rotated}d ago</div>` },
          { h: "", r: (d) => `<button class="btn sm" data-dbopen="${d.id}">${ic("ext")}Open${ic("down")}</button>` },
        ] }) },
      { id: "tools", label: "Companion tools", icon: "box", count: inst.length, render: (b) => { b.innerHTML = `<div class="row mb"><span class="grow sm muted">Open-source clients Forge installs natively beside the Forge server and keeps updated. Each runs as its own user and listens on 127.0.0.1.</span></div><div class="toolgrid">${TOOLS.map((t) => `<section class="card toolcard ${t.status}"><div class="tc-h"><span class="app-ic" style="--c:${t.color}">${ic(t.icon)}</span><div class="grow"><b>${esc(t.name)}</b><div class="xs faint">${esc(t.sub)}${t.ver ? ` · ${t.ver}` : ""}</div></div>${t.status === "available" ? '<span class="badge">not installed</span>' : badge(t.status)}</div>
          <p class="sm muted tc-n">${esc(t.note)}</p>
          <div class="tc-f">${[["License", t.lic], ["Sign-in", SIGNIN[t.signin][0]], ["Address", `${GW}/${t.path}/`], ...(t.status === "available" ? [] : [["Runs as", t.user], ["Listens", `127.0.0.1:${t.port}`], ["Memory", mb(t.mem)]])].map(([k, v]) => `<div><span>${k}</span><b class="${/Address|Runs|Listens/.test(k) ? "mono" : ""}">${esc(v)}</b></div>`).join("")}</div>
          <div class="chips tc-d">${t.dbs.map((x) => `<span class="chip">${esc(x)}</span>`).join("")}</div>
          <div class="tc-a">${t.status === "available" ? `<button class="btn sm pri" data-tool="${t.id}">${ic("download")}Install</button>` : `${t.status === "running" ? `<a class="btn sm" href="${launchHref(`tool:${t.id}`)}" target="_blank" rel="noopener">${ic("ext")}Open</a>` : `<button class="btn sm" data-toast="${esc(t.name)} starting">${ic("play")}Start</button>`}<button class="btn sm ghost" data-toast="${esc(t.name)} restarted">${ic("restart")}Restart</button><span class="grow"></span><button class="btn sm ghost" data-tool="${t.id}" aria-label="Settings" title="Settings">${ic("cog")}</button>`}</div></section>`).join("")}</div>`; } },
      { id: "sessions", label: "Sessions", icon: "users", count: SESS.length, render: (b) => table(b, { rows: SESS, noun: "sessions", placeholder: "Search person, app…", text: (x) => x.u + x.app + x.tgt, quick: { get: (x) => (x.idle ? "idle" : "active") }, facets: [{ label: "App", get: (x) => x.app }, { label: "Person", get: (x) => x.u }],
        cols: [
          { h: "Person", r: (x) => `<b>${esc(x.u)}</b>`, sort: (x) => x.u },
          { h: "App", r: (x) => `<span><b>${esc(x.app)}</b><div class="xs faint">${esc(x.tgt)}</div></span>` },
          { h: "Access", r: (x) => (x.tier ? tierBadge(x.tier) : `<span class="badge b-line">${esc(x.role)}</span>`) },
          { h: "Started", r: (x) => ago(x.started), sort: (x) => -x.started },
          { h: "Last active", r: (x) => `${ago(x.last)}${x.idle ? ' <span class="badge b-or">idle</span>' : ""}`, sort: (x) => -x.last },
          { h: "From", r: (x) => `<span class="mono sm">${x.ip}</span>` },
          { h: "Ends in", r: (x) => `<span class="sm">${x.exp}</span>` },
          { h: "", r: (x) => `<button class="btn sm ghost" data-confirm="End session|End ${esc(x.u)}'s ${esc(x.app)} session? The tab is signed out on its next request.|End session|danger">${ic("x")}End</button>` },
        ], actions: `<button class="btn sm" data-confirm="End all sessions|Sign everyone out of every app opened through the gateway?|End all|danger">${ic("x")}<span>End all</span></button>` }) },
      { id: "gateway", label: "Gateway", icon: "shield", render: (b) => gatewaySettings(b) },
    ]);
    p.addEventListener("click", (e) => {
      if (e.target.closest("#addui") || e.target.closest("[data-addui]")) return uiDrawer(null);
      if (e.target.closest("#gws")) { p.querySelector('#act [data-t="gateway"]')?.click(); return; }
      const t = e.target.closest("[data-tool]");
      if (t) return toolDrawer(toolOf(t.dataset.tool));
      const o = e.target.closest("[data-dbopen]");
      if (o) { const d = DBS.find((x) => x.id === o.dataset.dbopen); openMenu(o, d.s); }
    });
  };

  function gatewaySettings(b) {
    b.innerHTML = `<div class="grid g2">
      ${card("Address", `<div class="col" style="gap:8px">${[["sub", "Path on a separate origin", `https://${GW}/&lt;app&gt;/`, "Recommended. One certificate; apps can't use the Forge session."], ["port", "Path on a separate port", "https://forge.example.com:8443/&lt;app&gt;/", "For installs without a spare hostname. A different port is a different origin."], ["dom", "Subdomain per app", "https://&lt;app&gt;.apps.forge.example.com/", "Strongest isolation between apps; needs wildcard DNS and a wildcard certificate."]].map(([k, t, ex, d]) => `<div class="pick ${k === "sub" ? "on" : ""}" data-group="gwm"><div><b>${t}</b><p class="mono xs">${ex}</p><p>${d}</p></div></div>`).join("")}</div>
        <div class="grid g2 mt"><div class="field"><label>Gateway hostname</label><input class="input mono" value="${GW}"></div><div class="field"><label>Certificate</label><select class="input"><option>ACME (automatic)</option><option>Same as the console</option><option>Upload</option></select></div></div>
        <p class="xs muted gwnote">${ic("shield")}<span>Never on the console's own origin: a script in any proxied app would otherwise ride on your Forge session.</span></p>`, { icon: "globe" })}
      ${card("Sessions", `<div class="grid g2"><div class="field"><label>Idle timeout</label><select class="input"><option>30 min</option><option>15 min</option><option>2 h</option></select></div><div class="field"><label>Longest session</label><select class="input"><option>8 h</option><option>1 h</option><option>12 h</option></select></div></div>
        <div class="setrow"><div class="grow"><b>End app sessions on Forge sign-out</b><p>Signing out of the console signs out of every app tab.</p></div><button class="switch on" role="switch" aria-label="End on sign-out"></button></div>
        <div class="setrow"><div class="grow"><b>MFA for the superuser tier</b><p>Asked every time, even with a recent MFA sign-in.</p></div><button class="switch on" role="switch" aria-label="MFA for superuser"></button></div>
        <div class="setrow"><div class="grow"><b>Reason on protected environments</b><p>Superuser sessions ask why; the answer goes to the audit log.</p></div><button class="switch on" role="switch" aria-label="Reason"></button></div>
        <div class="setrow"><div class="grow"><b>Allow embedding in the console</b><p>Apps can render inside Applications as well as in a new tab.</p></div><button class="switch" role="switch" aria-label="Embedding"></button></div>`, { icon: "clock" })}
      ${card("Identity headers", `<p class="sm muted" style="margin-top:0">Set by the gateway on every proxied request. Any copy sent by the browser is removed first.</p><table class="t"><thead><tr><th>Header</th><th>Value</th><th>Used by</th></tr></thead><tbody>${[["X-Forge-User", "abdullah", "every app"], ["X-Forge-Email", "abdullah@orbyntech.com", "Grafana, pgAdmin"], ["X-Forge-Role", "Admin (mapped)", "Grafana, DB Studio"], ["X-WEBAUTH-USER", "abdullah", "Grafana auth.proxy"], ["X-Forwarded-User", "abdullah", "pgAdmin webserver auth"], ["X-Forge-Signature", "HMAC of the above, 60 s", "sign-on scripts"]].map(([h, v, u]) => `<tr><td class="mono sm">${h}</td><td class="mono xs">${esc(v)}</td><td class="sm">${u}</td></tr>`).join("")}</tbody></table>`, { icon: "shield" })}
      ${card("Audit", `<div class="setrow"><div class="grow"><b>Record every open</b><p>Who opened which app, the tier, the reason and from where. Always on.</p></div><button class="switch on" role="switch" aria-label="Record opens" disabled></button></div>
        <div class="setrow"><div class="grow"><b>Record SQL from DB Studio</b><p>Statements run on the superuser tier are copied to the audit log.</p></div><button class="switch on" role="switch" aria-label="Record SQL"></button></div>
        <div class="setrow"><div class="grow"><b>Record SQL on every tier</b><p>Also read-only and read/write. Large volumes on busy teams.</p></div><button class="switch" role="switch" aria-label="Record all SQL"></button></div>
        <div class="row mt"><span class="grow"></span><button class="btn pri" data-toast="Gateway settings saved">${ic("check")}Save</button></div>`, { icon: "file" })}
    </div>`;
  }

  /* New-tab sign-in page on the gateway origin. Real flow: the console POSTs the ticket here; this mockup reads ?t= and ?state=. */
  pages.launch = () => {
    const t = (qs("t") || "db:db-s19:studio").split(":");
    const state = qs("state") || (t[3] === "admin" ? "stepup" : "ok");
    let title, sub, icon, color, signin, cred, who, tier, path;
    if (t[0] === "ui") { const w = WEBUIS.find((x) => x.id === t[1]) || WEBUIS[0]; const s = svcOf(w.svc); title = w.name; sub = `${envPath(s.env)} / ${s.name}`; icon = w.icon; color = w.color; signin = w.signin; cred = w.signin === "basic" ? `${slugOf(s)} · forge_ro` : null; tier = w.roles ? w.roles.Owner : null; path = w.path; }
    else if (t[0] === "tool") { const x = toolOf(t[1]); title = x.name; sub = "Companion tool"; icon = x.icon; color = x.color; signin = x.signin; path = x.path; }
    else { const d = DBS.find((x) => x.id === t[1]) || DBS[0]; const c = t[2] || d.clients[0]; const k = t[3] === "admin" ? "admin" : "rw"; title = clientName(c); sub = `${envPath(d.s.env)} / ${d.s.name} · ${d.eng}`; icon = c === "play" ? "db" : toolOf(c).icon; color = c === "play" ? ENGINFO.ClickHouse.color : toolOf(c).color; signin = c === "play" ? "basic" : toolOf(c).signin; cred = `${slugOf(d.s)} · ${k === "admin" ? d.admin : TIER[k][1]}`; tier = TIER[k][0]; path = `${c === "play" ? "clickhouse/play" : toolOf(c).path}/${slugOf(d.s)}`; }
    who = "abdullah";
    const steps = [["shield", "Checked your access", "Owner on this environment · ticket used once"], ...(state === "stepup" || t[3] === "admin" ? [["key", "Confirmed MFA", "Passkey · reason: “Fix stuck migration lock”"]] : []), ...(cred ? [["lock", "Unsealed the credential", `${cred} · stays on the server`]] : []), ["user", `Signed you in to ${title}`, `${SIGNIN[signin][0]} · as ${who}${tier ? ` · ${tier}` : ""}`], ["ext", "Opening", `https://${GW}/${path}/`]];
    document.title = `Opening ${title} · Orbyn Forge`;
    document.body.classList.add("lch-body");
    const states = `<div class="lch-states xs faint">Mockup states: ${["ok", "stepup", "denied", "expired", "down"].map((k) => `<a href="launch.html?t=${encodeURIComponent(t.join(":"))}&state=${k}" class="${k === state ? "on" : ""}">${k}</a>`).join(" · ")}</div>`;
    const head = `<div class="lch-app"><span class="app-ic" style="--c:${color}">${ic(icon)}</span><div><b>${esc(title)}</b><span>${esc(sub)}</span></div></div>`;
    const card2 = (inner) => `<main class="lch"><div class="lch-brand">${ic("zap")}<b>Orbyn Forge</b><span class="xs faint mono">${GW}</span></div><section class="lch-card">${head}${inner}</section>${states}</main>`;
    if (state === "denied") { document.body.innerHTML = card2(`<div class="lch-msg bad">${ic("x")}<div><b>You can't open this</b><p>Your role on ${esc(sub.split(" · ")[0])} is <b>Viewer</b>, which has no access to ${esc(title)} here. Ask an owner of the environment for access.</p></div></div><div class="lch-acts"><a class="btn" href="index.html">${ic("left")}Back to Forge</a></div>`); return; }
    if (state === "expired") { document.body.innerHTML = card2(`<div class="lch-msg warn">${ic("clock")}<div><b>This link has already been used</b><p>Sign-in links work once and expire after 30 seconds, so a copied or reloaded link won't open the app. Open it again from Forge.</p></div></div><div class="lch-acts"><a class="btn pri" href="access.html">${ic("ext")}Open from Forge</a></div>`); return; }
    if (state === "down") { document.body.innerHTML = card2(`<div class="lch-msg warn">${ic("power")}<div><b>${esc(title)} isn't running</b><p>The gateway couldn't reach it on 127.0.0.1. Start it from App access, or ask an operator.</p></div></div><div class="lch-acts"><a class="btn" href="access.html#tools">${ic("cog")}App access</a><button class="btn pri" data-toast="Starting ${esc(title)}">${ic("play")}Start and retry</button></div>`); return; }
    if (state === "stepup") {
      document.body.innerHTML = card2(`<div class="lch-msg acc">${ic("shield")}<div><b>Superuser access needs MFA</b><p>You're opening the <b>superuser</b> tier on a protected environment. Confirm it's you and say why; the reason goes to the audit log.</p></div></div>
        <div class="field"><label>Reason</label><input class="input" placeholder="Fix stuck migration lock" value="Fix stuck migration lock"></div>
        <div class="lch-acts"><a class="btn" href="launch.html?t=${encodeURIComponent([t[0], t[1], t[2]].join(":"))}">Open as Read/write instead</a><a class="btn pri" href="launch.html?t=${encodeURIComponent(t.join(":"))}&state=ok">${ic("key")}Use passkey</a></div>
        <p class="xs faint" style="margin:10px 0 0">Superuser sessions end after 1 hour.</p>`);
      return;
    }
    document.body.innerHTML = card2(`<ol class="lch-steps">${steps.map(([i, a, d], k) => `<li style="--d:${k * 260}ms"><span class="lch-i">${ic(i)}</span><div><b>${esc(a)}</b><span class="${k === steps.length - 1 ? "mono" : ""}">${esc(d)}</span></div><span class="lch-ok">${ic("check")}</span></li>`).join("")}</ol>
      <div class="lch-frame" style="--d:${steps.length * 260 + 200}ms"><div class="lf-bar"><span class="lf-dots"><i></i><i></i><i></i></span><span class="lf-url mono">${ic("lock")}https://${GW}/${esc(path)}/</span><span class="badge b-acc">${who}${tier ? ` · ${esc(tier)}` : ""}</span></div><div class="lf-body">${t[0] === "ui" && t[1] !== "chplay" ? `<div class="lf-dash">${[1, 2, 3, 4].map((k) => `<div class="lf-panel"><span></span>${spark(series(18, 40, 30, k + 3), color, 160, 34)}</div>`).join("")}</div>` : `<div class="lf-db"><div class="lf-tree">${["public", "  users", "  projects", "  tasks", "  invoices", "audit", "  events"].map((x) => `<div class="${x.startsWith(" ") ? "sub" : ""}">${ic(x.startsWith(" ") ? "file" : "folder")}${esc(x.trim())}</div>`).join("")}</div><div class="lf-main"><pre class="lf-sql mono">SELECT id, name, status\n  FROM projects\n WHERE status = 'active'\n ORDER BY updated_at DESC\n LIMIT 50;</pre><div class="lf-grid">${["id", "name", "status"].map((h) => `<b>${h}</b>`).join("")}${[["1042", "Northwind rollout", "active"], ["1039", "Q3 audit", "active"], ["1031", "Mobile beta", "active"]].flat().map((c) => `<span>${c}</span>`).join("")}</div></div></div>`}</div></div>
      <p class="xs faint lch-note">${ic("lock")}The password was never sent to this browser. <a href="index.html">Back to Forge</a></p>`);
  };

  // Service page tab: the web UIs and database clients this service can be opened in, its tiers and open sessions
  function svcAccessTab(b, s) {
    const { uis, db } = accessOf(s);
    const sess = SESS.filter((x) => x.tgt === `${envPath(s.env)} / ${s.name}`);
    b.innerHTML = `<div class="grid g2">
      ${uis.length ? card("Web UIs", uis.map((w) => `<div class="setrow"><span class="app-ic xs" style="--c:${w.color}">${ic(w.icon)}</span><div class="grow"><b>${esc(w.name)}</b><p class="mono">${GW}/${w.path}/</p></div>${signBadge(w.signin)}<a class="btn sm" href="${launchHref(`ui:${w.id}`)}" target="_blank" rel="noopener">${ic("ext")}Open</a><button class="btn sm ghost" data-uicfg="${w.id}" aria-label="Configure" title="Configure">${ic("cog")}</button></div>`).join(""), { icon: "grid", tip: ["Web UIs", "<p>Opened in a new tab on the gateway and signed in with your Forge identity. Your role here decides your role in the app.</p>"] }) : ""}
      ${db ? card(`Database · ${db.eng}`, `<div class="row wrap mb" style="gap:6px">${db.clients.map((c) => `<a class="btn sm" href="${launchHref(`db:${db.id}:${c}`)}" target="_blank" rel="noopener">${ic("ext")}${clientName(c)}</a>`).join("")}<span class="grow"></span><button class="btn sm ghost" data-dbcfg="${db.id}">${ic("cog")}Configure</button></div>
        <table class="t"><thead><tr><th>Tier</th><th>User</th><th>Who gets it</th><th>Rotated</th></tr></thead><tbody>${db.tiers.map((t) => `<tr><td>${tierBadge(t)}</td><td class="mono sm">${t === "admin" ? db.admin : TIER[t][1]}</td><td class="sm">${t === "admin" ? "Owner (MFA each time)" : t === "rw" ? "Operator, Developer" : "Deployer, Viewer"}</td><td class="sm">${t === "admin" ? db.rotated : Math.min(db.rotated, 7)}d ago</td></tr>`).join("")}</tbody></table>
        <p class="xs faint" style="margin:8px 0 0">${ic("key")}Passwords live in the vault item <span class="mono">${esc(db.item)}</span> and its tier items; the gateway injects them.</p>`, { icon: "db" }) : ""}
      ${card("Open sessions", sess.length ? `<table class="t"><tbody>${sess.map((x) => `<tr><td><b>${esc(x.u)}</b><div class="xs faint">${esc(x.app)}</div></td><td>${x.tier ? tierBadge(x.tier) : `<span class="badge b-line">${esc(x.role)}</span>`}</td><td class="sm">${ago(x.last)}</td><td><button class="btn sm ghost" data-confirm="End session|End ${esc(x.u)}'s session?|End|danger">${ic("x")}</button></td></tr>`).join("")}</tbody></table>` : empty("No one has this open", "Sessions appear here while someone has a tab open."), { icon: "users", right: `<a class="btn sm" href="access.html#sessions">All sessions</a>` })}
    </div>`;
    b.addEventListener("click", (e) => {
      const u = e.target.closest("[data-uicfg]");
      if (u) return uiDrawer(WEBUIS.find((w) => w.id === u.dataset.uicfg));
      if (e.target.closest("[data-dbcfg]")) dbDrawer(db);
    });
  }

  const page = document.body.dataset.page;
  (pages[page] || pages.home)();
})();
