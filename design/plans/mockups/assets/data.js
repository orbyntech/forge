/* Mock data for the Forge mockups. Placeholder names and RFC 5737 addresses only. */
window.DB = (() => {
  const now = Date.now();
  const ago = (m) => now - m * 60000;

  const clusters = [
    { id: "c-prod", name: "prod-eu", mode: "swarm", desc: "Production Swarm, 3 managers", region: "eu-west", created: ago(60 * 24 * 90) },
    { id: "c-edge", name: "edge-native", mode: "native", desc: "Native nodes: daemons, Windows services, single-host Docker", region: "on-prem", created: ago(60 * 24 * 40) },
    { id: "c-lab", name: "lab", mode: "native", desc: "Test lab", region: "lab", created: ago(60 * 24 * 12) },
  ];

  const nodes = [
    { id: "n1", name: "lab-a", cluster: "c-prod", os: "Ubuntu 24.04", osk: "linux", ip: "192.0.2.11", role: "manager", status: "online", cpu: 38, mem: 61, disk: 44, cores: 8, ram: 32, agent: "0.9.4", docker: "27.3.1", uptime: "41d", labels: ["zone=a", "ssd"] },
    { id: "n2", name: "lab-b", cluster: "c-prod", os: "Ubuntu 24.04", osk: "linux", ip: "192.0.2.12", role: "manager", status: "online", cpu: 52, mem: 70, disk: 58, cores: 8, ram: 32, agent: "0.9.4", docker: "27.3.1", uptime: "41d", labels: ["zone=b", "ssd"] },
    { id: "n3", name: "lab-c", cluster: "c-prod", os: "Debian 12", osk: "linux", ip: "192.0.2.13", role: "manager", status: "online", cpu: 24, mem: 48, disk: 81, cores: 4, ram: 16, agent: "0.9.4", docker: "27.3.1", uptime: "12d", labels: ["zone=c"] },
    { id: "n4", name: "lab-d", cluster: "c-prod", os: "Ubuntu 22.04", osk: "linux", ip: "192.0.2.14", role: "worker", status: "degraded", cpu: 91, mem: 88, disk: 63, cores: 16, ram: 64, agent: "0.9.3", docker: "26.1.4", uptime: "3d", labels: ["gpu"] },
    { id: "n5", name: "lab-e", cluster: "c-edge", os: "Windows Server 2022", osk: "windows", ip: "192.0.2.21", role: "node", status: "online", cpu: 17, mem: 42, disk: 37, cores: 4, ram: 16, agent: "0.9.4", docker: null, uptime: "20d", labels: ["iis"] },
    { id: "n6", name: "lab-f", cluster: "c-edge", os: "Ubuntu 24.04", osk: "linux", ip: "192.0.2.22", role: "node", status: "online", cpu: 33, mem: 55, disk: 29, cores: 4, ram: 8, agent: "0.9.4", docker: "27.3.1", uptime: "20d", labels: [] },
    { id: "n7", name: "lab-g", cluster: "c-lab", os: "Debian 12", osk: "linux", ip: "192.0.2.31", role: "node", status: "offline", cpu: 0, mem: 0, disk: 52, cores: 2, ram: 4, agent: "0.9.1", docker: "25.0.3", uptime: "-", labels: [] },
  ];

  const projects = [
    { id: "p-shop", name: "Storefront", desc: "Customer-facing shop and its APIs", color: "#1f6fc4", owner: "Team Commerce" },
    { id: "p-int", name: "Internal Tools", desc: "Wiki, CI runners, dashboards", color: "#0f8a8a", owner: "Platform" },
    { id: "p-erp", name: "ERP Bridge", desc: "Windows services syncing the ERP", color: "#7048c8", owner: "Finance IT" },
    { id: "p-data", name: "Data Platform", desc: "Analytics pipeline and warehouse", color: "#c05a14", owner: "Data" },
  ];

  const envs = [
    { id: "e1", project: "p-shop", name: "production", cluster: "c-prod", protected: true },
    { id: "e2", project: "p-shop", name: "staging", cluster: "c-prod", protected: false },
    { id: "e3", project: "p-shop", name: "preview-pr-412", cluster: "c-lab", protected: false, ephemeral: true },
    { id: "e4", project: "p-int", name: "production", cluster: "c-edge", protected: true },
    { id: "e5", project: "p-erp", name: "production", cluster: "c-edge", protected: true },
    { id: "e6", project: "p-erp", name: "test", cluster: "c-edge", protected: false },
    { id: "e7", project: "p-data", name: "production", cluster: "c-prod", protected: true },
  ];

  // kind: container | stack | daemon | winsvc
  const services = [
    { id: "s1", env: "e1", name: "web", kind: "container", image: "ghcr.io/acme/storefront-web:2.14.0", replicas: [3, 3], nodes: ["n1", "n2", "n3"], status: "running", cpu: 22, mem: 640, domain: "shop.example.com", port: "3000", deployed: ago(42), version: "2.14.0", source: "registry", health: "healthy" },
    { id: "s2", env: "e1", name: "api", kind: "container", image: "ghcr.io/acme/storefront-api:5.2.1", replicas: [4, 4], nodes: ["n1", "n2", "n3", "n4"], status: "running", cpu: 41, mem: 1820, domain: "api.example.com", port: "8080", deployed: ago(180), version: "5.2.1", source: "git", health: "healthy" },
    { id: "s3", env: "e1", name: "worker", kind: "container", image: "ghcr.io/acme/storefront-api:5.2.1", replicas: [1, 2], nodes: ["n4"], status: "degraded", cpu: 88, mem: 2100, domain: null, port: null, deployed: ago(180), version: "5.2.1", source: "git", health: "unhealthy" },
    { id: "s4", env: "e1", name: "postgres", kind: "container", image: "postgres:16.4", replicas: [1, 1], nodes: ["n3"], status: "running", cpu: 9, mem: 1450, domain: null, port: "5432", deployed: ago(60 * 24 * 9), version: "16.4", source: "template", health: "healthy", volume: "pg-data" },
    { id: "s5", env: "e1", name: "redis", kind: "container", image: "redis:7.4-alpine", replicas: [1, 1], nodes: ["n2"], status: "running", cpu: 3, mem: 120, domain: null, port: "6379", deployed: ago(60 * 24 * 9), version: "7.4", source: "template", health: "healthy" },
    { id: "s6", env: "e1", name: "observability", kind: "stack", image: "compose: grafana + loki + promtail", replicas: [3, 3], nodes: ["n1"], status: "running", cpu: 12, mem: 900, domain: "grafana.example.com", port: "3000", deployed: ago(60 * 30), version: "rev 7", source: "compose", health: "healthy" },
    { id: "s7", env: "e2", name: "web", kind: "container", image: "ghcr.io/acme/storefront-web:2.15.0-rc1", replicas: [1, 1], nodes: ["n2"], status: "deploying", cpu: 6, mem: 210, domain: "staging.shop.example.com", port: "3000", deployed: ago(1), version: "2.15.0-rc1", source: "git", health: "starting" },
    { id: "s8", env: "e2", name: "api", kind: "container", image: "ghcr.io/acme/storefront-api:5.3.0-rc2", replicas: [1, 1], nodes: ["n2"], status: "running", cpu: 14, mem: 520, domain: "staging-api.example.com", port: "8080", deployed: ago(300), version: "5.3.0-rc2", source: "git", health: "healthy" },
    { id: "s9", env: "e2", name: "postgres", kind: "container", image: "postgres:16.4", replicas: [1, 1], nodes: ["n3"], status: "running", cpu: 2, mem: 380, domain: null, port: "5432", deployed: ago(60 * 24 * 20), version: "16.4", source: "template", health: "healthy" },
    { id: "s10", env: "e3", name: "web", kind: "container", image: "ghcr.io/acme/storefront-web:pr-412", replicas: [1, 1], nodes: ["n7"], status: "stopped", cpu: 0, mem: 0, domain: "pr-412.preview.example.com", port: "3000", deployed: ago(60 * 26), version: "pr-412", source: "git", health: "none" },
    { id: "s11", env: "e4", name: "wiki", kind: "container", image: "ghcr.io/requarks/wiki:2.5", replicas: [1, 1], nodes: ["n6"], status: "running", cpu: 5, mem: 310, domain: "wiki.example.com", port: "3000", deployed: ago(60 * 24 * 4), version: "2.5", source: "template", health: "healthy" },
    { id: "s12", env: "e4", name: "ci-runner", kind: "daemon", image: "systemd: forge-ci-runner.service", replicas: [1, 1], nodes: ["n6"], status: "running", cpu: 31, mem: 760, domain: null, port: null, deployed: ago(60 * 24 * 2), version: "17.4.0", source: "package", health: "healthy", user: "ci-runner" },
    { id: "s13", env: "e4", name: "node-exporter", kind: "daemon", image: "systemd: node_exporter.service", replicas: [1, 1], nodes: ["n6"], status: "running", cpu: 1, mem: 24, domain: null, port: "9100", deployed: ago(60 * 24 * 30), version: "1.8.2", source: "package", health: "healthy", user: "node_exporter" },
    { id: "s14", env: "e5", name: "erp-sync", kind: "winsvc", image: "Windows service: ErpSync", replicas: [1, 1], nodes: ["n5"], status: "running", cpu: 12, mem: 410, domain: null, port: null, deployed: ago(60 * 5), version: "3.1.0", source: "artifact", health: "healthy", user: "NT SERVICE\\ErpSync" },
    { id: "s15", env: "e5", name: "invoice-api", kind: "winsvc", image: "Windows service: InvoiceApi (IIS)", replicas: [1, 1], nodes: ["n5"], status: "failed", cpu: 0, mem: 0, domain: "invoices.example.com", port: "443", deployed: ago(25), version: "1.9.4", source: "artifact", health: "unhealthy" },
    { id: "s16", env: "e6", name: "erp-sync", kind: "winsvc", image: "Windows service: ErpSync", replicas: [1, 1], nodes: ["n5"], status: "running", cpu: 4, mem: 220, domain: null, port: null, deployed: ago(60 * 3), version: "3.2.0-beta", source: "artifact", health: "healthy" },
    { id: "s17", env: "e7", name: "clickhouse", kind: "container", image: "clickhouse/clickhouse-server:24.8", replicas: [1, 1], nodes: ["n4"], status: "running", cpu: 35, mem: 6200, domain: null, port: "8123", deployed: ago(60 * 24 * 6), version: "24.8", source: "template", health: "healthy" },
    { id: "s18", env: "e7", name: "ingest", kind: "stack", image: "compose: vector + kafka", replicas: [2, 2], nodes: ["n1", "n4"], status: "running", cpu: 18, mem: 1300, domain: "ingest.example.com", port: "8686", deployed: ago(60 * 24), version: "rev 3", source: "compose", health: "healthy" },
    { id: "s19", env: "e5", name: "erp-db", kind: "winsvc", image: "Windows service: MSSQLSERVER (SQL Server 2022 Standard)", replicas: [1, 1], nodes: ["n5"], status: "running", cpu: 18, mem: 5400, domain: null, port: "1433", deployed: ago(60 * 24 * 30), version: "16.0", source: "package", health: "healthy", user: "NT SERVICE\\MSSQLSERVER" },
    { id: "s20", env: "e4", name: "wiki-db", kind: "container", image: "mariadb:11.4", replicas: [1, 1], nodes: ["n6"], status: "running", cpu: 3, mem: 420, domain: null, port: "3306", deployed: ago(60 * 24 * 12), version: "11.4", source: "template", health: "healthy" },
  ];

  const deployments = [
    { id: "d-1042", svc: "s7", status: "running", trigger: "git push", ref: "main@8f3c1a2", by: "ci", at: ago(1), dur: null, msg: "feat: new checkout flow" },
    { id: "d-1041", svc: "s15", status: "failed", trigger: "manual", ref: "1.9.4", by: "amira", at: ago(25), dur: 84, msg: "Service did not reach Running within 60s" },
    { id: "d-1040", svc: "s1", status: "success", trigger: "webhook", ref: "2.14.0", by: "ci", at: ago(42), dur: 96, msg: "Rolling update 3/3" },
    { id: "d-1039", svc: "s2", status: "success", trigger: "git push", ref: "main@41aa9e0", by: "ci", at: ago(180), dur: 142, msg: "fix: cart totals rounding" },
    { id: "d-1038", svc: "s3", status: "success", trigger: "git push", ref: "main@41aa9e0", by: "ci", at: ago(180), dur: 88, msg: "fix: cart totals rounding" },
    { id: "d-1037", svc: "s8", status: "success", trigger: "manual", ref: "5.3.0-rc2", by: "jonas", at: ago(300), dur: 51, msg: "Release candidate 2" },
    { id: "d-1036", svc: "s14", status: "success", trigger: "manual", ref: "3.1.0", by: "amira", at: ago(300), dur: 33, msg: "Upgrade ErpSync" },
    { id: "d-1035", svc: "s1", status: "rolled_back", trigger: "webhook", ref: "2.13.9", by: "ci", at: ago(60 * 20), dur: 210, msg: "Health check failed on 2/3, rolled back" },
    { id: "d-1034", svc: "s6", status: "success", trigger: "manual", ref: "rev 7", by: "abdullah", at: ago(60 * 30), dur: 64, msg: "Add promtail scrape config" },
  ];

  const jobs = [
    { id: "j-9921", kind: "service.deploy", target: "storefront/staging/web", status: "running", step: "3/5 pull image", by: "ci", at: ago(1), dur: null },
    { id: "j-9920", kind: "service.deploy", target: "erp-bridge/production/invoice-api", status: "failed", step: "4/5 wait healthy", by: "amira", at: ago(25), dur: 84 },
    { id: "j-9919", kind: "node.update_agent", target: "lab-d", status: "queued", step: "waiting for window", by: "system", at: ago(28), dur: null },
    { id: "j-9918", kind: "service.deploy", target: "storefront/production/web", status: "success", step: "5/5", by: "ci", at: ago(42), dur: 96 },
    { id: "j-9917", kind: "docker.image_prune", target: "lab-c", status: "success", step: "1/1", by: "system", at: ago(60), dur: 12 },
    { id: "j-9916", kind: "backup.volume", target: "pg-data", status: "success", step: "3/3", by: "schedule", at: ago(120), dur: 47 },
    { id: "j-9915", kind: "cert.renew", target: "*.example.com", status: "success", step: "2/2", by: "system", at: ago(240), dur: 18 },
    { id: "j-9914", kind: "swarm.join", target: "lab-d → prod-eu", status: "success", step: "4/4", by: "abdullah", at: ago(60 * 72), dur: 22 },
  ];

  const alerts = [
    { id: "a1", sev: "critical", title: "invoice-api failed to start", target: "erp-bridge/production/invoice-api", at: ago(24), state: "open", rule: "service.state != running" },
    { id: "a2", sev: "warning", title: "lab-d CPU above 90% for 10m", target: "node lab-d", at: ago(12), state: "open", rule: "node.cpu > 90% for 10m" },
    { id: "a3", sev: "warning", title: "worker running 1 of 2 replicas", target: "storefront/production/worker", at: ago(170), state: "open", rule: "replicas < desired" },
    { id: "a4", sev: "warning", title: "Disk 81% on lab-c", target: "node lab-c", at: ago(60 * 6), state: "acknowledged", rule: "node.disk > 80%" },
    { id: "a5", sev: "info", title: "lab-g offline", target: "node lab-g", at: ago(60 * 26), state: "open", rule: "node.heartbeat missing 5m" },
    { id: "a6", sev: "critical", title: "Certificate expired", target: "legacy.example.com", at: ago(60 * 24 * 3), state: "resolved", rule: "cert.days_left < 0" },
  ];

  const audit = [
    { at: ago(1), who: "ci", act: "service.deploy", target: "storefront/staging/web", res: "allowed", ip: "192.0.2.50" },
    { at: ago(25), who: "amira", act: "service.deploy", target: "erp-bridge/production/invoice-api", res: "allowed", ip: "198.51.100.7" },
    { at: ago(31), who: "jonas", act: "environment.delete", target: "storefront/production", res: "denied", ip: "198.51.100.9" },
    { at: ago(44), who: "abdullah", act: "secret.read", target: "storefront/production/DATABASE_URL", res: "allowed", ip: "198.51.100.4" },
    { at: ago(90), who: "amira", act: "node.terminal", target: "lab-e", res: "allowed", ip: "198.51.100.7" },
    { at: ago(130), who: "system", act: "cert.renew", target: "*.example.com", res: "allowed", ip: "-" },
    { at: ago(200), who: "jonas", act: "member.invite", target: "lee@example.com", res: "allowed", ip: "198.51.100.9" },
    { at: ago(400), who: "unknown", act: "session.login", target: "admin", res: "denied", ip: "203.0.113.66" },
  ];

  const images = [
    { node: "n1", repo: "ghcr.io/acme/storefront-web", tag: "2.14.0", size: 182, used: true, created: ago(60 * 2) },
    { node: "n1", repo: "ghcr.io/acme/storefront-web", tag: "2.13.9", size: 181, used: false, created: ago(60 * 24) },
    { node: "n1", repo: "ghcr.io/acme/storefront-api", tag: "5.2.1", size: 244, used: true, created: ago(60 * 4) },
    { node: "n2", repo: "redis", tag: "7.4-alpine", size: 41, used: true, created: ago(60 * 24 * 40) },
    { node: "n3", repo: "postgres", tag: "16.4", size: 432, used: true, created: ago(60 * 24 * 60) },
    { node: "n4", repo: "clickhouse/clickhouse-server", tag: "24.8", size: 712, used: true, created: ago(60 * 24 * 30) },
    { node: "n4", repo: "<none>", tag: "<none>", size: 233, used: false, created: ago(60 * 24 * 8) },
    { node: "n6", repo: "ghcr.io/requarks/wiki", tag: "2.5", size: 512, used: true, created: ago(60 * 24 * 90) },
  ];

  const volumes = [
    { name: "pg-data", node: "n3", driver: "local", size: "18.2 GB", svc: "s4", backup: "daily 02:00" },
    { name: "redis-data", node: "n2", driver: "local", size: "320 MB", svc: "s5", backup: "none" },
    { name: "grafana-data", node: "n1", driver: "local", size: "1.1 GB", svc: "s6", backup: "weekly" },
    { name: "ch-data", node: "n4", driver: "local", size: "212 GB", svc: "s17", backup: "daily 03:00" },
    { name: "wiki-uploads", node: "n6", driver: "local", size: "4.6 GB", svc: "s11", backup: "daily 01:00" },
    { name: "old-cache", node: "n4", driver: "local", size: "9.8 GB", svc: null, backup: "none" },
  ];

  const networks = [
    { name: "forge-overlay-p-shop-e1", driver: "overlay", scope: "swarm", subnet: "10.20.1.0/24", attached: 6 },
    { name: "forge-overlay-p-shop-e2", driver: "overlay", scope: "swarm", subnet: "10.20.2.0/24", attached: 3 },
    { name: "forge-overlay-p-data-e7", driver: "overlay", scope: "swarm", subnet: "10.20.7.0/24", attached: 2 },
    { name: "forge-bridge-e4", driver: "bridge", scope: "local", subnet: "172.20.0.0/16", attached: 1 },
    { name: "ingress", driver: "overlay", scope: "swarm", subnet: "10.0.0.0/24", attached: 9 },
  ];

  const domains = [
    { host: "shop.example.com", svc: "s1", tls: "valid", days: 61, proxy: "caddy", dns: "ok" },
    { host: "api.example.com", svc: "s2", tls: "valid", days: 61, proxy: "caddy", dns: "ok" },
    { host: "grafana.example.com", svc: "s6", tls: "valid", days: 61, proxy: "caddy", dns: "ok" },
    { host: "staging.shop.example.com", svc: "s7", tls: "valid", days: 44, proxy: "caddy", dns: "ok" },
    { host: "staging-api.example.com", svc: "s8", tls: "valid", days: 44, proxy: "caddy", dns: "ok" },
    { host: "pr-412.preview.example.com", svc: "s10", tls: "pending", days: null, proxy: "caddy", dns: "ok" },
    { host: "wiki.example.com", svc: "s11", tls: "valid", days: 12, proxy: "caddy", dns: "ok" },
    { host: "invoices.example.com", svc: "s15", tls: "valid", days: 77, proxy: "iis", dns: "mismatch" },
    { host: "ingest.example.com", svc: "s18", tls: "valid", days: 30, proxy: "caddy", dns: "ok" },
  ];

  const templates = [
    { id: "t-pg", name: "PostgreSQL", cat: "Database", kinds: ["container"], desc: "Relational database with daily volume backups.", installs: 41, color: "#336791" },
    { id: "t-redis", name: "Redis", cat: "Database", kinds: ["container"], desc: "In-memory cache and queue.", installs: 33, color: "#c6302b" },
    { id: "t-mysql", name: "MariaDB", cat: "Database", kinds: ["container"], desc: "MySQL-compatible database.", installs: 12, color: "#c0765a" },
    { id: "t-ch", name: "ClickHouse", cat: "Database", kinds: ["container"], desc: "Column store for analytics.", installs: 5, color: "#e0a500" },
    { id: "t-graf", name: "Grafana + Loki", cat: "Monitoring", kinds: ["stack"], desc: "Dashboards and log search as a compose stack.", installs: 18, color: "#f46800" },
    { id: "t-uk", name: "Uptime monitor", cat: "Monitoring", kinds: ["container"], desc: "Status page and HTTP checks.", installs: 22, color: "#5cdd8b" },
    { id: "t-ne", name: "node_exporter", cat: "Monitoring", kinds: ["daemon"], desc: "Host metrics as a systemd daemon.", installs: 27, color: "#e6522c" },
    { id: "t-wiki", name: "Wiki.js", cat: "Apps", kinds: ["container"], desc: "Team wiki with Markdown editing.", installs: 9, color: "#1976d2" },
    { id: "t-gitea", name: "Gitea", cat: "Developer", kinds: ["container", "daemon"], desc: "Lightweight self-hosted Git.", installs: 14, color: "#609926" },
    { id: "t-runner", name: "CI runner", cat: "Developer", kinds: ["daemon"], desc: "Build runner as a systemd daemon with its own user.", installs: 8, color: "#fc6d26" },
    { id: "t-minio", name: "Object storage (S3)", cat: "Storage", kinds: ["container"], desc: "S3-compatible buckets for services.", installs: 11, color: "#c72c48" },
    { id: "t-iis", name: "IIS site", cat: "Windows", kinds: ["winsvc"], desc: "Host a .NET site under IIS on a Windows node.", installs: 6, color: "#0078d4" },
    { id: "t-winsvc", name: "Windows service (.exe)", cat: "Windows", kinds: ["winsvc"], desc: "Register any executable as a Windows service.", installs: 10, color: "#3f55c6" },
    { id: "t-n8n", name: "Workflow automation", cat: "Apps", kinds: ["container"], desc: "Node-based automation tool.", installs: 7, color: "#ea4b71" },
  ];

  const members = [
    { name: "Abdullah", user: "abdullah", email: "abdullah@orbyntech.com", role: "Owner", scope: "Organization", mfa: true, last: ago(20) },
    { name: "Amira Haddad", user: "amira", email: "amira@example.com", role: "Operator", scope: "ERP Bridge, Internal Tools", mfa: true, last: ago(25) },
    { name: "Jonas Berg", user: "jonas", email: "jonas@example.com", role: "Developer", scope: "Storefront (staging)", mfa: false, last: ago(31) },
    { name: "Lee Chen", user: "lee", email: "lee@example.com", role: "Viewer", scope: "Data Platform", mfa: false, last: null, invited: true },
    { name: "CI pipeline", user: "ci", email: "token", role: "Deployer", scope: "Storefront", mfa: null, last: ago(1), token: true },
  ];

  const secrets = [
    { key: "DATABASE_URL", scope: "storefront / production", used: 3, updated: ago(60 * 24 * 12), by: "abdullah" },
    { key: "STRIPE_SECRET", scope: "storefront / production", used: 1, updated: ago(60 * 24 * 40), by: "abdullah" },
    { key: "REDIS_URL", scope: "storefront", used: 4, updated: ago(60 * 24 * 60), by: "jonas" },
    { key: "ERP_CONN", scope: "erp-bridge / production", used: 2, updated: ago(60 * 24 * 7), by: "amira" },
    { key: "GHCR_TOKEN", scope: "registry: ghcr.io", used: 9, updated: ago(60 * 24 * 3), by: "abdullah" },
  ];

  const registries = [
    { host: "ghcr.io", user: "acme-bot", used: 9, status: "ok" },
    { host: "docker.io", user: "anonymous", used: 6, status: "ok" },
    { host: "registry.example.com", user: "forge", used: 0, status: "auth failed" },
  ];

  /* Node groups: containers are placed on a group; daemons and Windows services on a node. */
  const groups = [
    { id: "g-app", cluster: "c-prod", name: "app", purpose: "Web and API containers", color: "#1f6fc4", labels: ["role=app"] },
    { id: "g-data", cluster: "c-prod", name: "data", purpose: "Databases and stateful services, local SSD", color: "#c05a14", labels: ["role=data", "ssd"] },
    { id: "g-edge", cluster: "c-prod", name: "edge", purpose: "Ingress and proxies, public IPs", color: "#0f8a8a", labels: ["role=edge"] },
    { id: "g-win", cluster: "c-edge", name: "windows", purpose: "Windows services and IIS", color: "#3f55c6", labels: ["os=windows"] },
    { id: "g-lin", cluster: "c-edge", name: "linux", purpose: "Daemons and single-host Docker", color: "#0f8a8a", labels: ["os=linux"] },
    { id: "g-lab", cluster: "c-lab", name: "default", purpose: "Everything in the lab", color: "#7048c8", labels: [] },
  ];
  nodes.push(
    { id: "n8", name: "lab-h", cluster: "c-prod", os: "Ubuntu 24.04", osk: "linux", ip: "192.0.2.15", role: "worker", status: "online", cpu: 29, mem: 44, disk: 31, cores: 8, ram: 32, agent: "0.9.4", docker: "27.3.1", uptime: "41d", labels: ["zone=a"] },
    { id: "n9", name: "lab-i", cluster: "c-prod", os: "Ubuntu 24.04", osk: "linux", ip: "192.0.2.16", role: "worker", status: "online", cpu: 46, mem: 58, disk: 40, cores: 8, ram: 32, agent: "0.9.4", docker: "27.3.1", uptime: "41d", labels: ["zone=b"] },
    { id: "n10", name: "lab-j", cluster: "c-prod", os: "Debian 12", osk: "linux", ip: "192.0.2.17", role: "worker", status: "online", cpu: 12, mem: 21, disk: 18, cores: 2, ram: 4, agent: "0.9.4", docker: "27.3.1", uptime: "9d", labels: ["public"] },
    { id: "n11", name: "lab-k", cluster: "c-edge", os: "Windows Server 2025", osk: "windows", ip: "192.0.2.23", role: "node", status: "online", cpu: 22, mem: 51, disk: 46, cores: 4, ram: 16, agent: "0.9.4", docker: null, uptime: "6d", labels: ["iis"] },
  );
  const G = { n1: "g-app", n2: "g-app", n8: "g-app", n9: "g-app", n3: "g-data", n4: "g-data", n10: "g-edge", n5: "g-win", n11: "g-win", n6: "g-lin", n7: "g-lab" };
  nodes.forEach((n) => (n.group = G[n.id]));
  const SG = { s1: "g-app", s2: "g-app", s3: "g-app", s4: "g-data", s5: "g-data", s6: "g-app", s7: "g-app", s8: "g-app", s9: "g-data", s10: "g-lab", s11: "g-lin", s17: "g-data", s18: "g-data" };
  services.forEach((s) => (s.group = SG[s.id] || null));
  services.find((s) => s.id === "s1").nodes = ["n1", "n2", "n8"];
  services.find((s) => s.id === "s2").nodes = ["n1", "n2", "n8", "n9"];
  services.find((s) => s.id === "s3").nodes = ["n9"];

  /* Host networks the agents report, and the interfaces each node has on them. */
  const hostnets = [
    { id: "lan-eu", name: "lan-eu", kind: "LAN", cidr: "192.0.2.0/24", desc: "Primary datacenter LAN", color: "#1f6fc4" },
    { id: "mesh", name: "forge-mesh", kind: "WireGuard mesh", cidr: "10.99.0.0/16", desc: "Encrypted node-to-node mesh run by Forge", color: "#7048c8" },
    { id: "db-net", name: "db-backplane", kind: "Private VLAN", cidr: "198.51.100.0/25", desc: "Storage and replication traffic", color: "#c05a14" },
    { id: "public", name: "public", kind: "Public", cidr: "203.0.113.0/28", desc: "Internet-facing addresses", color: "#0f8a8a" },
    { id: "office", name: "office-lan", kind: "LAN", cidr: "192.0.2.128/25", desc: "On-prem office network", color: "#3f55c6" },
  ];
  const IF = {
    n1: [["eth0", "lan-eu", "192.0.2.11"], ["wg0", "mesh", "10.99.0.11"]],
    n2: [["eth0", "lan-eu", "192.0.2.12"], ["wg0", "mesh", "10.99.0.12"]],
    n8: [["eth0", "lan-eu", "192.0.2.15"], ["wg0", "mesh", "10.99.0.15"]],
    n9: [["eth0", "lan-eu", "192.0.2.16"], ["wg0", "mesh", "10.99.0.16"]],
    n3: [["eth0", "lan-eu", "192.0.2.13"], ["eth1", "db-net", "198.51.100.13"], ["wg0", "mesh", "10.99.0.13"]],
    n4: [["eth0", "lan-eu", "192.0.2.14"], ["eth1", "db-net", "198.51.100.14"], ["wg0", "mesh", "10.99.0.14"]],
    n10: [["eth0", "lan-eu", "192.0.2.17"], ["eth1", "public", "203.0.113.5"], ["wg0", "mesh", "10.99.0.17"]],
    n5: [["Ethernet0", "office", "192.0.2.141"], ["forge-wg", "mesh", "10.99.1.21"]],
    n11: [["Ethernet0", "office", "192.0.2.143"], ["forge-wg", "mesh", "10.99.1.23"]],
    n6: [["ens18", "office", "192.0.2.142"], ["wg0", "mesh", "10.99.1.22"]],
    n7: [["eth0", "office", "192.0.2.150"]],
  };
  nodes.forEach((n) => (n.ifaces = (IF[n.id] || []).map(([dev, net, ip]) => ({ dev, net, ip, mtu: dev.startsWith("wg") || dev.includes("wg") ? 1420 : 1500, speed: dev.startsWith("wg") || dev.includes("wg") ? "—" : "10 Gb/s" }))));

  /* Probe result between two nodes on one network. Deterministic so screens are stable. */
  const probe = (a, b, net) => {
    const A = nodes.find((n) => n.id === a), B = nodes.find((n) => n.id === b);
    if (A.status === "offline" || B.status === "offline") return { ok: false, why: "node offline" };
    if (net === "mesh" && ((a === "n4" && b === "n5") || (a === "n5" && b === "n4"))) return { ok: false, why: "UDP 51820 blocked" };
    const h = (a + b + net).split("").reduce((x, c) => x + c.charCodeAt(0), 0);
    return { ok: true, ms: net === "mesh" ? ((h % 30) / 10 + 0.6).toFixed(1) : ((h % 8) / 10 + 0.2).toFixed(1), loss: h % 17 === 0 ? 2 : 0 };
  };

  /* Docker networks per node (bridge/host always exist; overlays on Swarm members). */
  const dnets = [];
  nodes.filter((n) => n.docker).forEach((n) => {
    dnets.push({ node: n.id, name: "bridge", driver: "bridge", scope: "local", subnet: "172.17.0.0/16", attached: 0 });
    dnets.push({ node: n.id, name: "host", driver: "host", scope: "local", subnet: "—", attached: 0 });
    if (n.cluster === "c-prod") {
      dnets.push({ node: n.id, name: "ingress", driver: "overlay", scope: "swarm", subnet: "10.0.0.0/24", attached: 2 });
      dnets.push({ node: n.id, name: "docker_gwbridge", driver: "bridge", scope: "local", subnet: "172.18.0.0/16", attached: 2 });
      if (["g-app", "g-data"].includes(n.group)) dnets.push({ node: n.id, name: "forge-overlay-p-shop-e1", driver: "overlay", scope: "swarm", subnet: "10.20.1.0/24", attached: services.filter((s) => s.env === "e1" && s.nodes.includes(n.id)).length });
      if (n.group === "g-data") dnets.push({ node: n.id, name: "forge-overlay-p-data-e7", driver: "overlay", scope: "swarm", subnet: "10.20.7.0/24", attached: 1 });
    } else {
      dnets.push({ node: n.id, name: "forge-bridge-e4", driver: "bridge", scope: "local", subnet: "172.20.0.0/16", attached: 1 });
    }
  });

  /* WorkPilot: a full project on a NATIVE cluster, scheduled by Forge (replicas, groups, spread) without Swarm. */
  clusters.push({ id: "c-wp", name: "workpilot-native", mode: "native", desc: "Native cluster; Forge schedules replicas across node groups", region: "eu-central", created: ago(60 * 24 * 20) });
  groups.push(
    { id: "g-wapp", cluster: "c-wp", name: "app", purpose: "API, UI and workers", color: "#1f6fc4", labels: ["role=app"] },
    { id: "g-wdata", cluster: "c-wp", name: "data", purpose: "PostgreSQL, Redis and RustFS object storage", color: "#c05a14", labels: ["role=data", "ssd"] },
  );
  const wpNodes = [
    { id: "n12", name: "lab-l", group: "g-wapp", ip: "192.0.2.41", cpu: 34, mem: 52, disk: 28 },
    { id: "n13", name: "lab-m", group: "g-wapp", ip: "192.0.2.42", cpu: 41, mem: 57, disk: 31 },
    { id: "n14", name: "lab-n", group: "g-wdata", ip: "192.0.2.43", cpu: 27, mem: 66, disk: 54 },
    { id: "n15", name: "lab-o", group: "g-wdata", ip: "192.0.2.44", cpu: 9, mem: 31, disk: 22 },
  ];
  wpNodes.forEach((w, i) => nodes.push({ ...w, cluster: "c-wp", os: "Ubuntu 24.04", osk: "linux", role: "node", status: "online", cores: 8, ram: 32, agent: "0.9.4", docker: "27.3.1", uptime: "20d", labels: w.group === "g-wdata" ? ["ssd"] : [], ifaces: [{ dev: "eth0", net: "lan-eu", ip: w.ip, mtu: 1500, speed: "10 Gb/s" }, { dev: "wg0", net: "mesh", ip: `10.99.2.${41 + i}`, mtu: 1420, speed: "—" }, ...(w.group === "g-wdata" ? [{ dev: "eth1", net: "db-net", ip: `198.51.100.${41 + i}`, mtu: 9000, speed: "25 Gb/s" }] : [])] }));
  projects.push({ id: "p-wp", name: "WorkPilot", desc: "Work management app: API, UI, workers, Redis, RustFS and PostgreSQL", color: "#16865f", owner: "Team WorkPilot" });
  envs.push({ id: "e8", project: "p-wp", name: "production", cluster: "c-wp", protected: true }, { id: "e9", project: "p-wp", name: "staging", cluster: "c-wp", protected: false });
  const wp = (id, env, name, kind, image, group, nodesOn, rep, extra = {}) => services.push({ id, env, name, kind, image, group, nodes: nodesOn, replicas: rep, status: "running", cpu: 10, mem: 300, domain: null, port: null, deployed: ago(60 * 7), version: image.split(":")[1] || "1.0", source: "registry", health: "healthy", ...extra });
  wp("w1", "e8", "api", "container", "ghcr.io/workpilot/api:3.4.2", "g-wapp", ["n12", "n13"], [2, 2], { cpu: 28, mem: 820, domain: "api.workpilot.example.com", port: "8080", source: "git" });
  wp("w2", "e8", "ui", "container", "ghcr.io/workpilot/ui:3.4.2", "g-wapp", ["n12", "n13"], [2, 2], { cpu: 6, mem: 160, domain: "app.workpilot.example.com", port: "3000", source: "git" });
  wp("w3", "e8", "worker", "container", "ghcr.io/workpilot/api:3.4.2", "g-wapp", ["n12", "n13", "n12"], [3, 3], { cpu: 44, mem: 1240, source: "git" });
  wp("w4", "e8", "scheduler", "container", "ghcr.io/workpilot/api:3.4.2", "g-wapp", ["n13"], [1, 1], { cpu: 3, mem: 140, source: "git" });
  wp("w5", "e8", "redis", "container", "redis:7.4-alpine", "g-wdata", ["n14"], [1, 1], { cpu: 4, mem: 210, port: "6379", source: "template" });
  wp("w6", "e8", "rustfs", "container", "rustfs/rustfs:1.0.0-alpha", "g-wdata", ["n15"], [1, 1], { cpu: 5, mem: 380, port: "9000", source: "template", volume: "rustfs-data" });
  wp("w7", "e8", "postgres", "container", "postgres:17.2", "g-wdata", ["n14"], [1, 1], { cpu: 18, mem: 2400, port: "5432", source: "template", volume: "wp-pg-data" });
  wp("w8", "e8", "migrations", "container", "ghcr.io/workpilot/api:3.4.2", "g-wapp", ["n12"], [0, 0], { status: "stopped", cpu: 0, mem: 0, health: "none", source: "git", oneshot: true });
  wp("w9", "e9", "api", "container", "ghcr.io/workpilot/api:3.5.0-rc1", "g-wapp", ["n13"], [1, 1], { cpu: 9, mem: 300, domain: "api.staging.workpilot.example.com", port: "8080", source: "git" });
  wp("w10", "e9", "ui", "container", "ghcr.io/workpilot/ui:3.5.0-rc1", "g-wapp", ["n13"], [1, 1], { cpu: 2, mem: 90, domain: "staging.workpilot.example.com", port: "3000", source: "git" });
  wp("w11", "e9", "worker", "container", "ghcr.io/workpilot/api:3.5.0-rc1", "g-wapp", ["n12"], [1, 1], { cpu: 7, mem: 260, source: "git" });
  wp("w12", "e9", "redis", "container", "redis:7.4-alpine", "g-wdata", ["n15"], [1, 1], { cpu: 1, mem: 40, port: "6379", source: "template" });
  wp("w13", "e9", "postgres", "daemon", "native: postgresql-17 (apt)", null, ["n15"], [1, 1], { cpu: 6, mem: 610, port: "5432", source: "package", user: "postgres" });
  volumes.push({ name: "wp-pg-data", node: "n14", driver: "local", size: "36 GB", svc: "w7", backup: "hourly WAL + daily" }, { name: "rustfs-data", node: "n15", driver: "local", size: "120 GB", svc: "w6", backup: "daily 04:00" });
  domains.push({ host: "app.workpilot.example.com", svc: "w2", tls: "valid", days: 70, proxy: "caddy", dns: "ok" }, { host: "api.workpilot.example.com", svc: "w1", tls: "valid", days: 70, proxy: "caddy", dns: "ok" }, { host: "staging.workpilot.example.com", svc: "w10", tls: "valid", days: 52, proxy: "caddy", dns: "ok" });
  wpNodes.forEach((w) => {
    dnets.push({ node: w.id, name: "bridge", driver: "bridge", scope: "local", subnet: "172.17.0.0/16", attached: 0 });
    dnets.push({ node: w.id, name: "forge-net-p-wp-e8", driver: "bridge + mesh routes", scope: "forge", subnet: "10.30.8.0/24", attached: services.filter((s) => s.env === "e8" && s.nodes.includes(w.id)).length });
    dnets.push({ node: w.id, name: "forge-net-p-wp-e9", driver: "bridge + mesh routes", scope: "forge", subnet: "10.30.9.0/24", attached: services.filter((s) => s.env === "e9" && s.nodes.includes(w.id)).length });
  });

  /* Placement and update policy for every service. Native clusters are scheduled by Forge, Swarm by Docker. */
  services.forEach((s) => {
    const byGroup = s.kind === "container" || s.kind === "stack";
    s.placement = byGroup
      ? { target: "group", group: s.group, replicas: s.replicas[1], spread: s.replicas[1] > 1 ? "node" : "none", maxPerNode: s.name === "worker" ? 2 : 1, constraints: s.group === "g-data" || s.group === "g-wdata" ? ["node.labels.ssd == true"] : [], update: { parallel: 1, order: "start-first", delay: "10s", failure: "rollback" } }
      : { target: "node", nodes: s.nodes, replicas: 1, spread: "none", maxPerNode: 1, constraints: [], update: { parallel: 1, order: "stop-first", delay: "0s", failure: "pause" } };
  });

  /* More history so lists have pages. */
  const kinds = ["service.deploy", "service.restart", "docker.image_prune", "backup.volume", "node.update_agent", "cert.renew", "service.scale"];
  const tg = ["storefront/production/api", "storefront/staging/web", "lab-c", "pg-data", "lab-a", "*.example.com", "data/production/ingest"];
  for (let i = 0; i < 46; i++) jobs.push({ id: `j-${9913 - i}`, kind: kinds[i % 7], target: tg[(i * 3) % 7], status: i % 11 === 4 ? "failed" : "success", step: "done", by: ["ci", "system", "abdullah", "amira", "schedule"][i % 5], at: ago(300 + i * 97), dur: 8 + ((i * 13) % 140) });
  const acts = ["service.deploy", "secret.read", "node.terminal", "session.login", "service.update", "member.update", "environment.update"];
  for (let i = 0; i < 52; i++) audit.push({ at: ago(500 + i * 61), who: ["abdullah", "amira", "jonas", "ci", "system"][i % 5], act: acts[i % 7], target: tg[(i * 5) % 7], res: i % 13 === 6 ? "denied" : "allowed", ip: i % 5 === 3 ? "-" : `198.51.100.${(i % 9) + 2}` });

  return { groups, hostnets, probe, dnets, clusters, nodes, projects, envs, services, deployments, jobs, alerts, audit, images, volumes, networks, domains, templates, members, secrets, registries };
})();
