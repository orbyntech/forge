import type { SiteSpec, UnavailablePage } from "../../api/ingress";
import { CodeField } from "../CodeField";
import { Field, Input, TextArea } from "../ui";
import { Hint } from "../ui/forge";
import type { EndpointForm } from "./endpointForm";
import { PAGE_LIMITS } from "./endpointOptions";
import { Check, SectionHead } from "./EndpointParts";

/** Maintenance, and the page visitors see then and when the app does not answer. `saved`: maintenance is on in the saved endpoint. */
export function MaintenanceSection({ f, setSpec, saved }: { f: EndpointForm; setSpec: (p: Partial<SiteSpec>) => void; saved: boolean }) {
  const on = f.spec.maintenance ?? false;
  const page = f.spec.unavailable;
  const set = (p: Partial<UnavailablePage>) => setSpec({ unavailable: { ...page, ...p } });

  return (
    <div className="space-y-5">
      <section>
        <SectionHead title="Maintenance" hint="Takes effect after Save and Apply." />
        <Check checked={on} onChange={(v) => setSpec({ maintenance: v || undefined })} hint="Every request gets 503 with the page below. The certificate still renews.">
          Maintenance mode
        </Check>
        {(on || saved) && (
          <div className="mt-2">
            <Hint tone="warn">
              {on
                ? "Health checks and monitors of this endpoint fail while maintenance is on. Silence their alerts first if nobody should be called."
                : "Maintenance ends when you save and apply."}
            </Hint>
          </div>
        )}
      </section>
      <section>
        <SectionHead
          title="Page for visitors"
          hint={page ? "Shown when the app does not answer (502, 503 and 504 from Nginx) and during maintenance." : "During maintenance, visitors see a default page. When the app does not answer, they see Nginx's own error."}
        />
        <div className="space-y-3">
          <Check checked={!!page} onChange={(v) => setSpec({ unavailable: v ? {} : undefined })} hint="With this page, a client over its rate limit gets 429 instead of 503.">
            Also show a page when the app does not answer
          </Check>
          {page && (
            <>
              {page.html === undefined && (
                <>
                  <Field label="Title">
                    <Input maxLength={PAGE_LIMITS.title} value={page.title ?? ""} placeholder="We will be right back" onChange={(e) => set({ title: e.target.value || undefined })} />
                  </Field>
                  <Field label="Message">
                    <TextArea
                      rows={3}
                      maxLength={PAGE_LIMITS.message}
                      value={page.message ?? ""}
                      placeholder="This site is not available at the moment. Please try again in a few minutes."
                      onChange={(e) => set({ message: e.target.value || undefined })}
                    />
                  </Field>
                </>
              )}
              <Check checked={page.html !== undefined} onChange={(v) => set({ html: v ? "" : undefined })} hint="A whole page, up to 64 KiB. It replaces the title and message.">
                Use your own HTML
              </Check>
              {page.html !== undefined && (
                <CodeField lang="html" aria-label="HTML of the page" minLines={10} maxLines={30} value={page.html} onChange={(html) => set({ html })} placeholder="<!DOCTYPE html>" />
              )}
            </>
          )}
        </div>
      </section>
    </div>
  );
}
