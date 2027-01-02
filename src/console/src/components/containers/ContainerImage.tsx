import { Check, Copy } from "lucide-react";
import type { ReactNode } from "react";

import { useDockerImages } from "../../api/dockerResources";
import { imageOf, splitImage } from "../../lib/imageRef";
import { Tip, ago, bytes, time, useCopy } from "../ui";

/** A container's image: click copies the full reference, hover or focus shows its details. */
export function ContainerImage({ server, container, image }: { server: string; container: string; image: string }) {
  const { done, copy } = useCopy(image);
  if (!image) return <span className="faint">—</span>;
  const { path, name } = splitImage(image);

  return (
    <Tip content={<Details server={server} container={container} image={image} />}>
      <button type="button" className="ct-image" onClick={copy} aria-label={`Copy image ${image}`}>
        <span className="min-w-0">
          <span className="mono sm trunc block">{name}</span>
          {path && <span className="mono xs faint trunc block">{path}</span>}
        </span>
        {done ? <Check className="i text-ok" aria-hidden /> : <Copy className="i" aria-hidden />}
        <span className="sr-only" aria-live="polite">
          {done ? "Copied" : ""}
        </span>
      </button>
    </Tip>
  );
}

/** Mounted while the card is open, so a node's images are read only when someone looks. */
function Details({ server, container, image }: { server: string; container: string; image: string }) {
  const q = useDockerImages(server);
  const found = q.data ? imageOf(q.data, container, image) : undefined;
  const digest = found?.digests[0]?.split("@")[1];

  return (
    <div className="space-y-2">
      <div className="font-mono text-xs break-all">{image}</div>
      {q.isLoading ? (
        <p className="text-muted">Reading the node's images…</p>
      ) : q.isError ? (
        <p className="text-muted">The image's details could not be read from the node.</p>
      ) : !found ? (
        <p className="text-muted">This image is no longer on the node.</p>
      ) : (
        <dl className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-3 gap-y-1">
          <Row k="Size">{found.size === undefined ? "—" : bytes(found.size)}</Row>
          <Row k="Built">{found.created ? <span title={time(found.created)}>{ago(found.created)}</span> : "—"}</Row>
          <Row k="Image ID">
            <span className="font-mono">{found.id}</span>
          </Row>
          {digest && (
            <Row k="Digest">
              <span className="font-mono break-all">{digest}</span>
            </Row>
          )}
          {found.used_by.length > 1 && <Row k="Used by">{found.used_by.length} containers on this node</Row>}
          {found.dangling && <Row k="Tag">Moved to a newer image since this container started</Row>}
        </dl>
      )}
      <p className="text-faint">Click to copy the full name.</p>
    </div>
  );
}

function Row({ k, children }: { k: string; children: ReactNode }) {
  return (
    <>
      <dt className="text-muted">{k}</dt>
      <dd>{children}</dd>
    </>
  );
}
