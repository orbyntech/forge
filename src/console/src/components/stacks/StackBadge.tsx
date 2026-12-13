import type { Service } from "../../api/types";

/** Services registered from a compose stack; the services API refuses changes to them (409). */
export const isStackService = (a: Pick<Service, "runtime"> | null | undefined) => a?.runtime === "compose-service";

