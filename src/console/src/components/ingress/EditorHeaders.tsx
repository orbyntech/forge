import type { SecurityHeaders } from "../../api/ingress";
import { Field, Select, TextArea } from "../ui";
import { Check, SectionHead } from "./EndpointParts";

/** Security headers of the endpoint; what is not set is left to the app. */
export function SecurityHeadersFields({ value, onChange }: { value: SecurityHeaders | undefined; onChange: (h: SecurityHeaders) => void }) {
  const h = value ?? {};
  const set = (p: Partial<SecurityHeaders>) => onChange({ ...h, ...p });

  return (
    <section>
      <SectionHead title="Security headers" hint="Sent with every answer. One you set replaces the app's own; the others are left to the app." />
      <div className="space-y-3">
        <Check checked={h.nosniff ?? false} onChange={(on) => set({ nosniff: on || undefined })} hint="X-Content-Type-Options: nosniff. Browsers keep to the file type the app names.">
          Do not guess file types
        </Check>
        <div className="grid gap-3 sm:grid-cols-2">
          <Field label="Show in a frame" hint="X-Frame-Options.">
            <Select value={h.frame ?? ""} onChange={(e) => set({ frame: (e.target.value || undefined) as SecurityHeaders["frame"] })}>
              <option value="">Leave to the app</option>
              <option value="deny">Nobody</option>
              <option value="same_origin">Only pages of this endpoint</option>
            </Select>
          </Field>
          <Field label="Referrer" hint="Referrer-Policy: what other sites learn about where a visitor came from.">
            <Select value={h.referrer ?? ""} onChange={(e) => set({ referrer: (e.target.value || undefined) as SecurityHeaders["referrer"] })}>
              <option value="">Leave to the app</option>
              <option value="no-referrer">Nothing (no-referrer)</option>
              <option value="same-origin">Nothing to other sites (same-origin)</option>
              <option value="strict-origin">The domain (strict-origin)</option>
              <option value="strict-origin-when-cross-origin">The domain to other sites (strict-origin-when-cross-origin)</option>
            </Select>
          </Field>
        </div>
        <Field label="Content security policy" hint={'One line, without ", \\ and $. Empty leaves it to the app.'}>
          <TextArea
            rows={2}
            spellCheck={false}
            value={h.csp ?? ""}
            placeholder="default-src 'self'; img-src 'self' data:"
            // A header is one line; pasted line breaks become spaces.
            onChange={(e) => set({ csp: e.target.value.replace(/\s*[\r\n]+\s*/g, " ") || undefined })}
          />
        </Field>
      </div>
    </section>
  );
}
