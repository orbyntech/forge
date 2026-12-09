// The loading and error states of a list or detail query, in one place.
import type { ReactNode } from "react";

import { ErrorNote, Skeleton } from "./ui";

/** The part of a TanStack query `QueryState` reads. */
interface QueryLike {
  isLoading: boolean;
  error: unknown;
}

/**
 * A failed query shows its `ErrorNote`, a loading one a `Skeleton` of `rows`
 * lines; otherwise the children (the empty state or the list). A failed list
 * never looks empty.
 */
export function QueryState({ q, rows, children }: { q: QueryLike; rows?: number; children: ReactNode }) {
  if (q.error) return <ErrorNote error={q.error} />;
  if (q.isLoading) return <Skeleton rows={rows} />;

  return <>{children}</>;
}
