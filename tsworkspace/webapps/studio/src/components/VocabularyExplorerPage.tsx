import { ArrowLeft, Download, Layers3, ListFilter, Search } from 'lucide-react';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { VocabularyDirectory, VocabularyResults } from '@/components/VocabularyResults';
import { VocabularySelection } from '@/components/VocabularySelection';
import { Button } from '@/components/ui/button';
import { exploreVocabularies } from '@/lib/api';
import { readBranchFromUrl, withBranchQuery } from '@/lib/branch';
import { getCredential, subscribeCredential } from '@/lib/credential';
import { download } from '@/lib/download';
import type { OntologyQuery } from '@/lib/ontology-explorer';
import { useGlossaryRead } from '@/lib/useGlossaryRead';
import { readVocabularySession, saveVocabularySession, type VocabularySession } from '@/lib/vocabulary-session';

const selectClass =
  'h-9 min-w-0 max-w-full rounded-md border border-input bg-card px-3 text-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring';

function ReadFailure({ error, retry }: { error: string; retry: () => void }) {
  return (
    <div role="alert" className="flex flex-wrap items-center gap-3 text-sm">
      <span className="text-red-700">{error}</span>
      <Button size="sm" variant="outline" onClick={retry}>
        Retry
      </Button>
    </div>
  );
}

export function VocabularyExplorerPage() {
  const branch = readBranchFromUrl();
  return <VocabularyExplorer key={branch ?? ''} branch={branch} />;
}

function VocabularyExplorer({ branch }: { branch?: string }) {
  const storageKey = `atlas.vocabulary-explorer.${branch ?? ''}`;
  const [session, setSession] = useState(() => readVocabularySession(storageKey));
  const { vocabulary, concept, view, onlyMatches, sortByMatches, selected } = session;
  const draft = session.description.trim();
  const [appliedDraft, setAppliedDraft] = useState(draft);
  const [filtersExpanded, setFiltersExpanded] = useState(false);
  const reportHeading = useRef<HTMLHeadingElement>(null);
  const relatedDestination = useRef('');
  const editing = draft !== appliedDraft;
  const [identityRevision, setIdentityRevision] = useState(0);
  const patch = (changes: Partial<VocabularySession>) => setSession((previous) => ({ ...previous, ...changes }));
  useEffect(() => saveVocabularySession(storageKey, session), [storageKey, session]);
  useEffect(() => {
    if (!editing) return;
    const timeout = setTimeout(() => setAppliedDraft(draft), 250);
    return () => clearTimeout(timeout);
  }, [draft, editing]);
  useEffect(() => {
    let current = getCredential();
    return subscribeCredential(() => {
      const next = getCredential();
      if (next !== current) {
        current = next;
        setIdentityRevision((revision) => revision + 1);
      }
    });
  }, []);
  const loadDirectory = useCallback((signal: AbortSignal) => exploreVocabularies({}, { signal, branch }), [branch]);
  const directory = useGlossaryRead(JSON.stringify([identityRevision, branch]), loadDirectory);
  const catalog = directory.state.status === 'ready' ? directory.state.value : null;
  const preset = catalog?.samples.find((entry) => entry.id === session.sample);
  const sample = preset?.id ?? '';
  const description = session.description || preset?.description || '';
  const applied = appliedDraft || preset?.description.trim() || '';
  useEffect(() => {
    if (catalog && session.sample && !preset) {
      setSession((previous) => (previous.sample === session.sample ? { ...previous, sample: '' } : previous));
    }
  }, [catalog, preset, session.sample]);
  const matchesOnly = Boolean(applied && (vocabulary || concept) && onlyMatches);
  const query: OntologyQuery = useMemo(
    () => ({ description: applied, sample, vocabulary, concept, matchesOnly, catalogOrder: !sortByMatches }),
    [applied, sample, vocabulary, concept, matchesOnly, sortByMatches],
  );
  const hasQuery = Boolean(applied || sample || vocabulary || concept);
  const loadResults = useCallback(
    (signal: AbortSignal) => exploreVocabularies(query, { signal, branch }),
    [query, branch],
  );
  const results = useGlossaryRead(
    catalog && hasQuery && !editing ? JSON.stringify([query, identityRevision, branch]) : null,
    loadResults,
  );
  const report = editing ? null : !hasQuery ? catalog : results.state.status === 'ready' ? results.state.value : null;
  useEffect(() => {
    const destination = relatedDestination.current;
    if (!destination || !report) return;
    relatedDestination.current = '';
    if (destination === vocabulary && document.activeElement === reportHeading.current) {
      document.getElementById(`vocabulary-heading-${destination}`)?.focus();
    }
  }, [report, vocabulary]);
  function browseVocabulary(prefix: string) {
    setAppliedDraft(draft);
    patch({ vocabulary: prefix, concept: '', view: 'terms' });
  }
  function chooseSample(id: string, view = session.view) {
    patch({ sample: id, description: '', view });
    setAppliedDraft('');
  }
  function toggle(id: string) {
    setSession((previous) => ({
      ...previous,
      selected: previous.selected.includes(id)
        ? previous.selected.filter((term) => term !== id)
        : [...previous.selected, id],
    }));
  }
  return (
    <div className="min-h-screen bg-slate-50 text-slate-900">
      <header className="border-b-4 border-blue-500 bg-slate-950 text-white">
        <div className="mx-auto flex max-w-7xl flex-col gap-2 px-4 pt-2.5 pb-3 sm:gap-6 sm:px-8 sm:pt-4 sm:pb-7">
          <nav aria-label="Studio navigation" className="flex items-center justify-between gap-3">
            <span className="flex items-center gap-2 text-sm font-semibold tracking-tight text-slate-100">
              <Layers3 aria-hidden="true" className="size-5 text-blue-400" />
              Atlas Studio
            </span>
            <a
              href={withBranchQuery('/', branch)}
              className="flex items-center gap-2 rounded py-1 text-sm text-slate-300 hover:text-white focus-visible:outline-2 focus-visible:outline-offset-4 focus-visible:outline-blue-300"
            >
              <ArrowLeft aria-hidden="true" className="size-4" /> Overview
            </a>
          </nav>
          <div className="flex flex-wrap items-end justify-between gap-x-8 gap-y-1.5 sm:gap-y-4">
            <div className="flex flex-col gap-2">
              <h1 className="text-2xl font-semibold tracking-tight sm:text-4xl">Vocabulary explorer</h1>
              <p className="hidden max-w-xl text-sm leading-relaxed text-slate-300 sm:block">
                Match domain language to standard RDF terms and compare how to model each idea.
              </p>
            </div>
            {catalog && (
              <dl
                aria-label="Catalog totals"
                className="flex items-baseline gap-4 sm:gap-7 sm:border-l sm:border-slate-700 sm:pl-7"
              >
                <div className="flex flex-row-reverse items-baseline gap-1 sm:flex-col-reverse sm:gap-0.5">
                  <dt className="text-xs text-slate-300">Vocabularies</dt>
                  <dd className="font-mono text-xs font-semibold tabular-nums sm:text-xl">
                    {catalog.vocabularyScores.length}
                  </dd>
                </div>
                <div className="flex flex-row-reverse items-baseline gap-1 sm:flex-col-reverse sm:gap-0.5">
                  <dt className="text-xs text-slate-300">Catalog terms</dt>
                  <dd className="font-mono text-xs font-semibold tabular-nums sm:text-xl">
                    {catalog.vocabularyScores.reduce((total, v) => total + v.totalTerms, 0)}
                  </dd>
                </div>
              </dl>
            )}
          </div>
        </div>
      </header>
      <main className="mx-auto flex w-full max-w-7xl flex-col gap-3 px-4 py-3 sm:gap-6 sm:px-8 sm:py-6">
        <form
          aria-label="Search vocabularies"
          className="flex min-w-0 flex-col gap-2.5 rounded-xl border border-slate-200 bg-white p-3.5 shadow-xs sm:gap-3 sm:p-5"
          onSubmit={(event) => {
            event.preventDefault();
            setAppliedDraft(draft);
          }}
        >
          <div className="flex flex-wrap items-center justify-between gap-x-5 gap-y-2">
            <label htmlFor="term-search" className="flex items-center gap-2 text-lg font-semibold tracking-tight">
              <Search aria-hidden="true" className="size-4.5 text-primary" />
              Find vocabulary terms
            </label>
            <label className="flex min-w-0 flex-wrap items-center gap-2 text-xs font-medium text-slate-600">
              Sample domain
              <select
                className={selectClass}
                value={sample}
                disabled={!catalog}
                onChange={(event) => chooseSample(event.target.value)}
              >
                <option value="">Custom domain</option>
                {catalog?.samples.map((entry) => (
                  <option key={entry.id} value={entry.id}>
                    {entry.label}
                  </option>
                ))}
              </select>
            </label>
          </div>
          <textarea
            id="term-search"
            rows={2}
            value={description}
            onChange={(event) => {
              const text = event.target.value;
              patch({
                description: text === preset?.description ? '' : text,
                sample: text.trim() ? session.sample : '',
              });
            }}
            placeholder="Describe your domain or enter a term ID or IRI"
            className="min-h-20 w-full resize-y rounded-lg border border-slate-300 bg-slate-50/70 px-3.5 py-2.5 text-sm leading-relaxed placeholder:text-slate-500 focus-visible:bg-white focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
          />
          <div className="flex flex-wrap items-end gap-3">
            <div
              id="vocabulary-filters"
              className={
                filtersExpanded
                  ? 'grid w-full grid-cols-2 gap-3 sm:flex sm:w-auto sm:flex-wrap'
                  : 'hidden sm:flex sm:flex-wrap sm:gap-3'
              }
            >
              <label className="flex min-w-0 flex-col gap-1 text-xs font-medium text-slate-600 sm:w-60 sm:max-w-full">
                Vocabulary
                <select
                  className={selectClass}
                  value={vocabulary}
                  disabled={!catalog}
                  onChange={(event) => {
                    setAppliedDraft(draft);
                    patch({ vocabulary: event.target.value, view: 'terms' });
                  }}
                >
                  <option value="">All vocabularies</option>
                  {catalog?.vocabularies.map((v) => (
                    <option key={v.prefix} value={v.prefix}>
                      {v.name}
                    </option>
                  ))}
                </select>
              </label>
              <label className="flex min-w-0 flex-col gap-1 text-xs font-medium text-slate-600 sm:w-60 sm:max-w-full">
                Concept
                <select
                  className={selectClass}
                  value={concept}
                  disabled={!catalog}
                  onChange={(event) => {
                    setAppliedDraft(draft);
                    patch({ concept: event.target.value, view: 'terms' });
                  }}
                >
                  <option value="">All concepts</option>
                  {catalog?.concepts.map((item) => (
                    <option key={item}>{item}</option>
                  ))}
                </select>
              </label>
            </div>
            <div className="flex w-full flex-wrap items-center gap-2 sm:ml-auto sm:w-auto">
              <Button
                type="button"
                variant="outline"
                size="sm"
                className="mr-auto sm:hidden"
                aria-controls="vocabulary-filters"
                aria-expanded={filtersExpanded}
                onClick={() => setFiltersExpanded(!filtersExpanded)}
              >
                <ListFilter aria-hidden="true" /> Filters
                {(vocabulary || concept) && ` (${Number(Boolean(vocabulary)) + Number(Boolean(concept))})`}
              </Button>
              <Button type="submit" disabled={!catalog}>
                <Search aria-hidden="true" />
                Search
              </Button>
              {(hasQuery || description) && (
                <Button
                  type="button"
                  variant="ghost"
                  size="sm"
                  onClick={() => {
                    setAppliedDraft('');
                    patch({ description: '', sample: '', vocabulary: '', concept: '' });
                  }}
                >
                  Clear search
                </Button>
              )}
            </div>
          </div>
        </form>
        {directory.state.status === 'failed' && <ReadFailure error={directory.state.error} retry={directory.retry} />}
        {directory.state.status === 'loading' && <output className="text-sm">Loading vocabularies…</output>}
        {catalog && (
          <>
            {report && selected.length > 0 && (
              <VocabularySelection
                key={JSON.stringify([selected, applied, sample, branch, identityRevision])}
                branch={branch}
                selected={selected}
                scores={report.vocabularyScores}
                description={applied}
                sample={sample}
                remove={toggle}
                clear={() => patch({ selected: [] })}
              />
            )}
            <div className="grid min-w-0 items-start gap-3 sm:gap-5 lg:grid-cols-[minmax(17rem,19rem)_minmax(0,1fr)] lg:gap-7">
              <VocabularyDirectory
                scores={report?.vocabularyScores ?? catalog.vocabularyScores}
                showMatches={Boolean(report && applied)}
                concepts={catalog.concepts}
                sortByMatches={sortByMatches}
                changeSort={(value) => patch({ sortByMatches: value })}
                vocabulary={vocabulary}
                browseVocabulary={browseVocabulary}
                browseConcept={(value) => {
                  setAppliedDraft(draft);
                  patch({ concept: value, vocabulary: '', view: 'terms' });
                }}
              />
              <section aria-labelledby="report-heading" className="flex min-w-0 flex-col gap-4">
                <div className="flex flex-wrap items-center justify-between gap-3">
                  <h2
                    id="report-heading"
                    ref={reportHeading}
                    tabIndex={-1}
                    className="flex items-center gap-2 rounded text-xl font-semibold tracking-tight focus-visible:outline-2 focus-visible:outline-ring sm:text-2xl"
                  >
                    Discovery report
                  </h2>
                  {report && (
                    <Button
                      size="sm"
                      variant="outline"
                      aria-label="Download report (JSON)"
                      onClick={() =>
                        download('vocabulary-report.json', JSON.stringify(report, null, 2), 'application/json')
                      }
                    >
                      <Download aria-hidden="true" /> Download<span className="hidden sm:inline"> report (JSON)</span>
                    </Button>
                  )}
                </div>
                {(editing || results.state.status === 'loading') && <output className="text-sm">Finding terms…</output>}
                {results.state.status === 'failed' && <ReadFailure error={results.state.error} retry={results.retry} />}
                {report && Boolean(applied) && (
                  <div className="flex flex-wrap items-center gap-x-6 gap-y-2 border-y border-slate-200 py-3 text-sm text-slate-600">
                    <span>
                      <strong className="text-slate-950">
                        {report.vocabularyScores.reduce((total, v) => total + v.matchedTerms, 0)}
                      </strong>{' '}
                      matching terms
                    </span>
                    <span>
                      <strong className="text-slate-950">
                        {report.vocabularyScores.filter((v) => v.matchedTerms > 0).length}
                      </strong>{' '}
                      matching vocabularies
                    </span>
                    {report.matchedWords.length > 0 && (
                      <details className="text-xs">
                        <summary className="w-fit cursor-pointer py-1 font-medium text-primary">
                          Matched words ({report.matchedWords.length})
                        </summary>
                        <ul className="flex flex-wrap gap-1.5 pt-2">
                          {report.matchedWords.map((word) => (
                            <li key={word} className="rounded bg-blue-50 px-2 py-1 text-blue-800">
                              {word}
                            </li>
                          ))}
                        </ul>
                      </details>
                    )}
                  </div>
                )}
                {report && (
                  <VocabularyResults
                    report={report}
                    samples={catalog.samples}
                    chooseSample={(id) => chooseSample(id, 'ideas')}
                    description={applied}
                    filtered={Boolean(vocabulary || concept)}
                    view={view}
                    changeView={(value) => patch({ view: value })}
                    onlyMatches={onlyMatches}
                    changeOnlyMatches={(value) => patch({ onlyMatches: value })}
                    browseVocabulary={(prefix) => {
                      relatedDestination.current = prefix;
                      reportHeading.current?.focus({ preventScroll: true });
                      browseVocabulary(prefix);
                    }}
                    selected={selected}
                    toggle={toggle}
                  />
                )}
              </section>
            </div>
          </>
        )}
      </main>
    </div>
  );
}
