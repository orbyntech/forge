// The image versions of a compose template: finds the images whose tag is
// written out, and replaces one tag without touching the rest of the text.
import { tagOf, withTag } from "./imageRef";

/** One service's `image:` with a literal tag. */
interface ComposeImage {
  service: string;
  image: string;
  /** Index of its line; a replaced tag never moves it. */
  line: number;
}

/** `image: "postgres:17" # why`: what comes before, the quote, the reference, what comes after. */
const IMAGE = /^(\s*image:\s+)(["']?)([^"'\s]+)\2(\s*|\s+#.*)$/;
const indentOf = (line: string) => line.length - line.trimStart().length;

/**
 * The images of the services in `compose`, in order. Left out: images
 * without a tag, pinned by digest, or filled from a `${VAR}`. Only direct
 * `image:` keys of a service count, so text in a script or label does not.
 */
export function literalImages(compose: string): ComposeImage[] {
  const out: ComposeImage[] = [];
  let inServices = false;
  let service = "";
  let serviceIndent = -1;
  let keyIndent = -1;

  compose.split("\n").forEach((line, i) => {
    if (!line.trim() || line.trimStart().startsWith("#")) return;
    const indent = indentOf(line);

    if (indent === 0) {
      inServices = /^(["']?)services\1:\s*(#.*)?$/.test(line);
      serviceIndent = keyIndent = -1;
      return;
    }
    if (!inServices) return;
    if (serviceIndent < 0) serviceIndent = indent;
    if (indent <= serviceIndent) {
      service = /^\s*(["']?)([^"':]+)\1:/.exec(line)?.[2] ?? "";
      keyIndent = -1;
      return;
    }
    if (keyIndent < 0) keyIndent = indent;
    const image = indent === keyIndent ? IMAGE.exec(line)?.[3] : undefined;
    if (image && !/[@$]/.test(image) && tagOf(image)) out.push({ service, image, line: i });
  });
  return out;
}

/** `compose` with other tags for the images on the given lines; quotes, comments and indentation stay. */
export function withImageTags(compose: string, tags: Readonly<Record<number, string>>): string {
  return compose
    .split("\n")
    .map((line, i) => {
      const tag = tags[i];
      return tag === undefined ? line : line.replace(IMAGE, (_all, before: string, quote: string, image: string, after: string) => `${before}${quote}${withTag(image, tag)}${quote}${after}`);
    })
    .join("\n");
}
