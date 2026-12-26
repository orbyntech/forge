import { ListFilter } from "lucide-react";
import { useState } from "react";

import { useImageVersions, useRefreshImageVersions } from "../../api/packageVersions";
import { errorText } from "../../app/toast";
import { tagOf, withTag } from "../../lib/imageRef";
import { Button, Select, useDebounced } from "../ui";
import { type PickerOption, VersionPicker } from "./VersionPicker";

/**
 * "Choose version" beside an image field: lists the versions the image's
 * registry has and replaces only the tag. Nothing is asked before it opens.
 */
export function ImageVersionPicker({ environment, image, onPick, template }: { environment: string; image: string; onPick: (image: string) => void; /** The tag a template came with: always offered, and what stays without a list. */ template?: string }) {
  const [open, setOpen] = useState(false);
  const [search, setSearch] = useState("");
  const [prerelease, setPrerelease] = useState(false);
  /** The flavour chosen here; until then the server follows the current tag. */
  const [variant, setVariant] = useState<string>();
  const q = useDebounced(search.trim(), 250);
  const found = useImageVersions({ environment, image, q, variant, prerelease }, open && !!image);
  const refresh = useRefreshImageVersions();
  const pages = found.data?.pages ?? [];
  const page = pages[0];
  const tag = tagOf(image);
  const listed = pages.flatMap((p) => p.versions).map((v): PickerOption => ({ key: v.version, label: v.version, group: v.line || "Other tags", version: v }));
  // A tag such as `17-alpine` is no exact version, so the list leaves it out.
  const own = template ?? tag;
  const kept: PickerOption[] =
    own && own.includes(q) && !listed.some((o) => o.key === own) ? [{ key: own, label: own, group: template === undefined ? "Now" : "From the template", hint: "Follows whatever its registry publishes under this tag" }] : [];

  return (
    <VersionPicker
      open={open}
      onOpenChange={(o) => {
        setOpen(o);
        if (!o) return;
        setSearch("");
        setVariant(undefined);
      }}
      trigger={
        <Button className="h-8 shrink-0" disabled={!image} title={image ? "List the versions its registry has" : "Enter an image first"}>
          <ListFilter className="size-4" /> Choose version
        </Button>
      }
      options={[...kept, ...listed]}
      selected={tag || undefined}
      onPick={(o) => onPick(withTag(image, o.key))}
      search={search}
      onSearch={setSearch}
      prerelease={prerelease}
      onPrerelease={setPrerelease}
      checkedAt={page?.checked_at ?? null}
      stale={page?.stale ?? false}
      sourceError={page?.error ?? null}
      failure={found.error}
      without={template === undefined ? "Type the tag yourself instead." : `Without a list the template's version, ${template}, is used.`}
      loading={found.isPending}
      total={page?.total ?? 0}
      onMore={found.hasNextPage ? () => void found.fetchNextPage() : undefined}
      loadingMore={found.isFetchingNextPage}
      onRefresh={() => refresh.mutate({ environment, image })}
      refreshing={refresh.isPending}
      note={refresh.error ? errorText(refresh.error) : undefined}
      extra={
        page &&
        page.variants.length > 1 && (
          <Select aria-label="Image flavour" className="w-40" value={`v:${variant ?? page.variant}`} onChange={(e) => setVariant(e.target.value.slice(2))}>
            {page.variants.map((v) => (
              <option key={v} value={`v:${v}`}>
                {v || "Plain image"}
              </option>
            ))}
          </Select>
        )
      }
    />
  );
}
