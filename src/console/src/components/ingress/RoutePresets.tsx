import { Database } from "lucide-react";
import { useState } from "react";

import { type SiteSpec, defaultProxy } from "../../api/ingress";
import { Button } from "../ui";
import { objectStorage } from "./endpointOptions";

/** Sets several options at once for a kind of app, and says which. */
export function RoutePresets({ spec, onChange }: { spec: SiteSpec; onChange: (s: SiteSpec) => void }) {
  const [changes, setChanges] = useState<string[]>();

  return (
    <div className="mt-3 flex flex-wrap items-center gap-x-2 gap-y-1 text-xs">
      <span className="text-muted">Preset</span>
      <Button
        type="button"
        className="h-7 px-2 text-xs"
        title="Set this endpoint up for large uploads to an object storage"
        onClick={() => {
          const next = objectStorage(spec, spec.proxy ?? defaultProxy());
          onChange(next.spec);
          setChanges(next.changes);
        }}
      >
        <Database className="size-3.5" /> Object storage (S3)
      </Button>
      <span className="min-w-0 text-faint" role="status">
        {!changes ? "For large uploads and long downloads. Path rules keep their own options." : changes.length ? `Changed: ${changes.join(", ")}.` : "Everything was set already."}
      </span>
    </div>
  );
}
