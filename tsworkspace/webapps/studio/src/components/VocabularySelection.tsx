import { Bookmark, Download, SquareCode, X } from 'lucide-react';
import { useEffect, useId, useRef, useState } from 'react';
import { CopyContextButton } from '@/components/CopyContextButton';
import { Button } from '@/components/ui/button';
import { exploreVocabularies } from '@/lib/api';
import { download } from '@/lib/download';
import type { OntologyReport, OntologyVocabularyScore } from '@/lib/ontology-explorer';

type SelectionOutput = Pick<OntologyReport, 'turtle' | 'basketJson'>;

export function VocabularySelection({
  selected,
  scores,
  description,
  sample,
  branch,
  checkingSavedTerms,
  remove,
  clear,
}: {
  selected: string[];
  scores: OntologyVocabularyScore[];
  description: string;
  sample: string;
  branch?: string;
  checkingSavedTerms: boolean;
  remove: (id: string) => void;
  clear: () => void;
}) {
  const previewId = useId();
  const active = useRef<AbortController | null>(null);
  const [output, setOutput] = useState<SelectionOutput | null>(null);
  const [preview, setPreview] = useState(false);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState('');
  useEffect(() => () => active.current?.abort(), []);
  const groups = new Map<string, string[]>();
  for (const id of selected) {
    const prefix = id.split(':', 1)[0];
    const group = groups.get(prefix) ?? [];
    group.push(id);
    groups.set(prefix, group);
  }
  async function exportTerms(action: 'preview' | 'turtle' | 'basketJson') {
    if (active.current) return;
    const controller = new AbortController();
    active.current = controller;
    setPending(true);
    setError('');
    try {
      const report =
        output ??
        (await exploreVocabularies(
          { selectedTerms: selected, description, ...(sample ? { sample } : {}) },
          { signal: controller.signal, branch },
        ));
      if (controller.signal.aborted) return;
      if (!report.turtle || !report.basketJson) throw new Error('Atlas returned an empty selection export.');
      setOutput({ turtle: report.turtle, basketJson: report.basketJson });
      if (action === 'preview') setPreview(true);
      if (action === 'turtle') download('vocabulary-selection.ttl', report.turtle, 'text/turtle');
      if (action === 'basketJson') download('vocabulary-selection.json', report.basketJson, 'application/json');
    } catch (cause) {
      if (!controller.signal.aborted) setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      if (!controller.signal.aborted) {
        active.current = null;
        setPending(false);
      }
    }
  }
  if (selected.length === 0) {
    return (
      <section aria-label="Selection">
        <details className="rounded-lg border border-border bg-card px-4 py-2.5 text-sm">
          <summary className="w-fit cursor-pointer rounded font-medium text-muted-foreground">
            Selected terms (0)
          </summary>
          <p className="pt-2 text-muted-foreground">
            Choose terms in a vocabulary or an idea report to export them as Turtle or JSON.
          </p>
        </details>
      </section>
    );
  }
  return (
    <section
      aria-label="Selection"
      className="flex min-w-0 flex-col gap-4 rounded-xl border border-primary/30 bg-card px-4 py-4 shadow-xs sm:px-5"
    >
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-primary/20 pb-3">
        <h2 className="flex items-center gap-2 text-base font-semibold tracking-tight">
          <Bookmark aria-hidden="true" className="size-4 text-primary" /> Selected terms ({selected.length})
        </h2>
        <span className="mr-auto text-xs text-muted-foreground">
          {groups.size} {groups.size === 1 ? 'vocabulary' : 'vocabularies'}
        </span>
        <Button size="sm" variant="ghost" onClick={clear}>
          Clear selection
        </Button>
      </div>
      <div className="flex max-h-48 flex-wrap gap-x-6 gap-y-3 overflow-y-auto">
        {[...groups].map(([prefix, ids]) => (
          <div key={prefix} className="flex min-w-0 flex-col gap-1">
            <h3 className="text-xs font-semibold text-muted-foreground">
              {scores.find((score) => score.prefix === prefix)?.name ?? prefix}
            </h3>
            <ul className="flex flex-wrap gap-1.5">
              {ids.map((id) => (
                <li key={id}>
                  <Button size="sm" variant="secondary" aria-label={`Remove ${id}`} onClick={() => remove(id)}>
                    <span className="break-all font-mono text-xs">{id}</span>
                    <X aria-hidden="true" />
                  </Button>
                </li>
              ))}
            </ul>
          </div>
        ))}
      </div>
      <div className="flex flex-wrap gap-2">
        <Button
          size="sm"
          variant="outline"
          disabled={pending || checkingSavedTerms}
          onClick={() => (preview ? setPreview(false) : void exportTerms('preview'))}
        >
          <SquareCode aria-hidden="true" /> {preview ? 'Hide exports' : 'Preview exports'}
        </Button>
        <Button
          size="sm"
          variant="outline"
          disabled={pending || checkingSavedTerms}
          onClick={() => void exportTerms('turtle')}
        >
          <Download aria-hidden="true" /> Download Turtle
        </Button>
        <Button
          size="sm"
          variant="outline"
          disabled={pending || checkingSavedTerms}
          onClick={() => void exportTerms('basketJson')}
        >
          <Download aria-hidden="true" /> Download JSON
        </Button>
      </div>
      {pending && <output className="text-xs">Preparing selection…</output>}
      {error && (
        <p role="alert" className="text-sm text-(--vocabulary-error)">
          {error}
        </p>
      )}
      {preview && output && (
        <div className="grid min-w-0 gap-4 lg:grid-cols-2">
          {(['turtle', 'basketJson'] as const).map((key) => {
            const title = key === 'turtle' ? 'Turtle' : 'JSON';
            return (
              <div key={key} className="flex min-w-0 flex-col gap-2">
                <div className="flex items-center justify-between gap-2">
                  <h3 className="text-sm font-semibold">{title}</h3>
                  <CopyContextButton
                    getText={() => output[key]}
                    manualCopyTargetId={`${previewId}-${key}`}
                    label={`Copy ${title}`}
                    className="w-auto"
                  />
                </div>
                <pre
                  id={`${previewId}-${key}`}
                  className="max-h-72 overflow-auto whitespace-pre-wrap break-all rounded-lg bg-slate-950 p-3 text-xs text-slate-100"
                >
                  {output[key]}
                </pre>
              </div>
            );
          })}
        </div>
      )}
    </section>
  );
}
