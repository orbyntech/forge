import { Search } from "lucide-react";
import { useState, type KeyboardEvent, type ReactNode, type TdHTMLAttributes } from "react";

/**
 * Props for a table row that opens something: click, or Tab to it and press
 * Enter or Space. Keys pressed on a control inside the row stay with it.
 */
export function rowOpen(open: () => void, className = "") {
  return {
    tabIndex: 0,
    className: `${className} focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-accent`,
    onClick: open,
    onKeyDown: (e: KeyboardEvent<HTMLTableRowElement>) => {
      if ((e.key === "Enter" || e.key === " ") && e.target === e.currentTarget) {
        e.preventDefault();
        open();
      }
    },
  };
}

let rowKeySeq = 0;
const nextRowKey = () => `row-${++rowKeySeq}`;

/**
 * Stable React keys for an editable list whose rows carry no id, so removing
 * a row in the middle does not hand its inputs to the next one. Rows added
 * at the end get new keys by themselves; call `removed(i)` together with the
 * change that drops row `i`.
 */
export function useRowKeys(length: number): { keys: string[]; removed: (i: number) => void } {
  const [keys, setKeys] = useState<string[]>(() => Array.from({ length }, nextRowKey));
  const removed = (i: number) => setKeys((k) => k.filter((_, j) => j !== i));
  if (keys.length !== length) {
    const fixed = keys.length > length ? keys.slice(0, length) : [...keys, ...Array.from({ length: length - keys.length }, nextRowKey)];
    setKeys(fixed);
    return { keys: fixed, removed };
  }
  return { keys, removed };
}

export function Table({ head, children }: { head: ReactNode[]; children: ReactNode }) {
  return (
    <div className="overflow-x-auto">
      <table className="w-full text-left">
        <thead className="bg-panel-2 text-2xs tracking-wide text-muted uppercase">
          <tr>
            {head.map((h, i) => (
              <th key={i} className="px-4 py-2 font-medium whitespace-nowrap">
                {h}
              </th>
            ))}
          </tr>
        </thead>
        <tbody className="divide-y divide-line">{children}</tbody>
      </table>
    </div>
  );
}

export const Td = ({ children, className = "", ...rest }: { children?: ReactNode; className?: string } & TdHTMLAttributes<HTMLTableCellElement>) => (
  <td {...rest} className={`px-4 py-2.5 align-middle ${className}`}>
    {children}
  </td>
);

export function SearchInput({ value, onChange, placeholder = "Search…" }: { value: string; onChange: (v: string) => void; placeholder?: string }) {
  return (
    <label className="relative flex items-center">
      <Search className="pointer-events-none absolute left-2.5 size-4 text-faint" />
      <input
        className="w-56 rounded-md border border-line bg-panel py-1.5 pr-3 pl-8 outline-none focus:border-accent"
        placeholder={placeholder}
        value={value}
        onChange={(e) => onChange(e.target.value)}
        aria-label={placeholder}
      />
    </label>
  );
}
