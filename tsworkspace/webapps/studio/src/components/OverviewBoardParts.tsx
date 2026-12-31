import { Boxes, Map as MapIcon, Waypoints } from 'lucide-react';
import type { ReactNode } from 'react';
import { PageEmptyState } from '@/components/ui/empty-state';

const codeClass = 'rounded-md border border-border bg-background px-1 py-0.5 text-xs whitespace-nowrap text-foreground';

export const overviewViews = {
  models: {
    label: 'Models',
    icon: Boxes,
    title: 'No event models yet',
    manifests: (
      <>
        an <code className={codeClass}>EventModel</code> manifest
      </>
    ),
  },
  chart: {
    label: 'Domain chart',
    icon: Waypoints,
    title: 'No domains mapped yet',
    manifests: (
      <>
        <code className={codeClass}>Domain</code> and <code className={codeClass}>Subdomain</code> manifests
      </>
    ),
  },
  contexts: {
    label: 'Contexts',
    icon: MapIcon,
    title: 'No bounded contexts yet',
    manifests: (
      <>
        a <code className={codeClass}>BoundedContext</code> manifest
      </>
    ),
  },
};

export function OverviewEmptyState({ view }: { view: keyof typeof overviewViews }) {
  const { icon, title, manifests } = overviewViews[view];
  return (
    <PageEmptyState icon={icon} title={title}>
      Ask an agent to add {manifests} with <code className={codeClass}>trogon-atlas apply</code>.
    </PageEmptyState>
  );
}

export function OverviewLegend({ children }: { children: ReactNode }) {
  return (
    <div className="absolute right-3 bottom-3 flex max-w-[calc(100%-4rem)] flex-col gap-1 rounded-lg border border-border bg-card/95 px-3 py-2 text-xs shadow-xs">
      {children}
    </div>
  );
}
