import { useMyCapabilities } from "../api/access";
import { useBranding } from "../api/branding";
import { useCrumbs } from "../app/crumbs";
import { BrandingForm } from "../components/branding/BrandingForm";
import { SettingsTabs } from "../components/SettingsTabs";
import { Card, PageHead } from "../components/ui/forge";

/** The console's own name, titles and logo (D-299). */
export function BrandingSettings() {
  useCrumbs([{ label: "Settings", to: "/settings" }, { label: "Branding" }]);
  const branding = useBranding();
  const caps = useMyCapabilities().data;
  return (
    <>
      <PageHead title="Settings" sub="Settings of this Forge server. Your own account and preferences are under Profile." />
      <SettingsTabs />
      {caps && !caps.platform_settings ? (
        <Card flush title="Branding">
          <p className="p-4 text-sm-dense text-muted">Only platform administrators can change the branding.</p>
        </Card>
      ) : (
        <BrandingForm key={JSON.stringify(branding)} branding={branding} />
      )}
    </>
  );
}
