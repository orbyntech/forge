import type { ServiceInput } from "../../api/types";
import { Input } from "../ui";
import { ImageInput } from "../versions/ImageInput";
import { FormField, Grid } from "./parts";

/** Container: the image reference and overrides of its CMD and ENTRYPOINT. */
export function ImageSection({ value, set, environmentId }: { value: ServiceInput; set: (p: Partial<ServiceInput>) => void; /** Whose registry logins list the image's versions. */ environmentId?: string }) {
  const bad = /\s/.test(value.image.trim());
  return (
    <Grid>
      <FormField wide label="Image" error={bad ? "No spaces in an image reference." : undefined} hint="registry/name:tag, for example nginx:1.27-alpine or ghcr.io/acme/api:1.4.2. Pin a tag; latest changes under you.">
        {(id, invalid) => (
          <ImageInput id={id} image={value.image} onChange={(image) => set({ image })} environment={environmentId} invalid={invalid} />
        )}
      </FormField>
      <FormField label="Command" hint="Overrides the image's CMD (run with /bin/sh -c).">
        {(id) => <Input id={id} className="font-mono" value={value.command} onChange={(e) => set({ command: e.target.value })} placeholder="Image default" spellCheck={false} />}
      </FormField>
      <FormField label="Entrypoint" hint="Overrides the image's ENTRYPOINT (words separated by spaces).">
        {(id) => <Input id={id} className="font-mono" value={value.entrypoint} onChange={(e) => set({ entrypoint: e.target.value })} placeholder="Image default" spellCheck={false} />}
      </FormField>
    </Grid>
  );
}
