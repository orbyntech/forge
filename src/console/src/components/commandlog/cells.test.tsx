import type { ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";

import { normCommand, normSession } from "../../api/commandLog";
import { DataTable } from "../ui/datatable";
import { commandColumns, terminalColumns } from "./cells";
import { sentColumns } from "./SentCommands";

// The cells link to pages; a router is not needed to see their text.
vi.mock("@tanstack/react-router", () => ({ Link: ({ children }: { children: ReactNode }) => <a>{children}</a> }));

const places = { projects: new Map<string, string>(), services: new Set<string>(), stacks: new Set<string>() };
const session = { id: "s1", person: "ann", kind: "container", client: "cli", node: { id: "n1", name: "lab-a" }, container: "web-1", environments: [{ id: "e1", name: "prod" }, { id: "e2", name: "test" }], recorded: true, started_at: 1_000 };
const commands = (...rows: object[]) =>
  renderToStaticMarkup(<DataTable rows={rows.map((r, i) => normCommand({ id: `c${i}`, at: 2_000, command: "ls", session, ...r }))} rowKey={(c) => c.id} columns={commandColumns(places)} />);
const terminals = (row: object, may = true) => renderToStaticMarkup(<DataTable rows={[normSession({ ...session, ...row })]} rowKey={(s) => s.id} columns={terminalColumns(places, { start: vi.fn(), busy: undefined, allowed: may, dialog: null })} />);

describe("commands table", () => {
  it("says how many commands were left out", () => {
    expect(commands({ skipped: 1 })).toContain("1 command was left out before this one");
    expect(commands({ skipped: 12 })).toContain("12 commands were left out before this one");
    expect(commands({ command: "", skipped: 2 })).toContain("2 commands were left out at the end");
    expect(commands({})).not.toContain("left out");
  });

  it("marks a command that was cut short or started by another", () => {
    const plain = commands({});
    expect(plain).not.toContain("cut short");
    expect(plain).not.toContain("by a script");
    expect(commands({ truncated: true })).toContain("cut short");
    expect(commands({ typed: false })).toContain("by a script");
  });

  it("opens only long commands, and names the place", () => {
    const short = commands({});
    expect(short).not.toContain("Show the whole command");
    for (const text of ["web-1", "lab-a", "prod", "+1"]) expect(short).toContain(text);
    expect(commands({ command: "x".repeat(200) })).toContain("Show the whole command");
    expect(commands({ command: "a\nb" })).toContain("Show the whole command");
  });
});

describe("terminals table", () => {
  it("names a command sent through the Docker API", () => {
    const row = terminals({ client: "docker", sent: { text: "sh -c date" } });
    for (const text of ["Docker API", "Container command", "sh -c date"]) expect(row).toContain(text);
    expect(terminals({})).toContain("Container shell");
  });

  it("shows whether it is open and whether commands are recorded", () => {
    const open = terminals({ recorded: false });
    expect(open).toContain("open · ");
    expect(open).toContain("not recorded");
    const ended = terminals({ ended_at: 66_000 });
    expect(ended).toContain("1m");
    expect(ended).not.toMatch(/open · |not recorded/);
  });
});

describe("recordings of terminals", () => {
  const recording = { bytes: 2_048, expires_at: 9_000 };

  it("shows the size, and why it is not complete", () => {
    expect(terminals({ ended_at: 5_000 })).not.toContain("Watch");
    const row = terminals({ ended_at: 5_000, recording });
    for (const text of ["2.0 KiB", "Watch"]) expect(row).toContain(text);
    expect(row).not.toContain("not complete");
    expect(terminals({ ended_at: 5_000, recording: { ...recording, cut: "server_stopped" } })).toContain("The Forge server stopped while it was written.");
  });

  it("says that a session is being recorded, unless that stopped", () => {
    expect(terminals({ recording: { bytes: 0 } })).toContain("recording now");
    expect(terminals({ recording: { bytes: 0, cut: "failed" } })).not.toContain("recording now");
  });

  it("offers nothing to watch where nothing was shown", () => {
    const row = terminals({ ended_at: 5_000, recording: { bytes: 0 } });
    expect(row).toContain("empty");
    expect(row).not.toContain("Watch");
    expect(terminals({ ended_at: 5_000, recording: { bytes: 0, cut: "server_stopped" } })).toContain("Watch");
  });

  it("says which right is missing", () => {
    expect(terminals({ recording }, false)).toMatch(/<button[^>]*disabled[^>]*remote\.replay/);
    expect(terminals({ recording })).not.toContain("remote.replay");
  });
});

describe("sent commands table", () => {
  const sent = (row: object) =>
    renderToStaticMarkup(<DataTable rows={[normSession({ ...session, kind: "exec", container: undefined, login: "deploy", sent: { text: "systemctl restart shop", length: 22 }, ...row })]} rowKey={(s) => s.id} columns={sentColumns(places)} />);

  it("shows who, from where, the result, the time and the data", () => {
    const row = sent({ source_ip: "192.0.2.7", ended_at: 5_200, outcome: { reason: "exited", exit_status: 3, bytes_in: 0, bytes_out: 2_048 } });
    for (const text of ["ann", "192.0.2.7", "lab-a", "deploy", "systemctl restart shop", ">3<", "4.2s", "2.0 KiB"]) expect(row).toContain(text);
    expect(row).not.toContain("cut short");
  });

  it("says that a result is not known, and marks a cut command", () => {
    const row = sent({ ended_at: 5_200, outcome: { reason: "window_closed" }, sent: { text: "x", truncated: true } });
    expect(row).toContain("Not known");
    expect(row).toContain("The access window closed.");
    expect(row).toContain("cut short");
  });

  it("survives an entry without a command or a result", () => {
    expect(sent({ sent: undefined, ended_at: 5_200 })).toContain("This entry does not hold the command");
    expect(sent({})).toContain("Running");
  });
});
