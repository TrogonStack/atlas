import { ArrowRight, ArrowUpRight, Check, ChevronDown, Code2, LibraryBig, Search } from 'lucide-react';
import { useId, useState } from 'react';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { EmptyState } from '@/components/ui/empty-state';
import { Tabs, TabsList, TabsPanel, TabsTab } from '@/components/ui/tabs';
import type {
  OntologyIdeaReport,
  OntologyReport,
  OntologyTerm,
  OntologyVocabulary,
  OntologyVocabularyScore,
} from '@/lib/ontology-explorer';
import type { VocabularyView } from '@/lib/vocabulary-session';

interface TermSelection {
  selected: string[];
  toggle: (id: string) => void;
}

export function VocabularyDirectory({
  scores,
  showMatches,
  concepts,
  sortByMatches,
  changeSort,
  vocabulary,
  browseVocabulary,
  browseConcept,
}: {
  scores: OntologyVocabularyScore[];
  showMatches: boolean;
  concepts: string[];
  sortByMatches: boolean;
  changeSort: (value: boolean) => void;
  vocabulary: string;
  browseVocabulary: (prefix: string) => void;
  browseConcept: (concept: string) => void;
}) {
  const [expanded, setExpanded] = useState(false);
  const ordered = sortByMatches ? [...scores].sort((a, b) => b.matchedTerms - a.matchedTerms) : scores;
  return (
    <section
      aria-labelledby="directory-heading"
      className="min-w-0 overflow-hidden rounded-xl border border-border bg-card lg:sticky lg:top-4 lg:max-h-[calc(100dvh-2rem)] lg:overflow-y-auto"
    >
      <div className="flex items-center justify-between gap-2 px-4 py-3.5">
        <h2 id="directory-heading" className="flex items-center gap-2 text-base font-semibold tracking-tight">
          <LibraryBig aria-hidden="true" className="size-4 text-primary" /> Browse the catalog
        </h2>
        <button
          type="button"
          aria-expanded={expanded}
          aria-controls="catalog-navigation"
          aria-label={expanded ? 'Collapse catalog' : 'Expand catalog'}
          onClick={() => setExpanded(!expanded)}
          className="rounded p-2 text-muted-foreground hover:bg-muted focus-visible:outline-ring lg:hidden"
        >
          <ChevronDown aria-hidden="true" className={expanded ? 'size-4 rotate-180' : 'size-4'} />
        </button>
      </div>
      <div id="catalog-navigation" className={expanded ? 'block' : 'hidden lg:block'}>
        <Tabs defaultValue="vocabularies" className="gap-0">
          <TabsList aria-label="Browse the catalog" className="mx-4 mb-2 w-[calc(100%-2rem)]">
            <TabsTab value="vocabularies">Vocabularies</TabsTab>
            <TabsTab value="concepts">Concepts</TabsTab>
          </TabsList>
          <TabsPanel value="vocabularies">
            <label className="flex items-center gap-2 border-b border-border px-4 py-2.5 text-xs font-medium text-muted-foreground">
              <input
                type="checkbox"
                checked={sortByMatches}
                onChange={(event) => changeSort(event.target.checked)}
                className="accent-primary"
              />
              Most matches first
            </label>
            <ul className="divide-y divide-border">
              {ordered.map((v) => (
                <li key={v.prefix}>
                  <button
                    type="button"
                    aria-pressed={vocabulary === v.prefix}
                    onClick={() => {
                      setExpanded(false);
                      browseVocabulary(v.prefix);
                    }}
                    className="group flex w-full flex-col gap-1.5 border-l-2 border-transparent px-4 py-2.5 text-left hover:bg-accent/60 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring aria-pressed:border-primary aria-pressed:bg-accent"
                  >
                    <span className="flex w-full items-baseline justify-between gap-3">
                      <span className="font-mono text-sm font-semibold text-foreground">{v.prefix}</span>
                      <span className="whitespace-nowrap text-xs tabular-nums text-muted-foreground">
                        {showMatches ? (
                          <>
                            {v.matchedTerms} of {v.totalTerms}
                            <span className="sr-only"> terms matched</span>
                          </>
                        ) : (
                          <>{v.totalTerms} terms</>
                        )}
                      </span>
                    </span>
                    <span className="text-xs leading-snug text-muted-foreground">{v.name}</span>
                    {showMatches && (
                      <span aria-hidden="true" className="h-1 w-full overflow-hidden rounded-full bg-muted">
                        <span
                          className="block h-full rounded-full bg-primary"
                          style={{ width: `${v.totalTerms ? (v.matchedTerms / v.totalTerms) * 100 : 0}%` }}
                        />
                      </span>
                    )}
                  </button>
                </li>
              ))}
            </ul>
          </TabsPanel>
          <TabsPanel value="concepts" className="border-t border-border p-4">
            <ul className="flex flex-wrap gap-2">
              {concepts.map((concept) => (
                <li key={concept}>
                  <Button
                    variant="outline"
                    size="sm"
                    onClick={() => {
                      setExpanded(false);
                      browseConcept(concept);
                    }}
                  >
                    {concept}
                  </Button>
                </li>
              ))}
            </ul>
          </TabsPanel>
        </Tabs>
      </div>
    </section>
  );
}

function TermList({
  terms,
  selected,
  toggle,
  suggestedTerm,
}: { terms: OntologyTerm[]; suggestedTerm?: string } & TermSelection) {
  return (
    <ul className="divide-y divide-border">
      {terms.map((term) => (
        <li key={term.id} className="flex items-start gap-3 px-4 py-4 has-checked:bg-accent/50 sm:px-5">
          <input
            type="checkbox"
            aria-label={`Select ${term.id}`}
            checked={selected.includes(term.id)}
            onChange={() => toggle(term.id)}
            className="mt-1 size-4 shrink-0 cursor-pointer accent-primary"
          />
          <div className="flex min-w-0 flex-1 flex-col items-start gap-1.5">
            <div className="flex flex-wrap items-center gap-2">
              <span className="break-all font-mono text-sm font-semibold text-foreground">{term.id}</span>
              <Badge variant="secondary" className={term.kind === 'class' ? 'vocabulary-class' : 'vocabulary-property'}>
                {term.kind}
              </Badge>
              {term.id === suggestedTerm && (
                <Badge variant="secondary" className="bg-accent text-primary">
                  Suggested
                </Badge>
              )}
            </div>
            <p className="text-sm leading-relaxed text-foreground">{term.guidance}</p>
            <a
              href={/^https?:\/\//i.test(term.iri) ? term.iri : undefined}
              target="_blank"
              rel="noreferrer"
              className="break-all font-mono text-xs text-muted-foreground underline-offset-2 hover:underline"
            >
              {term.iri}
            </a>
            {term.matchedKeywords.length > 0 && (
              <span className="flex items-center gap-1.5 wrap-anywhere text-xs text-accent-foreground">
                <Check aria-hidden="true" className="size-3" /> Matched {term.matchedKeywords.join(', ')}
              </span>
            )}
            {term.exampleTurtle && (
              <details className="w-full text-xs">
                <summary className="w-fit cursor-pointer rounded py-1 font-medium text-muted-foreground">
                  <Code2 aria-hidden="true" className="mr-1 inline size-3.5" /> Turtle example
                </summary>
                <pre className="overflow-auto whitespace-pre-wrap break-all rounded-lg bg-slate-950 p-3 text-slate-100">
                  {term.exampleTurtle}
                </pre>
              </details>
            )}
          </div>
        </li>
      ))}
    </ul>
  );
}

function VocabularyProfile({ vocabulary: v, opened }: { vocabulary: OntologyVocabulary; opened: boolean }) {
  const suitability = (
    <dl className="grid gap-4 sm:grid-cols-2">
      <div className="flex flex-col gap-1">
        <dt className="font-semibold">Use it when</dt>
        <dd>{v.useWhen}</dd>
      </div>
      <div className="flex flex-col gap-1">
        <dt className="font-semibold">Skip it when</dt>
        <dd>{v.considerAlternativesWhen}</dd>
      </div>
    </dl>
  );
  return (
    <>
      {opened && <div className="border-b border-border px-4 py-3 text-sm sm:px-5">{suitability}</div>}
      <details className="border-b border-border bg-background/70 px-4 py-2.5 text-sm sm:px-5">
        <summary className="w-fit cursor-pointer text-xs font-semibold text-muted-foreground">Vocabulary guide</summary>
        <div className="mt-3 flex flex-col gap-3">
          <p>{v.overview}</p>
          <dl className="grid gap-3 sm:grid-cols-2">
            <div>
              <dt className="font-medium">Namespace</dt>
              <dd className="break-all font-mono text-xs">{v.namespace}</dd>
            </div>
            <div>
              <dt className="font-medium">Maintainer</dt>
              <dd>{v.maintainer}</dd>
            </div>
            <div>
              <dt className="font-medium">Size</dt>
              <dd>{v.sizeNote}</dd>
            </div>
          </dl>
          {!opened && suitability}
        </div>
      </details>
    </>
  );
}

const relationLabels: Record<string, string> = {
  overlap: 'Overlaps with',
  complement: 'Works alongside',
  stepup: 'More specialized',
};

function RelatedVocabularies({
  links,
  scores,
  expanded,
  showMatches,
  browse,
}: {
  links: OntologyVocabulary['relatedVocabularies'];
  scores: OntologyVocabularyScore[];
  expanded: boolean;
  showMatches: boolean;
  browse: (prefix: string) => void;
}) {
  const sectionId = useId();
  if (!links.length) return null;
  const relations = [...new Set(links.map((link) => link.relation))];
  return (
    <details open={expanded} className="group/related border-b border-border bg-background/70">
      <summary className="flex cursor-pointer list-none items-center justify-between gap-2 px-4 py-3 text-sm font-semibold hover:bg-muted focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring sm:px-5 [&::-webkit-details-marker]:hidden">
        Also consider
        <ChevronDown aria-hidden="true" className="size-4 text-muted-foreground group-open/related:rotate-180" />
      </summary>
      <div className="flex flex-col gap-4 px-4 pb-4 sm:px-5">
        {relations.map((relation) => (
          <div key={relation} className="flex flex-col gap-1.5">
            <h4 className="text-xs font-semibold text-muted-foreground">{relationLabels[relation] ?? relation}</h4>
            <ul className="grid gap-2 sm:grid-cols-2">
              {links
                .filter((link) => link.relation === relation)
                .map((link) => {
                  const score = scores.find((item) => item.prefix === link.prefix);
                  const name = score?.name ?? link.prefix;
                  const reasonId = `${sectionId}-${relation}-${link.prefix}`;
                  return (
                    <li key={link.prefix} className="min-w-0 only:col-span-full">
                      <button
                        type="button"
                        aria-label={`Open ${name}`}
                        aria-describedby={reasonId}
                        onClick={() => browse(link.prefix)}
                        className="flex h-full w-full flex-col gap-1.5 rounded-lg border border-border bg-card p-3 text-left hover:border-primary/60 hover:bg-accent/50 focus-visible:outline-2 focus-visible:outline-ring"
                      >
                        <span className="flex w-full items-baseline justify-between gap-2 text-sm font-semibold text-accent-foreground">
                          <span>{name}</span>
                          <ArrowRight aria-hidden="true" className="size-3.5 shrink-0 self-center" />
                        </span>{' '}
                        <span id={reasonId} className="flex flex-col gap-1.5 text-xs leading-relaxed text-foreground">
                          {link.reason}{' '}
                          {showMatches && score && (
                            <span className="tabular-nums text-muted-foreground">
                              {score.matchedTerms} {score.matchedTerms === 1 ? 'matching term' : 'matching terms'}
                            </span>
                          )}
                        </span>
                      </button>
                    </li>
                  );
                })}
            </ul>
          </div>
        ))}
      </div>
    </details>
  );
}

function IdeaGroup({ title, ideas, selected, toggle }: { title: string; ideas: OntologyIdeaReport[] } & TermSelection) {
  return (
    <section className="flex min-w-0 flex-col gap-2">
      <h3 className="text-sm font-semibold text-foreground">
        {title} ({ideas.length})
      </h3>
      {ideas.map((idea) => (
        <details
          key={idea.idea}
          className="group/idea overflow-hidden rounded-lg border border-border bg-card text-sm open:border-primary/30"
        >
          <summary className="flex cursor-pointer list-none items-center gap-3 p-3.5 hover:bg-background focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring sm:p-4 [&::-webkit-details-marker]:hidden">
            <span className="flex min-w-0 flex-1 flex-col gap-1.5 md:flex-row md:items-center md:justify-between md:gap-4">
              <span className="flex min-w-0 flex-col gap-1">
                <strong className="text-sm text-foreground">{idea.idea}</strong>
                <span className="text-xs leading-relaxed text-muted-foreground">{idea.question}</span>
              </span>
              {idea.suggestedTerm && (
                <span className="flex w-fit max-w-full items-center gap-1.5 rounded bg-accent px-2 py-1 text-xs text-accent-foreground">
                  <span>Suggested</span> <strong className="break-all font-mono">{idea.suggestedTerm}</strong>
                </span>
              )}
            </span>
            <ChevronDown
              aria-hidden="true"
              className="size-4 shrink-0 text-muted-foreground group-open/idea:rotate-180"
            />
          </summary>
          <div className="flex flex-col gap-2 border-y border-border bg-background px-4 py-3">
            {idea.reason && <p className="leading-relaxed">{idea.reason}</p>}
            {idea.matchedWords.length > 0 && (
              <p className="text-xs text-muted-foreground">Matched words {idea.matchedWords.join(', ')}</p>
            )}
            {!idea.reason && idea.matchedWords.length === 0 && (
              <p className="text-xs text-muted-foreground">No keyword evidence in this description.</p>
            )}
          </div>
          <TermList terms={idea.options} selected={selected} toggle={toggle} suggestedTerm={idea.suggestedTerm} />
        </details>
      ))}
    </section>
  );
}

export function VocabularyResults({
  report,
  samples,
  chooseSample,
  filtered,
  description,
  view,
  changeView,
  onlyMatches,
  changeOnlyMatches,
  browseVocabulary,
  selected,
  toggle,
}: {
  report: OntologyReport;
  samples: OntologyReport['samples'];
  chooseSample: (id: string) => void;
  filtered: boolean;
  description: string;
  view: VocabularyView;
  changeView: (value: VocabularyView) => void;
  onlyMatches: boolean;
  changeOnlyMatches: (value: boolean) => void;
  browseVocabulary: (prefix: string) => void;
} & TermSelection) {
  const groups = report.vocabularies.filter((v) => filtered || v.terms.length > 0);
  const showToggle = filtered && Boolean(description);
  const count = groups.reduce((total, v) => total + v.terms.length, 0);
  const matchedIdeas = report.ideaReports.filter((idea) => idea.matchedWords.length > 0);
  return (
    <Tabs
      value={view}
      onValueChange={(value) => {
        if (value === 'terms' || value === 'compare' || value === 'ideas') changeView(value);
      }}
      className="gap-3"
    >
      <TabsList aria-label="Discovery results" variant="underline" className="flex-wrap">
        <TabsTab value="terms">Terms ({count})</TabsTab>
        <TabsTab value="compare">Compare ({report.comparisons.length})</TabsTab>
        <TabsTab value="ideas">Idea report ({matchedIdeas.length})</TabsTab>
      </TabsList>
      <TabsPanel value="terms" className="flex flex-col gap-3">
        {showToggle && (
          <label className="flex items-center gap-2 text-sm">
            <input
              type="checkbox"
              checked={onlyMatches}
              disabled={!groups.some((v) => v.matchedTerms > 0)}
              onChange={(event) => changeOnlyMatches(event.target.checked)}
              className="accent-primary"
            />
            Show matching terms only
          </label>
        )}
        {count === 0 && (description || filtered) && (
          <div className="grid justify-items-center rounded-lg border border-dashed border-border py-6">
            <EmptyState icon={Search} title="No matching terms">
              Try a different description or clear a filter.
            </EmptyState>
          </div>
        )}
        {count === 0 && !description && !filtered && (
          <div className="flex flex-col gap-4 rounded-xl border border-border bg-card p-4 sm:p-5">
            <div className="flex flex-col gap-1">
              <h3 className="text-base font-semibold">Start with a sample domain</h3>
              <p className="text-sm text-muted-foreground">
                Choose a sample to open its recommendations, or enter your own description above.
              </p>
            </div>
            <ul className="grid gap-2 sm:grid-cols-2 xl:grid-cols-3">
              {samples.map((sample) => (
                <li key={sample.id}>
                  <button
                    type="button"
                    onClick={() => chooseSample(sample.id)}
                    className="group flex h-full w-full items-center justify-between gap-2 rounded-md border border-border px-3 py-2.5 text-left text-sm font-medium hover:border-primary/60 hover:bg-accent focus-visible:outline-ring"
                  >
                    {sample.label} <ArrowRight aria-hidden="true" className="size-3.5 shrink-0 text-primary" />
                  </button>
                </li>
              ))}
            </ul>
          </div>
        )}
        {description && count > 0 && groups.every((v) => v.matchedTerms === 0) && (
          <p className="text-sm text-muted-foreground">
            No terms matched the description. Showing the terms in your filters.
          </p>
        )}
        {groups.map((v) => (
          <section
            key={v.prefix}
            aria-label={v.name}
            className="overflow-hidden rounded-xl border border-border bg-card"
          >
            <div className="flex flex-wrap items-center justify-between gap-3 border-b border-border px-4 py-3.5 sm:px-5">
              <h3
                id={`vocabulary-heading-${v.prefix}`}
                tabIndex={-1}
                className="flex scroll-mt-4 items-center gap-2 rounded text-base font-semibold tracking-tight focus-visible:outline-2 focus-visible:outline-ring"
              >
                <span className="rounded bg-accent px-2 py-1 font-mono text-xs font-semibold text-accent-foreground">
                  {v.prefix}
                </span>{' '}
                {v.name}
              </h3>
              <a
                href={/^https?:\/\//i.test(v.specification) ? v.specification : undefined}
                target="_blank"
                rel="noreferrer"
                aria-label={`${v.name} specification`}
                className="inline-flex items-center gap-1 text-xs font-medium text-primary hover:underline"
              >
                Specification <ArrowUpRight aria-hidden="true" className="size-3" />
              </a>
            </div>
            <VocabularyProfile vocabulary={v} opened={filtered && groups.length === 1} />
            <RelatedVocabularies
              links={v.relatedVocabularies}
              scores={report.vocabularyScores}
              expanded={filtered && groups.length === 1}
              showMatches={Boolean(description)}
              browse={browseVocabulary}
            />
            <TermList terms={v.terms} selected={selected} toggle={toggle} />
          </section>
        ))}
      </TabsPanel>
      <TabsPanel value="compare" className="flex flex-col gap-3">
        {report.comparisons.length === 0 && (
          <p className="text-sm text-muted-foreground">No cross-vocabulary alternatives for these results.</p>
        )}
        {report.comparisons.map((comparison) => (
          <section
            key={comparison.concept}
            aria-label={comparison.concept}
            className="overflow-hidden rounded-xl border border-border bg-card"
          >
            <div className="flex flex-col items-start gap-1 border-b border-border px-4 py-3">
              <h3 className="text-sm font-semibold">{comparison.concept}</h3>
              {comparison.suggestedTerm && (
                <p className="wrap-anywhere text-sm">
                  Suggested <strong className="font-mono">{comparison.suggestedTerm}</strong>. {comparison.reason}
                </p>
              )}
            </div>
            <TermList
              terms={comparison.options}
              selected={selected}
              toggle={toggle}
              suggestedTerm={comparison.suggestedTerm}
            />
          </section>
        ))}
      </TabsPanel>
      <TabsPanel value="ideas" className="flex flex-col gap-4">
        <IdeaGroup title="Ideas matched to your domain" ideas={matchedIdeas} selected={selected} toggle={toggle} />
        <IdeaGroup
          title="Other ideas to consider"
          ideas={report.ideaReports.filter((idea) => idea.matchedWords.length === 0)}
          selected={selected}
          toggle={toggle}
        />
      </TabsPanel>
    </Tabs>
  );
}
