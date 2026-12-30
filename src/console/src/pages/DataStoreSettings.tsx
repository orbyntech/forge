import { useMyCapabilities } from "../api/access";
import { ApiError } from "../api/client";
import { useDataStore } from "../api/datastore";
import { useCrumbs } from "../app/crumbs";
import { DataStorePanel } from "../components/datastore/DataStorePanel";
import { SettingsTabs } from "../components/SettingsTabs";
import { ErrorNote, Skeleton } from "../components/ui";
import { Card, PageHead } from "../components/ui/forge";

/** The database behind Forge: its size, what it holds, and clearing old history (D-358). */
export function DataStoreSettings() {
  useCrumbs([{ label: "Settings", to: "/settings" }, { label: "Data store" }]);
  const q = useDataStore();
  const caps = useMyCapabilities().data;
  const status = q.error instanceof ApiError ? q.error.status : undefined;
  return (
    <>
      <PageHead title="Settings" sub="Settings of this Forge server. Your own account and preferences are under Profile." />
      <SettingsTabs />
      {q.data ? (
        <DataStorePanel view={q.data} canEdit={caps?.forge_updates === true} refreshing={q.isFetching} />
      ) : (
        <Card flush title="Data store">
          {status === 403 ? (
            <p className="p-4 text-sm-dense text-muted">Only platform administrators can see the data store.</p>
          ) : q.isError ? (
            <ErrorNote error={q.error} />
          ) : (
            <Skeleton rows={6} />
          )}
        </Card>
      )}
    </>
  );
}
