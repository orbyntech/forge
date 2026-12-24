import { ImageUp, RotateCcw, Trash2 } from "lucide-react";
import { useRef, useState } from "react";

import { type Branding, type BrandingTexts, logoUrl, useResetBranding, useSetBranding } from "../../api/branding";
import { errorText, useToast } from "../../app/toast";
import { emailLogo, imageToDataUrl } from "../ClusterBadge";
import { Badge, Button, Confirm, Input, UnsavedBar } from "../ui";
import { Card } from "../ui/forge";
import { BrandingPreview } from "./BrandingPreview";

const ACCEPT = "image/png,image/jpeg,image/webp,image/gif,image/svg+xml";
/** The server's limit for the encoded image. */
const MAX_LOGO = 256 * 1024;

type Key = keyof BrandingTexts;

const FIELDS: { key: Key; label: string; hint: string; max: number }[] = [
  { key: "app_name", label: "App name", hint: "In the sidebar, on the sign-in page and in emails.", max: 40 },
  { key: "tagline", label: "Tagline", hint: "The small line under the name in the sidebar.", max: 60 },
  { key: "browser_title", label: "Browser title", hint: "On the browser tab and in bookmarks. Follows the app name when empty.", max: 60 },
  { key: "login_message", label: "Sign-in message", hint: "Under the name on the sign-in page.", max: 120 },
];

/** The stored texts as the form shows them: a title that follows the name is empty. */
const initialTexts = (b: Branding): BrandingTexts => ({
  app_name: b.app_name,
  tagline: b.tagline,
  browser_title: b.browser_title === b.app_name ? "" : b.browser_title,
  login_message: b.login_message,
});

function TextField({ field, value, fallback, onChange }: { field: (typeof FIELDS)[number]; value: string; fallback: string; onChange: (v: string) => void }) {
  const id = `branding-${field.key}`;
  const changed = value.trim() !== "" && value.trim() !== fallback;
  return (
    <div className="min-w-0 space-y-1">
      <div className="flex h-5 items-center justify-between gap-2">
        <label htmlFor={id} className="text-xs font-medium text-muted">
          {field.label}
        </label>
        {changed && (
          <button type="button" className="inline-flex items-center gap-1 text-xs text-faint hover:text-fg" onClick={() => onChange("")} title={`Back to “${fallback}”`}>
            <RotateCcw className="size-3" aria-hidden /> Default
          </button>
        )}
      </div>
      <Input id={id} value={value} placeholder={fallback} maxLength={field.max} onChange={(e) => onChange(e.target.value)} autoComplete="off" aria-describedby={`${id}-hint`} />
      <p id={`${id}-hint`} className="text-xs text-faint">
        {field.hint}
      </p>
    </div>
  );
}

/** Edits the branding with a live preview. Keyed on the stored value, so a save or reset starts it over. */
export function BrandingForm({ branding }: { branding: Branding }) {
  const initial = initialTexts(branding);
  const [form, setForm] = useState(initial);
  /** undefined: the stored logo; "": Forge's own; else the new image. */
  const [logo, setLogo] = useState<string>();
  /** `logo` as emails show it. */
  const [mailLogo, setMailLogo] = useState<string>();
  const [over, setOver] = useState(false);
  const [confirmReset, setConfirmReset] = useState(false);
  const picker = useRef<HTMLInputElement>(null);
  const save = useSetBranding();
  const reset = useResetBranding();
  const toast = useToast();

  const own = branding.defaults;
  const name = form.app_name.trim() || own.app_name;
  const shown: BrandingTexts = {
    app_name: name,
    tagline: form.tagline.trim() || own.tagline,
    browser_title: form.browser_title.trim() || name,
    login_message: form.login_message.trim() || own.login_message,
  };
  const shownLogo = logo === undefined ? logoUrl(branding) : logo || null;
  const dirty = logo !== undefined || FIELDS.some((f) => form[f.key].trim() !== initial[f.key]);

  const take = async (file: File | undefined) => {
    if (!file) return;
    if (!ACCEPT.split(",").includes(file.type)) return toast("Use a PNG, JPEG, WebP, GIF or SVG image", "error");
    try {
      const url = await imageToDataUrl(file);
      if (url.length > MAX_LOGO) return toast("The logo is too large: at most 190 KB", "error");
      setMailLogo(await emailLogo(url));
      setLogo(url);
    } catch {
      toast("This image cannot be read", "error");
    }
  };

  const discard = () => {
    setForm(initial);
    setLogo(undefined);
  };

  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        save.mutate({ ...form, logo, email_logo: logo ? mailLogo : undefined }, { onSuccess: () => toast("Branding saved"), onError: (err) => toast(errorText(err), "error") });
      }}
    >
      <div className="split">
        <Card
          flush
          title="Identity"
          sub="Everyone who opens this console sees it, before and after sign-in, and in the emails it sends."
          aside={
            <span className="flex items-center gap-2">
              <Badge tone={branding.custom ? "ok" : "muted"}>{branding.custom ? "custom" : "default"}</Badge>
              <Button type="button" disabled={!branding.custom || reset.isPending} onClick={() => setConfirmReset(true)}>
                <RotateCcw className="size-3.5" /> Reset to default
              </Button>
            </span>
          }
        >
          <div className="flex flex-wrap items-center gap-4 border-b border-line p-4">
            <button
              type="button"
              className="logo-drop shrink-0"
              style={over ? { borderColor: "var(--color-accent)" } : undefined}
              aria-label="Choose a logo"
              onClick={() => picker.current?.click()}
              onDragOver={(e) => {
                e.preventDefault();
                setOver(true);
              }}
              onDragLeave={() => setOver(false)}
              onDrop={(e) => {
                e.preventDefault();
                setOver(false);
                void take(e.dataTransfer.files[0]);
              }}
            >
              <img src={shownLogo ?? "/favicon.svg"} alt="" />
            </button>
            <div className="min-w-0 flex-1 basis-56 space-y-2">
              <div>
                <p className="text-sm-dense font-semibold">Logo</p>
                <p className="text-xs text-muted">Also the browser tab icon, and in emails. A square PNG, JPEG, WebP, GIF or SVG; drop it here or upload it.</p>
                {logo === undefined && branding.logo && !branding.logo_in_email && <p className="text-xs text-warn">Emails show only the app name: upload the logo again to add it there.</p>}
              </div>
              <div className="flex flex-wrap gap-2">
                <Button type="button" onClick={() => picker.current?.click()}>
                  <ImageUp className="size-3.5" /> Upload
                </Button>
                {shownLogo && (
                  <Button type="button" variant="ghost" onClick={() => setLogo(branding.logo ? "" : undefined)}>
                    <Trash2 className="size-3.5" /> Use the default logo
                  </Button>
                )}
              </div>
            </div>
            <input
              ref={picker}
              type="file"
              accept={ACCEPT}
              hidden
              aria-label="Logo file"
              onChange={(e) => {
                void take(e.target.files?.[0]);
                // The same file can be chosen again.
                e.target.value = "";
              }}
            />
          </div>
          <div className="grid gap-4 p-4 sm:grid-cols-2">
            {FIELDS.map((f) => (
              <TextField key={f.key} field={f} value={form[f.key]} fallback={f.key === "browser_title" ? name : own[f.key]} onChange={(v) => setForm((s) => ({ ...s, [f.key]: v }))} />
            ))}
          </div>
        </Card>
        <Card flush title="Preview" sub="Updates as you type.">
          <BrandingPreview texts={shown} logo={shownLogo} />
        </Card>
      </div>
      <UnsavedBar dirty={dirty} saving={save.isPending} onDiscard={discard} />
      {confirmReset && (
        <Confirm
          open
          onOpenChange={setConfirmReset}
          title="Reset the branding?"
          body={`The name, texts and logo go back to ${own.app_name}. Your uploaded logo is deleted.`}
          confirmLabel="Reset"
          busy={reset.isPending}
          onConfirm={() =>
            reset.mutate(undefined, {
              onSuccess: () => {
                setConfirmReset(false);
                toast("Branding is back to the default");
              },
              onError: (e) => toast(errorText(e), "error"),
            })
          }
        />
      )}
    </form>
  );
}
