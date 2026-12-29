---
title: Navigate the console
description: Find pages in the sidebar, work with tables and drawers, use the account menu, and jump to any node, service, project or cluster with the command palette.
sidebar:
  order: 1
---

This guide shows how to move around the web console: the sidebar, the top
bar and account menu, the shared tables and drawers, the
<kbd>Ctrl</kbd>+<kbd>K</kbd> command palette, and the bottom bar on phones.

## Before you begin

- You are signed in to the console. Any role can use navigation. The sidebar
  and the command palette show only the pages your roles allow; see
  [What each role sees](#what-each-role-sees).
- A modern desktop or mobile browser.

## Steps

1. **Find a page in the sidebar.** The sidebar lists every page under short
   headings:

   | Heading | Pages |
   | --- | --- |
   | (none) | **Overview**, **Applications** |
   | **Workloads** | **Projects**, **Services**, **Templates** |
   | **Infrastructure** | **Clusters**, **Nodes**, **Networks**, **Docker**, **Terminal** |
   | **Traffic** | **Ingress**, **DNS** |
   | **Observe** | **Logs**, **Alerts**, **Jobs**, **Audit log** |
   | **Admin** | **Team & access**, **Secrets & registries**, **Approvals**, **Tunnels & SFTP**, **Updates**, **Plugins**, **Settings** |

   Some pages open from others rather than from the sidebar: **Stacks**
   from a stack's page or **New service → Compose stack**, **SFTP access**
   and **Installed packages** from tiles on **Applications**, and a
   package's details from **Templates**.

   Items show live counters from data the console already loads. A counter
   is hidden when it is zero or not loaded yet, and you only see counters
   for pages your roles allow:

   | Item | Counter |
   | --- | --- |
   | **Projects** | Number of projects |
   | **Nodes** | Online nodes out of all nodes, such as `4/5` (revoked nodes are not counted) |
   | **Alerts** | Firing alerts, in red |
   | **Jobs** | Queued and running jobs |
   | **Approvals** | Approvals waiting for you |
   | **Updates** | `1` when a new Forge release is available |

   Hover a counter for its meaning.

2. **Know where old links go.** Pages that were merged keep their old
   addresses, which open the new place:

   | Old address | Opens |
   | --- | --- |
   | `/members` | **Team & access**, **Members** tab |
   | `/access` | **Team & access**, **Access** tab |
   | `/vault` | **Secrets & registries**, **Vault** tab |
   | `/settings/registries` | **Secrets & registries**, **Registries** tab |
   | `/projects?sel=…` | The project, environment or service page |

3. **Use the top bar.** From left to right it holds the breadcrumbs of the
   current page, **Search or jump to…** (the command palette), the update
   badge, **+** (**New service**), the jobs button (a dot while jobs run;
   it opens the jobs drawer), the events button ([live events](/docs/guides/live-events/)), the bell (firing alerts, and package updates you have not seen yet) and
   the account menu.

4. **Open your account menu.** Select your name at the top right. The menu
   shows your sign-in and whether the session is MFA-verified, and links
   to **Profile**, **Security & MFA**, **API tokens**, the light or dark
   theme, **Team & access**, **Settings**, **Documentation** and
   **Sign out**. Your profile is only here, not in the sidebar.

5. **Work with a table.** Most lists (services, nodes, routes, jobs and
   others) share one table:

   - **Search.** Type in the search box, or press <kbd>/</kbd> anywhere on
     the page (outside a text field) to focus it. <kbd>Esc</kbd> clears it.
   - **Status pills.** **All** and one pill per status, each with its count.
     Click one to show only that status.
   - **Filters.** Pick values per facet, such as **Type**, **Project** or
     **Cluster**. Each choice shows as a token above the rows; **×** removes
     it.
   - **View.** Pick the **Layout** (**Nested** groups rows, for example by
     project and environment; **Flat** lists them), the **Density**
     (**Comfortable** or **Compact**) and the **Columns** to show. In
     **Flat** you can drag columns, or press <kbd>Alt</kbd>+<kbd>↑</kbd> or
     <kbd>Alt</kbd>+<kbd>↓</kbd> on one, to reorder them; **Reset order**
     undoes it.
   - **Sort and page.** Click a column header to sort. Below the table,
     pick 10, 25 or 50 rows per page and move between pages. Nested groups
     collapse and expand from their header row.

   The browser remembers each table's view.

6. **Use drawers.** Short forms and details, such as a new environment, an
   ingress route or a promote preview, open in a drawer on the right. Drag
   its left edge, or use the arrow keys on it, to resize it between 380 px
   and nearly the full window; the header button switches between 440 and
   820 px, and a double-click on the edge resets it. The browser remembers
   the width. On phones a drawer fills the screen.

7. **Pin what you use most.** Click the pin button in the header of a
   service, node or cluster page. Pinned items appear under **Pinned** at
   the top of the sidebar, with a status dot for nodes. More than six pins
   of several kinds are grouped into **Projects**, **Services**, **Nodes**
   and **Clusters**.

   To change the order, focus a pinned item and press
   <kbd>Alt</kbd>+<kbd>↑</kbd> or <kbd>Alt</kbd>+<kbd>↓</kbd>, or use
   **Move up** and **Move down** in its **⋯** menu. To unpin, hover the item
   and click **✕**, press <kbd>Delete</kbd> while it has focus, or click the
   pin button on its page again. You can pin up to 50 items. Pins are stored
   per user on the server, and items you can no longer see drop out of the
   list.

   :::note
   On a server without pin support the **Pinned** section and the pin
   buttons are hidden.
   :::

8. **Jump with the command palette.** Press <kbd>Ctrl</kbd>+<kbd>K</kbd>
   (<kbd>⌘</kbd>+<kbd>K</kbd> on macOS), or click **Search or jump to…**,
   and type. Results are grouped:

   | Group | Matches on | Opens |
   | --- | --- | --- |
   | **Recent** | Your last five choices, shown before you type | The item |
   | **Nodes** | Name, hostname, ID, local name such as `<node>.lab.local` | The node page. <kbd>Ctrl</kbd>+<kbd>Enter</kbd> opens a terminal instead |
   | **Services** | Name, ID, project, environment, node names, local service names | The service page |
   | **Projects** | Name, ID, environment names | The project page |
   | **Clusters** | Name, ID | The cluster page |
   | **Pinned** | Pinned item name | The item's page |
   | **Pages** | Sidebar page names | The page |
   | **Actions** | **Add a node**, **New terminal session**, **Install a package**, **Show recent jobs**, **Toggle dark mode** | Runs the action |

   Matching is fuzzy: prefixes rank first, then word starts, then any
   substring, then letters in order. Each group shows at most eight results.
   A dot shows status: green online or deployed, amber offline or in
   progress, red failed or revoked, grey unknown or not placed.
   Use <kbd>↑</kbd> and <kbd>↓</kbd> to choose and <kbd>Enter</kbd> to open.

9. **Use the console on a phone.** On narrow screens a bar at the bottom
   holds **Home**, **Projects**, **+** (**New service**), **Nodes** and
   **Logs**. The menu button at the top left slides the sidebar in; a back
   button next to it goes up one breadcrumb. Tables turn into cards.

![The console with the sidebar, the top bar and the command palette open, showing results grouped by kind](../../../assets/screenshots/navigate-the-console-command-palette.webp)

## Read the Overview page

**Overview** is the first page after you sign in. It shows what needs you,
what runs where, and what changed.

| Part | What it shows |
| --- | --- |
| **Needs attention** | Firing alerts, offline nodes, services that are down or degraded, disks that are 85% full or more, and certificates that expire within 14 days. Each problem is listed once; select it to open its page. One green line replaces the list when there is nothing. You see this part when your role covers nodes and alerts |
| The four tiles | Services by state, nodes online, deploys today and open alerts |
| **Services** | One line per project, with a bar and a count for each environment, such as `7/9` running. Projects with problems come first |
| **Fleet** | CPU and memory of all nodes over 24 hours or 7 days, and what each node uses now. Offline nodes come first, then the fullest |
| **Clusters**, **Alerts this week** | CPU per cluster, and how many alerts fired, how long they lasted on average and which rules fired most |
| **Quick start**, **Recent deployments** | Ways to begin, and the latest deploys with their result. Package updates show here too when some wait |

To see the services by name, select the arrow in front of a project. To list
only the services in one state, select the state above the list, for example
**Down**; select it again to see all projects. Hover over an environment to see
which of its services have a problem and why.

A service counts as **Degraded** when some of its copies do not run or a
health check fails, and as **Down** when none of them runs. Services in a
Docker Swarm cluster show as **Unknown**, because the swarm places them.

## Share a page by its address

Addresses use names, so you can read, type and share them:

| Page | Address |
| --- | --- |
| Node, cluster, project | `/nodes/lab-a`, `/clusters/core`, `/projects/shop` |
| Environment | `/projects/shop/env/production` |
| Service, stack | `/services/shop/production/api`, `/stacks/shop/production/blog` |
| Ingress endpoint | `/ingress/endpoints/shop.example.com` |
| Filters | `/services?env=shop/production`, `/logs?nodes=lab-a` |

- Names are lowercase, and other characters become `-`: a node named `Web 1`
  is `/nodes/web-1`.
- When two items would share a name, the older one keeps it and the other gets
  the end of its id, such as `/nodes/web-1-4f2a9c`.
- **After a rename, the old name stops working** in saved links. An address with
  the id, such as `/nodes/<node-id>`, always works and turns into the name.
- An item shows its id when it has no usable name, or when you may not see the
  project or environment it is in.

## Open tools and app consoles from Applications

**Applications** (`/apps`) gathers what you can open, as tiles:

- **Tools**: Forge pages such as **Terminal**, **Logs**, **Docker**, **Port
  tunnels**, **SFTP access**, **Jobs**, **Templates** and **Installed
  packages**. You see only the tools your roles allow.
- **Service consoles**: services that have a console link (port and path, set
  in the service's settings). A tile opens the service's own web UI in a new
  tab, at the address Forge resolves (an ingress host name, else a node
  address). Forge does not proxy the page or sign you in; use the app's own
  login. A tile with several addresses asks which one to open; a red dot
  means the service is not running; a dimmed tile has no address yet and
  opens the service page instead.
- **Plugins**: installed plugins with their version and state. Disabled and
  quarantined plugins are dimmed; **Manage** opens **Plugins**.

## What each role sees

A heading with none of your pages is hidden. A role on one cluster or one
environment is enough to see the fleet pages; their lists show only what that
role covers. **Overview**, **Approvals** and your profile are always there.

| Role (role id), example scope | Pages beyond the always-shown ones |
| --- | --- |
| **Platform admin** (`platform_admin`), platform | Every page |
| **Admin** (`workspace_admin`), workspace | Fleet pages, **Templates**, **Terminal**, **Alerts**, **Audit log** (this workspace's entries), **Team & access**, **Tunnels & SFTP**, **Updates**. Not **Secrets & registries**, **Plugins** or **Settings** |
| **Operator** (`operator`), a cluster | Fleet pages, **Templates**, **Terminal**, **Tunnels & SFTP**, **Updates** |
| **Developer** (`developer`), an environment | Fleet pages, **Tunnels & SFTP** |
| **DBA** (`dba`), an environment | Fleet pages |
| **Auditor** (`auditor`), workspace | Fleet pages, **Alerts**, **Audit log** (this workspace's entries) |
| **Viewer** (`customer`), an environment | Fleet pages |

Fleet pages are **Applications**, **Projects**, **Services**,
**Clusters**, **Nodes**, **Networks**, **Docker**, **Ingress**, **DNS**,
**Logs** and **Jobs**. **Audit log** needs `audit.read` on the platform or
on the workspace. With it on the platform you see the whole log and can verify
the chain; with it on the workspace only, you see that workspace's entries
and **Verify chain** is disabled, because the chain covers every workspace. If you open the address of a
page you can't use, the console shows **You don't have access to this page**.

:::note
Hiding a page is a convenience, not the protection. The server checks every
request against your roles. The full mapping of pages to Cedar actions is in
the [REST reference](/docs/reference/rest-api/#console-capabilities).
:::

## The same lists from the CLI

Most pages have a `forge` command that prints the same list, filtered by
the same roles, which helps in scripts and over SSH:

| Page | Command |
| --- | --- |
| **Projects** | `forge projects list` |
| **Services** | `forge services list` |
| **Clusters** | `forge clusters list` |
| **Nodes** | `forge nodes list` |
| **Jobs** | `forge jobs list` |
| **Audit log** | `forge audit list` |
| **Logs** | `forge logs` |

`forge auth whoami` shows who you are signed in as and your role bindings,
which explains what the sidebar shows. It prints role ids, so **Viewer**
appears as `customer`.

## Verify

- The page you open is highlighted in the sidebar and named in the
  breadcrumbs.
- After you reload a table, its view (layout, density, columns, page size)
  is the same.

## Common mistakes

- **Looking for your profile in the sidebar.** It is in the account menu at
  the top right.
- **Bookmarking `/members`, `/access` or `/vault`.** They still work, but
  they redirect; bookmark the tab you land on.
- **Reading a hidden page as "no permission anywhere".** The sidebar hides
  pages you cannot use at all; a role on one environment still shows the
  fleet pages, with only that environment's items.
- **Expecting the command palette to search logs or jobs.** It finds nodes,
  services, projects, clusters, pins, pages and actions only.

## Troubleshooting

| Symptom | Cause | Fix |
| --- | --- | --- |
| A page is missing from the sidebar | Your role does not allow it | Ask an administrator for the role. See [Roles and access](/docs/guides/roles-and-access/) |
| **You don't have access to this page** | You opened a link to a page your roles don't include | Ask an administrator for a role that includes it. A new role shows after you sign in again or reload |
| **Nothing here** | No page or item has this address: it was renamed or removed, or you have no access to it | Find it with the command palette |
| <kbd>/</kbd> types a slash instead of focusing the search | Focus is in a text field | Click outside the field first |
| The palette finds no services | The service list is still loading, or the server does not support it | Wait a moment and type again |
| Local names do not match | Local names are off, or the server is older | See [Local names](/docs/guides/local-names/) |
| Table views and drawer widths are not remembered | The browser blocks `localStorage` (private mode or a policy) | Allow site storage; navigation works without it |

## Next steps

- [Work with projects and environments](/docs/guides/project-explorer/)
- [Terminal](/docs/guides/terminal/)
- [Local names](/docs/concepts/local-names/)
