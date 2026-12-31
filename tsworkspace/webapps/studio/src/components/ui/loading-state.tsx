import { LoaderCircle } from 'lucide-react';
import type { ReactNode } from 'react';

export function PageLoading({ children }: { children: ReactNode }) {
  return (
    <output className="studio-loading">
      <span className="studio-mark" aria-hidden="true">
        <span />
      </span>
      {children}
    </output>
  );
}

export function LoadingStatus({ children }: { children: ReactNode }) {
  return (
    <output className="inline-flex items-center gap-2 text-xs text-muted-foreground">
      <LoaderCircle aria-hidden="true" className="size-4 shrink-0 text-primary motion-safe:animate-spin" />
      {children}
    </output>
  );
}

export function ModelLoading({ namespace, slug }: { namespace: string; slug: string }) {
  return (
    <main className="flex min-h-dvh flex-col">
      <PageLoading>
        Loading {namespace}/{slug}…
      </PageLoading>
    </main>
  );
}
