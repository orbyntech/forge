import { Input } from "../ui";
import { ImageVersionPicker } from "./ImageVersionPicker";

/** An image reference typed freely, with "Choose version" beside it once the environment is known. */
export function ImageInput({ id, image, onChange, environment, invalid = false }: { id: string; image: string; onChange: (image: string) => void; /** Whose registry logins list the versions. */ environment?: string; invalid?: boolean }) {
  return (
    <div className="flex flex-wrap items-center gap-2 sm:flex-nowrap">
      <Input id={id} required aria-invalid={invalid || undefined} className={`min-w-0 font-mono ${invalid ? "border-bad" : ""}`} value={image} onChange={(e) => onChange(e.target.value.trim())} placeholder="ghcr.io/acme/api:1.4.2" spellCheck={false} />
      {environment && <ImageVersionPicker environment={environment} image={invalid ? "" : image.trim()} onPick={onChange} />}
    </div>
  );
}
