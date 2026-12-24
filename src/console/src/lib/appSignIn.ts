/**
 * The app sign-in to return to after a step-up, or `undefined` when `next`
 * is anything else: the page must not send people to another address.
 */
export function appSignInPath(next: string): string | undefined {
  return next.startsWith("/oauth/authorize?") ? next : undefined;
}
