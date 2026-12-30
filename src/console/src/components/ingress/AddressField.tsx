import { useState } from "react";

import { Field, TextArea } from "../ui";
import { lines } from "./endpointForm";

/** IP addresses and CIDRs, one per line. The text stays as typed, so a new line can be started. */
export function AddressField({
  label,
  hint,
  value,
  onChange,
  placeholder,
}: {
  label: string;
  hint?: string;
  value: string[];
  onChange: (v: string[]) => void;
  placeholder?: string;
}) {
  const [text, setText] = useState(value.join("\n"));
  const same = lines(text).join("\n") === value.join("\n");

  return (
    <Field label={label} hint={hint}>
      <TextArea
        rows={3}
        spellCheck={false}
        value={same ? text : value.join("\n")}
        placeholder={placeholder}
        onChange={(e) => {
          setText(e.target.value);
          onChange(lines(e.target.value));
        }}
      />
    </Field>
  );
}
