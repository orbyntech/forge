import { FolderKanban, LayoutDashboard, Server, X } from "lucide-react";
import type { CSSProperties } from "react";

import type { BrandingTexts } from "../../api/branding";
import { ForgeMark } from "../ForgeMark";

const ACCENT = { "--a": "var(--color-accent)", "--a2": "#3bb8d6" } as CSSProperties;

function Logo({ src }: { src: string | null }) {
  return (
    <span className="bp-logo" style={src ? { background: "none" } : undefined}>
      {src ? <img src={src} alt="" style={{ objectFit: "contain" }} /> : <ForgeMark className="size-4" />}
    </span>
  );
}

/** What the draft looks like in the browser tab, the sidebar and on the sign-in page. */
export function BrandingPreview({ texts, logo }: { texts: BrandingTexts; logo: string | null }) {
  return (
    <div className="space-y-3 p-4" style={ACCENT}>
      <div>
        <p className="mb-1.5 text-xs text-faint">Browser tab</p>
        <div className="flex items-center gap-2 rounded-t-lg border border-b-0 border-line bg-panel-2 px-3 py-2 text-xs">
          {logo ? <img src={logo} alt="" className="size-4 shrink-0 object-contain" /> : <img src="/favicon.svg" alt="" className="size-4 shrink-0" />}
          <span className="min-w-0 flex-1 truncate">{texts.browser_title}</span>
          <X className="size-3 shrink-0 text-faint" aria-hidden />
        </div>
      </div>
      <div className="bprev">
        <div className="min-w-0">
          <p className="mb-1.5 text-xs text-faint">Sidebar</p>
          <div className="bp-side">
            <div className="bp-brand">
              <Logo src={logo} />
              <div className="min-w-0">
                <b className="block truncate">{texts.app_name}</b>
                <small className="truncate">{texts.tagline}</small>
              </div>
            </div>
            <div className="bp-nav on">
              <LayoutDashboard aria-hidden /> Overview
            </div>
            <div className="bp-nav">
              <FolderKanban aria-hidden /> Projects
            </div>
            <div className="bp-nav">
              <Server aria-hidden /> Nodes
            </div>
          </div>
        </div>
        <div className="min-w-0">
          <p className="mb-1.5 text-xs text-faint">Sign-in page</p>
          <div className="bp-login">
            <div className="bp-brand">
              <Logo src={logo} />
              <div className="min-w-0 break-words">
                <b className="block">{texts.app_name}</b>
                <small>{texts.login_message}</small>
              </div>
            </div>
            <span className="bp-field" />
            <span className="bp-field" />
            <span className="bp-btn">Sign in</span>
          </div>
        </div>
      </div>
    </div>
  );
}
