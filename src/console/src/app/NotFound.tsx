import { Link } from "@tanstack/react-router";

import { Card, FEmpty } from "../components/ui/forge";

/** No page at this address, or nothing by the name in it that the user may see. */
export function NotFound() {
  return (
    <Card>
      <FEmpty title="Nothing here" action={<Link to="/" className="btn sm">Overview</Link>}>
        No page or item has this address. It may have been renamed or removed, or you may not have access to it.
      </FEmpty>
    </Card>
  );
}
