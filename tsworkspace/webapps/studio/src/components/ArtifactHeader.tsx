import { ChevronDown, Layers } from 'lucide-react';
import { type ReactNode, useId, useState } from 'react';
import { Button } from '@/components/ui/button';

/** Both offline viewers keep provenance available without taking a permanent row from the board. */
export function ArtifactHeader({
  title,
  onInspect,
  label,
  summary,
  children,
  actions,
}: {
  title: string;
  onInspect?: () => void;
  label: 'Review' | 'Snapshot';
  summary: ReactNode;
  children: ReactNode;
  actions?: ReactNode;
}) {
  const [expanded, setExpanded] = useState(false);
  const detailsId = useId();
  return (
    <header className="shrink-0 border-b border-border bg-card px-2 py-1.5 sm:px-4 sm:py-2">
      <div className="flex items-center gap-2 sm:gap-3">
        <Layers aria-hidden className="hidden size-5 shrink-0 text-primary sm:block" />
        <h1 className="min-w-0 flex-1 truncate text-sm font-semibold tracking-tight sm:text-base" title={title}>
          {onInspect ? (
            <button
              type="button"
              className="max-w-full truncate align-top hover:text-primary hover:underline"
              title="Inspect Event Model members"
              onClick={onInspect}
            >
              {title}
            </button>
          ) : (
            title
          )}
        </h1>
        {summary}
        <Button
          type="button"
          variant="ghost"
          size="sm"
          aria-label={`${label} details`}
          aria-expanded={expanded}
          aria-controls={detailsId}
          onClick={() => setExpanded(!expanded)}
          className="group h-10 min-w-10 shrink-0 gap-1 px-2 text-muted-foreground sm:h-9"
        >
          {label === 'Snapshot' ? 'Snapshot' : <span className="max-sm:sr-only">Details</span>}
          <ChevronDown aria-hidden className="group-aria-expanded:rotate-180" />
        </Button>
      </div>
      <div id={detailsId} hidden={!expanded} className="mt-2 max-h-[35dvh] overflow-y-auto border-t border-border py-2">
        <dl className="grid grid-cols-[auto_minmax(0,1fr)] gap-x-3 gap-y-1 text-xs text-muted-foreground [&_dd]:font-mono [&_dd]:wrap-anywhere [&_dd]:text-foreground">
          {children}
        </dl>
        {actions && <div className="mt-3 flex flex-wrap gap-2">{actions}</div>}
      </div>
    </header>
  );
}
