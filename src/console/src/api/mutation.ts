// Callbacks a domain mutation hook passes through to `useMutation`, so a
// component keeps its toasts and form resets while the request, the key and
// the invalidation live in `src/api/`.

/** Hook-level `onSuccess`/`onError`, run with the mutation's variables. */
export interface MutationCallbacks<TArgs, TResult = void> {
  onSuccess?: (result: TResult, args: TArgs) => void;
  onError?: (error: Error, args: TArgs) => void;
}
