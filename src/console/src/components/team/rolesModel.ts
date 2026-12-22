// What each built-in role may do, from the server's access catalog
// (`GET /access/catalog`), never a copy of the Cedar schema.
import type { CatalogAction } from "../../api/accessControl";

/** How many of the catalog's actions `role` holds. */
export const heldBy = (actions: CatalogAction[], role: string) => actions.filter((a) => a.roles.includes(role)).length;
