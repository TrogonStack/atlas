// The canvas's top-right corner, owned by one flex row instead of by whoever
// renders there last.
//
// ModelShell put the validator summary at `absolute right-2 top-2`, and every
// board that wanted a control put it at `absolute top-3 right-3`: two
// stacking contexts anchored to the same corner, so the sequence board's
// read-model filter rendered straight on top of the summary's counts. Boards
// now render through BoardTopRight into the single row below, where a new
// control pushes its neighbours aside instead of covering them.
//
// The view switcher shares that row from the left. A breakpoint used to drop
// the corner a full row below it on anything narrower than `lg`, which left
// the summary floating mid-canvas on screens that had room for both.

import { createContext, useContext, useState } from 'react';
import { createPortal } from 'react-dom';
import { cn } from '@/lib/utils';

const TopRightHost = createContext<HTMLElement | null>(null);

export function BoardTopRightHost({
  corner,
  switcher,
  inline = false,
  children,
}: {
  corner: React.ReactNode;
  switcher?: React.ReactNode;
  /** Reserve the full wrapped toolbar height for views with fixed content at the top. */
  inline?: boolean;
  children: React.ReactNode;
}) {
  const [host, setHost] = useState<HTMLDivElement | null>(null);
  return (
    <TopRightHost.Provider value={host}>
      {/* The row itself lets pointer events through, so the canvas stays draggable between the two ends. */}
      <div
        data-testid="board-toolbar"
        className={cn(
          'pointer-events-none z-10 flex flex-wrap items-start justify-between gap-2',
          inline ? 'shrink-0 bg-background p-2' : 'absolute inset-x-2 top-2',
        )}
      >
        {switcher && <div className="pointer-events-auto max-w-full shrink-0 overflow-x-auto">{switcher}</div>}
        {/* Wraps under itself, right-aligned, once the controls outgrow the space left by the switcher. */}
        <div
          ref={setHost}
          data-testid="board-top-right"
          className="pointer-events-none flex min-w-0 flex-auto flex-wrap items-start justify-end gap-2 [&>*]:pointer-events-auto [&>*]:max-w-full [&>*]:overflow-x-auto"
        >
          {/* Portaled controls append after this node, so the summary is ordered back to the corner. */}
          <div className="order-last empty:hidden">{corner}</div>
        </div>
      </div>
      <div className="relative min-h-0 flex-1">{children}</div>
    </TopRightHost.Provider>
  );
}

export function BoardTopRight({ children }: { children: React.ReactNode }) {
  const host = useContext(TopRightHost);
  // A board rendered on its own (no shell) still needs the corner it used to own.
  if (!host) return <div className="absolute right-3 top-3 z-10 flex items-start gap-2">{children}</div>;
  return createPortal(children, host);
}
