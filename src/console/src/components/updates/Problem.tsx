import { TriangleAlert } from "lucide-react";

import { ApiError } from "../../api/client";
import { errorText } from "../../app/toast";

/** An error for display: the server's detail, and whether it is a "nothing to do" conflict. */
export function Problem({ error, warn }: { error: unknown; warn?: boolean }) {
  if (!error) return null;
  const soft = warn || (error instanceof ApiError && (error.status === 409 || error.code === "step_up_required"));
  return (
    <p role="alert" className={`flex items-start gap-1.5 rounded-md px-2.5 py-1.5 text-xs ${soft ? "bg-warn-soft text-warn" : "bg-bad-soft text-bad"}`}>
      <TriangleAlert className="mt-px size-3.5 shrink-0" />
      <span className="min-w-0 break-words">{error instanceof ApiError && error.code === "step_up_required" ? `Not verified: ${error.message}` : errorText(error)}</span>
    </p>
  );
}
