# Node

**Mockup:** [node.html](node.html) · **Route:** `/nodes/:id` · **Sidebar:** Nodes

Shared building blocks are described in [_components.md](_components.md). Mock data lives in `assets/data.js`; the renderer is `pages.node` in `assets/pages.js`.

## Purpose

One machine: health, networks, what runs on it, and tools.

## Layout

- Header: OS icon, name, status, OS, IP, cluster + mode, group, uptime; actions Drain, Reboot.
- Tabs: Overview · Networks · Services · Docker (when installed) · System/Windows services (adopt unmanaged) · Task manager · Files (Monaco editor for a selected file) · Settings (group, schedulable, prune, remove).

## Terminal button (header)

The node has no Terminal tab. A **Terminal ▾** button in the page header (disabled when the node is offline) opens an account picker:

- **Linux:**
  - `forge` (the agent account, no sudo);
  - `root` (through the privileged helper; needs the approval role);
  - local users such as `deploy` (with a key from Secrets);
  - each native service's own account (`forge-<service>`).
- **Windows:** `Administrator`, `forge`, and the per-service accounts, all on PowerShell 7.

Choosing an account opens an SSH (or WinRM) session in the bottom dock: the title is `<user>@<node>`, the target is the node and its IP, and the prompt matches the account (`#` for root). See [_components.md](_components.md#bottom-dock-console).

## Task manager tab

Live view of what runs on the node, read by the agent from `/proc` (Linux) or the Win32 process API (Windows).

- **Header bar:** a live badge and a refresh interval (1 s, 2 s, 5 s, Paused). Values update in place, so search, filters, sort and paging keep their state. Refresh stops when the tab is left, and offline nodes show the last snapshot with actions disabled.
- **Summary strip:** CPU (with load average), memory, disk I/O, network (each with a live sparkline), and process and thread counts with uptime.
- **Processes** (paginated table, nested by owner):
  - Groups: *Forge & system (protected)*, one per Forge service (with its environment), and *System*. Each group header shows total CPU and memory.
  - Within a group, child processes are indented under their parent. Each row shows the full command line under the name.
  - Columns: Name, PID, CPU, Memory, User, State; Disk, Threads and Nice/Priority are hidden by default (View menu).
  - Filters: search (name, PID, user, command); a quick filter by state (running, sleeping, idle, disk wait, stopped, zombie; on Windows: running, suspended, not responding); facets for User, Owner and Service.
  - Row actions: Suspend/Resume and End process (with a confirmation). Protected processes (PID 1, sshd, forge-agent, System, services.exe) show "protected" instead.
- **Process drawer** (opens on row click): process facts (PID, parent, user, state, start time, threads, owner, command, cgroup), resources (CPU, RSS and virtual memory, disk I/O, open files against the limit), and the following sections:
  - **Priority:** nice value (−20…19) and I/O class on Linux, or the priority class on Windows; CPU affinity per core; Apply.
  - **Child processes**, open sockets, and environment variables (secret values are shown as "secret · hidden" and never sent to the browser).
  - **Send a signal** (Linux only, not for protected processes): SIGTERM, SIGKILL, SIGHUP, SIGINT, SIGQUIT, SIGUSR1/2, SIGSTOP and SIGCONT, optionally to child processes.
  - **Diagnostics:** a core dump (gcore) or dump file, a 10 s stack sample, and a terminal on the node.
  - **Footer:** Suspend/Resume, End tree (when there are children) and End process (SIGTERM, then SIGKILL after 10 s, or TerminateProcess on Windows).

  For a Forge-managed process, the drawer notes that Forge restarts it per the service's restart policy.
- **Performance:**
  - CPU chart (60 s) with a per-core grid.
  - Disk table: device, mount, used, read/write rate, busy.
  - Memory chart with a breakdown bar (in use, cache, buffers, free) and swap or page file.
  - Network chart with the rates for each interface.
  - Pressure stall information (CPU, memory, I/O) on Linux.
- **Ports:** listening sockets (protocol, port, bind address, process and PID, owning service, connection count, firewall status). Quick filter TCP/UDP; facet by bind scope (loopback, all interfaces, one interface).
- **Sessions:** interactive sessions (Forge terminal, SSH or RDP, SFTP gateway), with user, source, sign-in time and idle time. Each has Sign out, with a confirmation.
- **Startup:** items that start at boot. Linux: systemd units and crontab `@reboot` entries. Windows: services, Run keys and scheduled tasks. Each shows its type, when it runs, boot impact and an enable switch (the Forge agent is always required).
- **Rules:**
  - Every action is authorized on the node (agent and helper) and audited, not only checked in the UI.
  - Raising priority (negative nice) goes through the privileged helper.
  - Commands are built from typed values (PID and signal enum), never strings.

## Data

- Interfaces (device, network, address, MTU, speed), probe results to peers per network, Docker networks, units/services, files.

## Interactions

- Networks: interfaces table; connectivity to every other node nested by node group (peer, via network, address, status, latency); Docker networks table.

## States

- No Docker: Docker tab hidden and the Networks tab says so.

## Responsive

- Follows the shell rules: off-canvas sidebar, bottom nav and full-width drawers at 760px and below.
- Tables adapt to their own width (container queries) and become cards on phones.
- Verified with `?selftest=1` at 390px (in a 390×844 iframe) and at 1280px: no JS errors, no sideways scroll.

## Acceptance

- [ ] Terminal ▾ lists the node's accounts; picking one opens a docked SSH/WinRM session as that user; there is no Terminal tab.

- [ ] Task manager: values refresh at the chosen interval without resetting filters; protected processes can't be ended; the process drawer offers signal, priority, affinity, dump and End tree; Performance, Ports, Sessions and Startup render on Linux and Windows nodes; no sideways scroll at 390px.

- [ ] Cross-connectivity shows every network the node shares with each peer.
- [ ] Every mutation is authorized server-side and audited; the UI only hides what the user cannot do.
