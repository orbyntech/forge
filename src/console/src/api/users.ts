import { useMutation } from "@tanstack/react-query";

import { api } from "./client";
import type { User } from "./types";

/** The name a user signs in with: username, else email. */
export const loginOf = (u: Pick<User, "id" | "username" | "email">) => u.username ?? u.email ?? u.id.slice(0, 8);

/** Removes every passkey of a user. */
export const useClearPasskeys = () =>
  useMutation({ mutationFn: (id: string) => api<{ removed?: number }>("DELETE", `/api/v1/users/${encodeURIComponent(id)}/passkeys`) });
