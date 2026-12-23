import { useCallback } from "react";

import { CopyIcon } from "../ui";
import { DataTable, type Column } from "../ui/datatable";
import { FEmpty, Pill } from "../ui/forge";
import { Tag } from "lucide-react";

type Row = [key: string, value: string];

const setBy = ([k]: Row) => (k.startsWith("forge.") ? "Forge" : k.startsWith("com.docker.compose.") ? "Compose" : "Other");

const columns: Column<Row>[] = [
  { id: "label", header: "Label", cell: (r) => <span className="mono nm ct-wrap">{r[0]}</span>, sort: (r) => r[0] },
  { id: "value", header: "Value", cell: (r) => <span className="mono sm ct-wrap">{r[1] || <span className="faint">(empty)</span>}</span> },
  { id: "by", header: "Set by", cell: (r) => <Pill tone={setBy(r) === "Forge" ? "acc" : "line"}>{setBy(r)}</Pill>, sort: setBy },
  { id: "copy", header: "", label: "Copy", width: "48px", cell: (r) => <CopyIcon text={r[1]} label={`Copy ${r[0]}`} /> },
];

/** A container's Docker labels, filtered by who set them. */
export function ContainerLabels({ labels }: { labels: Record<string, string> }) {
  const text = useCallback((r: Row) => `${r[0]} ${r[1]}`, []);
  return (
    <DataTable<Row>
      rows={Object.entries(labels)}
      rowKey={(r) => r[0]}
      columns={columns}
      text={text}
      placeholder="Search labels"
      noun="labels"
      pageSize={25}
      sort="label"
      quick={{ get: setBy }}
      empty={<FEmpty icon={<Tag className="i" />} title="No labels" />}
    />
  );
}
