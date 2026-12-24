import { logoUrl, useBranding } from "../../api/branding";
import { ForgeMark } from "../ForgeMark";

/** The logo tile of `.brand`: the uploaded logo, or Forge's mark on its gradient. */
export function BrandLogo() {
  const src = logoUrl(useBranding());
  return (
    <div className={`logo ${src ? "own" : ""}`} aria-hidden>
      {src ? <img src={src} alt="" /> : <ForgeMark />}
    </div>
  );
}

/** The small logo and name above the stand-alone pages (device sign-in, app consent). */
export function BrandLine() {
  const b = useBranding();
  const src = logoUrl(b);
  return (
    <div className="mb-3 flex items-center gap-2 text-sm-dense font-semibold text-muted">
      {src ? <img src={src} alt="" className="size-4 rounded object-contain" /> : <ForgeMark className="size-4 text-accent" />} {b.app_name}
    </div>
  );
}
