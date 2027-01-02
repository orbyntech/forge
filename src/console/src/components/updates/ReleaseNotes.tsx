import { ChevronRight, ExternalLink, FileText } from "lucide-react";

import type { ForgeRelease } from "../../api/hooks";
import { splitNotes } from "../../lib/releaseNotes";
import { Markdown } from "../Markdown";
import { Skeleton, ago, time } from "../ui";
import { Card, FEmpty } from "../ui/forge";

const webUrl = (u: string) => (/^https?:\/\//i.test(u) ? u : null);

function publishedAt(r: ForgeRelease): number | null {
  const t = r.published_at ? Date.parse(r.published_at) : NaN;
  return Number.isNaN(t) ? null : t;
}

/** What the given releases change, newest first: their notes from the update feed, to read only. */
export function ReleaseNotes({ releases, loading, installed }: { releases: ForgeRelease[]; loading: boolean; installed: boolean }) {
  return (
    <Card
      flush
      title={installed ? "In this version" : "What's new"}
      sub={releases.length > 1 ? `Everything since your version, over ${releases.length} releases.` : "From the release notes."}
    >
      {loading ? (
        <Skeleton rows={4} />
      ) : releases.length ? (
        <div className="upd-notes" tabIndex={0} role="region" aria-label="Release notes">
          {releases.map((r) => (
            <Release key={r.version} release={r} />
          ))}
        </div>
      ) : (
        <FEmpty icon={<FileText className="i" />} title="No release notes">
          The update feed has no notes for this version.
        </FEmpty>
      )}
    </Card>
  );
}

function Release({ release: r }: { release: ForgeRelease }) {
  const { about, manual } = splitNotes(r.notes);
  const at = publishedAt(r);
  const url = webUrl(r.url);

  return (
    <article>
      <header>
        <h3 className="mono">{r.version}</h3>
        {at !== null && (
          <span className="xs faint" title={time(at)}>
            published {ago(at)}
          </span>
        )}
        {url && (
          <a href={url} target="_blank" rel="noreferrer noopener" className="xs ml-auto inline-flex items-center gap-1 text-accent hover:underline">
            View on GitHub <ExternalLink className="size-3" />
          </a>
        )}
      </header>
      {about ? <Markdown text={about} className="upd-md" /> : <p className="sm muted">This release was published without a summary of its changes.</p>}
      {manual && (
        <details>
          <summary>
            <ChevronRight className="i" /> Manual install, files and verification
          </summary>
          <Markdown text={manual} className="upd-md" />
        </details>
      )}
    </article>
  );
}
