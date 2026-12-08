// Contains a render error to one part of the page: a tab panel, the terminal
// dock or a drawer. The rest of the console keeps working.
import { Component, type ReactNode } from "react";

import { isChunkError, reloadForNewBuild } from "../app/staleBuild";
import { errorText } from "../lib/errors";

interface Props {
  /** What failed, in words: "the Files tab", "the terminal dock". */
  label: string;
  /** A new value clears the error, e.g. the tab id. */
  resetKey?: unknown;
  children: ReactNode;
}

interface State {
  error: unknown;
  key: unknown;
}

/** A render error in `children` shows a short note with Try again instead of taking down the route. */
export class Boundary extends Component<Props, State> {
  state: State = { error: null, key: this.props.resetKey };

  static getDerivedStateFromError(error: unknown): Partial<State> {
    return { error };
  }

  static getDerivedStateFromProps(props: Props, state: State): Partial<State> | null {
    return props.resetKey !== state.key ? { error: null, key: props.resetKey } : null;
  }

  componentDidCatch(error: unknown) {
    // A stale build fails to load a chunk: reload once, as the route error does.
    if (isChunkError(error)) reloadForNewBuild();
  }

  render() {
    if (!this.state.error) return this.props.children;

    return (
      <div role="alert" className="m-3 flex flex-wrap items-center gap-2 rounded-md bg-bad-soft px-3 py-2 text-xs text-bad">
        <span className="min-w-0 break-words">
          Something went wrong in {this.props.label}: {errorText(this.state.error)}
        </span>
        <button type="button" className="ml-auto rounded px-2 py-0.5 font-medium underline-offset-2 hover:underline focus-visible:outline-2 focus-visible:outline-accent" onClick={() => this.setState({ error: null })}>
          Try again
        </button>
      </div>
    );
  }
}
