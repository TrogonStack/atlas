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
import {
  readVocabularySession,
  resolveSavedTerms,
  saveVocabularySession,
  type VocabularySession,
} from '@/lib/vocabulary-session';

const selectClass =
  'h-9 min-w-0 max-w-full rounded-md border border-input bg-card px-3 text-sm focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring';

function ReadFailure({ error, retry }: { error: string; retry: () => void }) {
  return (
    <div role="alert" className="flex flex-wrap items-center gap-3 text-sm">
      <span className="text-(--vocabulary-error)">{error}</span>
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
  const [savedSelection, setSavedSelection] = useState(selected);
  const draft = session.description.trim();
  const [appliedDraft, setAppliedDraft] = useState(draft);
  const [filtersExpanded, setFiltersExpanded] = useState(false);
  const [missingSearchInput, setMissingSearchInput] = useState(false);
  const descriptionField = useRef<HTMLTextAreaElement>(null);
  const reportHeading = useRef<HTMLHeadingElement>(null);
  const focusDestination = useRef('');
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
  const loadSavedSelection = useCallback(
    (signal: AbortSignal) =>
      catalog
        ? resolveSavedTerms(savedSelection, catalog, (vocabulary) =>
            exploreVocabularies({ vocabulary }, { signal, branch }),
          )
        : Promise.resolve(new Map<string, string | null>()),
    [savedSelection, catalog, branch],
  );
  const checkingSelection = catalog && savedSelection.some((id) => selected.includes(id));
  const restoration = useGlossaryRead(
    checkingSelection ? JSON.stringify([branch, identityRevision]) : null,
    loadSavedSelection,
  );
  useEffect(() => {
    if (restoration.state.status !== 'ready') return;
    const resolved = restoration.state.value;
    setSession((previous) => {
      const remaining = previous.selected.flatMap((id) => {
        const current = resolved.get(id);
        return current === null ? [] : (current ?? id);
      });
      return { ...previous, selected: [...new Set(remaining)] };
    });
    setSavedSelection([]);
  }, [restoration.state]);
  const preset = catalog?.samples.find((entry) => entry.id === session.sample);
  const sample = preset?.id ?? '';
  const description = session.description || preset?.description || '';
  const hasSearchInput = Boolean(description.trim() || vocabulary || concept);
  const showSearchHint = missingSearchInput && !hasSearchInput;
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
    if (matchesOnly && report && !report.vocabularies.some((v) => v.matchedTerms > 0)) {
      setSession((previous) => ({ ...previous, onlyMatches: false }));
    }
  }, [matchesOnly, report]);
  useEffect(() => {
    const destination = focusDestination.current;
    if (!destination || !report) return;
    focusDestination.current = '';
    if (destination === vocabulary && document.activeElement === reportHeading.current) {
      document.getElementById(`vocabulary-heading-${destination}`)?.focus();
    }
  }, [report, vocabulary, view]);
  function browseVocabulary(prefix: string) {
    if (report && vocabulary === prefix && !concept && view === 'terms' && !onlyMatches) {
      document.getElementById(`vocabulary-heading-${prefix}`)?.focus();
      return;
    }
    focusDestination.current = prefix;
    reportHeading.current?.focus({ preventScroll: true });
    setAppliedDraft(draft);
    patch({ vocabulary: prefix, concept: '', onlyMatches: false, view: 'terms' });
  }
  function chooseSample(id: string, view = session.view) {
    patch({ sample: id, description: '', view });
    setAppliedDraft('');
    if (!id) descriptionField.current?.focus();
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
    <div className="vocabulary-workspace min-h-screen bg-background text-foreground">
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
                Match keywords in your description to standard RDF terms and compare ways to model each idea.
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
          className="flex min-w-0 flex-col gap-2.5 rounded-xl border border-border bg-card p-3.5 shadow-xs sm:gap-3 sm:p-5"
          onSubmit={(event) => {
            event.preventDefault();
            if (!hasSearchInput) {
              setMissingSearchInput(true);
              descriptionField.current?.focus();
              return;
            }
            setMissingSearchInput(false);
            setAppliedDraft(draft);
            if (results.state.status === 'failed') results.retry();
            focusDestination.current = '';
            reportHeading.current?.focus({ preventScroll: true });
            reportHeading.current?.scrollIntoView?.({ block: 'start' });
          }}
        >
          <div className="flex flex-wrap items-center justify-between gap-x-5 gap-y-2">
            <label htmlFor="term-search" className="flex items-center gap-2 text-lg font-semibold tracking-tight">
              <Search aria-hidden="true" className="size-4.5 text-primary" />
              Find vocabulary terms
            </label>
            <label className="flex min-w-0 flex-wrap items-center gap-2 text-xs font-medium text-muted-foreground">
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
            ref={descriptionField}
            rows={2}
            aria-invalid={showSearchHint || undefined}
            aria-describedby={showSearchHint ? 'search-hint' : undefined}
            value={description}
            onChange={(event) => {
              const text = event.target.value;
              patch({
                description: text === preset?.description ? '' : text,
                sample: text.trim() ? session.sample : '',
              });
            }}
            placeholder="Describe your domain or enter a term ID or IRI"
            className="min-h-20 w-full resize-y rounded-lg border border-input bg-background/70 px-3.5 py-2.5 text-sm leading-relaxed placeholder:text-muted-foreground focus-visible:bg-card focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
          />
          {showSearchHint && (
            <p id="search-hint" role="alert" className="text-sm text-(--vocabulary-error)">
              Describe your domain, enter a term ID or IRI, or choose a sample or filter.
            </p>
          )}
          <div className="flex flex-wrap items-end gap-3">
            <div
              id="vocabulary-filters"
              className={
                filtersExpanded
                  ? 'grid w-full grid-cols-2 gap-3 sm:flex sm:w-auto sm:flex-wrap'
                  : 'hidden sm:flex sm:flex-wrap sm:gap-3'
              }
            >
              <label className="flex min-w-0 flex-col gap-1 text-xs font-medium text-muted-foreground sm:w-60 sm:max-w-full">
                Vocabulary
                <select
                  className={selectClass}
                  value={vocabulary}
                  disabled={!catalog}
                  onChange={(event) => {
                    setAppliedDraft(draft);
                    patch({ vocabulary: event.target.value, onlyMatches: false, view: 'terms' });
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
              <label className="flex min-w-0 flex-col gap-1 text-xs font-medium text-muted-foreground sm:w-60 sm:max-w-full">
                Concept
                <select
                  className={selectClass}
                  value={concept}
                  disabled={!catalog}
                  onChange={(event) => {
                    setAppliedDraft(draft);
                    patch({ concept: event.target.value, onlyMatches: false, view: 'terms' });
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
              {preset && description !== preset.description && (
                <Button type="button" variant="ghost" size="sm" onClick={() => chooseSample(preset.id)}>
                  Reset sample text
                </Button>
              )}
              {(hasQuery || description) && (
                <Button
                  type="button"
                  variant="ghost"
                  size="sm"
                  onClick={() => {
                    setAppliedDraft('');
                    patch({ description: '', sample: '', vocabulary: '', concept: '', onlyMatches: false });
                    descriptionField.current?.focus();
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
            {restoration.state.status === 'loading' && <output className="text-sm">Checking saved terms…</output>}
            {restoration.state.status === 'failed' && (
              <ReadFailure
                error={`Could not check saved terms. ${restoration.state.error}`}
                retry={restoration.retry}
              />
            )}
            <VocabularySelection
              key={
                selected.length
                  ? JSON.stringify([selected, description.trim(), sample, branch, identityRevision])
                  : 'empty'
              }
              branch={branch}
              selected={selected}
              scores={catalog.vocabularyScores}
              description={description.trim()}
              checkingSavedTerms={Boolean(checkingSelection)}
              sample={sample}
              remove={toggle}
              clear={() => patch({ selected: [] })}
            />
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
                  reportHeading.current?.focus();
                  setAppliedDraft(draft);
                  patch({ concept: value, vocabulary: '', onlyMatches: false, view: 'terms' });
                }}
              />
              <section aria-labelledby="report-heading" className="flex min-w-0 flex-col gap-4">
                <div className="flex flex-wrap items-center justify-between gap-3">
                  <h2
                    id="report-heading"
                    ref={reportHeading}
                    tabIndex={-1}
                    className="flex scroll-mt-4 items-center gap-2 rounded text-xl font-semibold tracking-tight focus:outline-2 focus:outline-offset-2 focus:outline-ring sm:text-2xl"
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
                  <div className="flex flex-wrap items-center gap-x-6 gap-y-2 border-y border-border py-3 text-sm text-muted-foreground">
                    <span>
                      <strong className="text-foreground">
                        {report.vocabularyScores.reduce((total, v) => total + v.matchedTerms, 0)}
                      </strong>{' '}
                      matching terms
                    </span>
                    <span>
                      <strong className="text-foreground">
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
                            <li key={word} className="rounded bg-accent px-2 py-1 text-accent-foreground">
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
                    browseVocabulary={browseVocabulary}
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
