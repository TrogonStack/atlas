import type { LucideIcon } from 'lucide-react';
import type * as React from 'react';
import { cn } from '@/lib/utils';

type EmptyStateProps = {
  icon: LucideIcon;
  title: string;
  children?: React.ReactNode;
  action?: React.ReactNode;
  className?: string;
};

function EmptyDiagram({ icon: Icon }: { icon: LucideIcon }) {
  return (
    <div aria-hidden className="relative grid h-26 w-64 max-w-full place-items-center text-primary">
      <div className="absolute inset-0 bg-[radial-gradient(var(--input)_0.8px,transparent_1px)] bg-size-[12px_12px] bg-center [mask-image:radial-gradient(ellipse_closest-side,black_35%,transparent)]" />
      <svg viewBox="0 0 256 104" fill="none" className="absolute w-full" strokeWidth="1.5">
        <g stroke="currentColor" strokeOpacity=".3">
          <path d="M48 26h15a10 10 0 0 1 10 10v6a10 10 0 0 0 10 10h90a10 10 0 0 1 10 10v6a10 10 0 0 0 10 10h15" />
          <path
            d="M36 72h27a10 10 0 0 0 10-10 10 10 0 0 1 10-10m90 0a10 10 0 0 0 10-10 10 10 0 0 1 10-10h27"
            strokeDasharray="3 3"
          />
        </g>
        <g className="fill-accent" stroke="currentColor" strokeOpacity=".55">
          <rect x="37" y="20" width="12" height="12" rx="3.5" />
          <rect x="207" y="72" width="12" height="12" rx="3.5" />
          <circle cx="32" cy="72" r="4" />
          <circle cx="224" cy="32" r="4" />
        </g>
      </svg>
      <div className="relative grid size-15 place-items-center rounded-2xl border border-primary/20 bg-card shadow-[0_3px_0_var(--accent),0_4px_0_var(--input),0_8px_16px_-4px_var(--border)]">
        <Icon className="size-7" strokeWidth={1.65} />
      </div>
    </div>
  );
}

export function EmptyState({ icon: Icon, title, children, action, className }: EmptyStateProps) {
  return (
    <div
      data-slot="empty-state"
      className={cn('flex max-w-sm flex-col items-center gap-3 text-center wrap-anywhere', className)}
    >
      <div className="flex size-11 items-center justify-center rounded-xl border border-primary/15 bg-accent text-primary">
        <Icon className="size-5" aria-hidden="true" />
      </div>
      <div className="flex flex-col gap-1">
        <p className="text-sm font-semibold text-foreground">{title}</p>
        {children ? <p className="text-xs leading-relaxed text-muted-foreground">{children}</p> : null}
      </div>
      {action}
    </div>
  );
}

export function BoardEmptyState(props: EmptyStateProps) {
  return (
    <div className="pointer-events-none absolute inset-0 flex items-center justify-center px-4 py-2 sm:p-6">
      <EmptyState
        {...props}
        className={cn(
          'pointer-events-auto rounded-xl border border-border bg-card/95 p-4 shadow-sm sm:px-8 sm:py-6',
          props.className,
        )}
      />
    </div>
  );
}

export function PageEmptyState({ icon, title, children, action, className }: EmptyStateProps) {
  return (
    <div className="flex flex-1 items-center justify-center">
      <div
        data-slot="empty-state"
        className={cn(
          'flex w-full max-w-md flex-col items-center gap-2 text-center text-balance wrap-anywhere',
          className,
        )}
      >
        <EmptyDiagram icon={icon} />
        <h2 className="text-lg font-semibold tracking-tight">{title}</h2>
        {children && <p className="max-w-sm text-sm leading-relaxed text-muted-foreground">{children}</p>}
        {action && <div className="mt-2">{action}</div>}
      </div>
    </div>
  );
}
