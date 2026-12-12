import { useCallback, useEffect, useRef, useState } from 'react';
import { ApiStatusError, type FetchOptions, UnauthenticatedError } from '@/lib/api';
import { readAsOfFromUrl, readBranchFromUrl } from '@/lib/branch';

export interface ReadFailure {
  kind: 'unsupported' | 'not-found' | 'forbidden' | 'unauthenticated' | 'as-of' | 'failed';
  message: string;
}

export type ReadState<T> =
  | { phase: 'loading' }
  | { phase: 'ready'; data: T }
  | { phase: 'failed'; failure: ReadFailure };

/**
 * Sorts a thrown value into what the page should say about it. The status is
 * what separates "this server has no decision logs" from "the server is down":
 * only the first is a stable fact about the deployment.
 */
export function classifyFailure(error: unknown): ReadFailure {
  const message = error instanceof Error ? error.message : String(error);
  if (error instanceof UnauthenticatedError) return { kind: 'unauthenticated', message };
  if (error instanceof ApiStatusError) {
    if (error.status === 501) return { kind: 'unsupported', message };
    if (error.status === 404) return { kind: 'not-found', message };
    if (error.status === 403) return { kind: 'forbidden', message };
  }
  return { kind: 'failed', message };
}

const AS_OF_FAILURE: ReadFailure = {
  kind: 'as-of',
  message: 'Decision logs are read from the current state of a branch and cannot be shown as of a past changeset.',
};

/**
 * Runs one abortable read and re-runs it when `key` changes or `reload` is
 * called. The previous result is dropped when the key changes: a stale page
 * under new filters would present old data as the answer to the new question.
 */
export function useDecisionLogRead<T>(
  load: (opts: FetchOptions) => Promise<T>,
  key: string,
  enabled = true,
): [ReadState<T>, () => void, string | undefined] {
  const branch = readBranchFromUrl();
  const asOf = readAsOfFromUrl();
  const [state, setState] = useState<ReadState<T>>({ phase: 'loading' });
  const [generation, setGeneration] = useState(0);
  const latest = useRef(load);
  latest.current = load;

  useEffect(() => {
    // Both are deliberate triggers: `key` identifies the request and
    // `generation` is the manual refresh.
    void key;
    void generation;
    if (asOf) {
      setState({ phase: 'failed', failure: AS_OF_FAILURE });
      return;
    }
    if (!enabled) return;
    const controller = new AbortController();
    setState({ phase: 'loading' });
    latest.current({ signal: controller.signal, branch }).then(
      (data) => {
        if (!controller.signal.aborted) setState({ phase: 'ready', data });
      },
      (error: unknown) => {
        if (controller.signal.aborted || (error as Error)?.name === 'AbortError') return;
        setState({ phase: 'failed', failure: classifyFailure(error) });
      },
    );
    return () => controller.abort();
  }, [key, generation, branch, asOf, enabled]);

  const reload = useCallback(() => setGeneration((n) => n + 1), []);
  return [state, reload, branch];
}
