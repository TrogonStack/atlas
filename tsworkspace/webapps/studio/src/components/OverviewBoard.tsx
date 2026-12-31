import { Dialog } from '@base-ui/react/dialog';
import { useMediaQuery } from '@base-ui/react/unstable-use-media-query';
import { useHotkey } from '@tanstack/react-hotkeys';
import { ReactFlowProvider } from '@xyflow/react';
import { lazy, Suspense, useState, type ReactNode } from 'react';
import type { Selection } from '@/components/canvas/Board';
import { ContextMapBoard } from '@/components/canvas/ContextMapBoard';
import { DomainChartBoard } from '@/components/canvas/DomainChartBoard';
import { FitBoardOnResize } from '@/components/canvas/FitBoardOnResize';
import { ErrorBoundary } from '@/components/ErrorBoundary';
import { IssuesProvider } from '@/components/IssuesProvider';
import { PageLoading } from '@/components/ui/loading-state';
import type { IssueIndex } from '@/lib/issues';
import type { Model } from '@/lib/model';

const Inspector = lazy(() => import('@/components/Inspector').then((m) => ({ default: m.Inspector })));
const EdgeInspector = lazy(() => import('@/components/EdgeInspector').then((m) => ({ default: m.EdgeInspector })));

function InspectorPanel({ children, onClose }: { children: ReactNode; onClose: () => void }) {
  const compact = useMediaQuery('(width < 48rem)', { noSsr: true });
  useHotkey('Escape', onClose, { enabled: !compact });
  const content = <Suspense fallback={<PageLoading>Opening inspector…</PageLoading>}>{children}</Suspense>;
  if (!compact) {
    return <div className="flex w-120 max-w-[44%] shrink-0 flex-col [&>aside]:w-full">{content}</div>;
  }
  return (
    <Dialog.Root
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
    >
      <Dialog.Portal>
        <Dialog.Backdrop className="fixed inset-0 z-30 bg-black/25" />
        <Dialog.Popup className="fixed inset-y-0 right-0 z-40 flex w-120 max-w-[calc(100vw-3rem)] flex-col bg-card shadow-xl outline-none">
          <Dialog.Title className="sr-only">Inspector</Dialog.Title>
          {content}
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

export function OverviewBoard({
  view,
  model,
  issues,
}: {
  view: 'chart' | 'contexts';
  model: Model;
  issues: IssueIndex;
}) {
  const [selection, setSelection] = useState<Selection>();
  const select = (key?: string) => setSelection(key ? { type: 'entity', key } : undefined);
  const close = () => setSelection(undefined);
  const entity = selection?.type === 'entity' ? model.byKey.get(selection.key) : undefined;
  const Board = view === 'chart' ? DomainChartBoard : ContextMapBoard;
  return (
    <section className="relative min-h-0 flex-1">
      <div className="absolute inset-0 flex">
        <div className="min-w-0 flex-1">
          <ReactFlowProvider>
            <ErrorBoundary>
              <FitBoardOnResize />
              <IssuesProvider issues={issues}>
                <Board
                  model={model}
                  selections={selection ? [selection] : []}
                  onSelect={(key) => select(key === entity?.key ? undefined : key)}
                  onSelectEdge={(edge) =>
                    setSelection(
                      selection?.type === 'edge' && selection.id === edge.id ? undefined : { type: 'edge', ...edge },
                    )
                  }
                />
              </IssuesProvider>
            </ErrorBoundary>
          </ReactFlowProvider>
        </div>
        {selection?.type === 'edge' ? (
          <InspectorPanel onClose={close}>
            <EdgeInspector edge={selection.data} onSelect={select} onClose={close} />
          </InspectorPanel>
        ) : entity ? (
          <InspectorPanel onClose={close}>
            <Inspector
              key={entity.key}
              model={model}
              entity={entity}
              issues={issues}
              onSelect={select}
              onClose={close}
            />
          </InspectorPanel>
        ) : null}
      </div>
    </section>
  );
}
