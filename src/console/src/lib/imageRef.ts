import type { DockerImage } from "../api/dockerResources";

/** An image reference in the parts people look for. */
interface ImageRef {
  /** Registry and folders, such as `ghcr.io/acme`; empty for `redis:7`. */
  path: string;
  /** The last part with its tag, such as `api:1.4.2`; a digest is shortened. */
  name: string;
}

export function splitImage(ref: string): ImageRef {
  const at = ref.indexOf("@");
  const repo = at < 0 ? ref : ref.slice(0, at);
  const digest = at < 0 ? "" : ref.slice(at).replace(/^(@sha256:[0-9a-f]{12})[0-9a-f]+$/i, "$1");
  const slash = repo.lastIndexOf("/");

  return { path: slash < 0 ? "" : repo.slice(0, slash), name: repo.slice(slash + 1) + digest };
}

/**
 * The image a container runs, among its node's images. The container's name
 * comes first: a tag may since have moved to a newer image.
 */
export function imageOf(images: readonly DockerImage[], container: string, ref: string): DockerImage | undefined {
  return (
    images.find((i) => i.used_by.includes(container)) ??
    images.find((i) => i.tags.includes(ref) || i.tags.includes(`${ref}:latest`) || i.digests.includes(ref)) ??
    images.find((i) => i.full_id === ref || i.id === ref.replace(/^sha256:/, "").slice(0, 12))
  );
}
