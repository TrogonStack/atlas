import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { exploreVocabularies } from '@/lib/api';
import { clearCredential, setCredential } from '@/lib/credential';
import { download } from '@/lib/download';
import type { OntologyReport, OntologyTerm, OntologyVocabulary } from '@/lib/ontology-explorer';
import { selectOption } from '@/test/selectOption';
import { VocabularyExplorerPage } from './VocabularyExplorerPage';

vi.mock('@/lib/api', () => ({ exploreVocabularies: vi.fn() }));
vi.mock('@/lib/download', () => ({ download: vi.fn() }));

const dataset: OntologyTerm = {
  id: 'dcat:Dataset',
  iri: 'http://www.w3.org/ns/dcat#Dataset',
  kind: 'class',
  concept: 'Dataset',
  guidance: 'Describe a dataset in a catalog.',
  matchedKeywords: ['datasets'],
  exampleTurtle: '<my-data> a dcat:Dataset .',
};
const alternative: OntologyTerm = {
  ...dataset,
  id: 'schema:Dataset',
  iri: 'https://schema.org/Dataset',
  guidance: 'Publish a dataset on the web.',
  matchedKeywords: [],
};
const dcat: OntologyVocabulary = {
  prefix: 'dcat',
  name: 'Data Catalog Vocabulary',
  namespace: 'http://www.w3.org/ns/dcat#',
  specification: 'https://www.w3.org/TR/vocab-dcat-3/',
  terms: [],
  matchedTerms: 0,
  totalTerms: 2,
  overview: 'Publish and share catalogs of datasets.',
  maintainer: 'W3C',
  sizeNote: 'Includes catalogs and distributions.',
  useWhen: 'You are exchanging dataset catalogs.',
  considerAlternativesWhen: 'Your data describes another subject.',
  relatedVocabularies: [{ prefix: 'schema', relation: 'overlap', reason: 'Both describe datasets.' }],
};
const scores = [
  { prefix: 'schema', name: 'Schema.org', matchedTerms: 0, totalTerms: 3 },
  { prefix: 'dcat', name: 'Data Catalog Vocabulary', matchedTerms: 0, totalTerms: 2 },
];
const ideas = [
  {
    idea: 'Dataset discovery',
    question: 'What data do you publish?',
    matchedWords: [],
    options: [dataset, alternative],
    suggestedTerm: dataset.id,
    reason: 'Supports catalog exchange.',
  },
  { idea: 'Time', question: 'When did it happen?', matchedWords: [], options: [], suggestedTerm: '', reason: '' },
];
const kilnSample = {
  id: 'kiln-firings',
  label: 'Kiln firings',
  description: 'The ceramics studio publishes datasets from kiln firings.',
};
const directory: OntologyReport = {
  vocabularyScores: scores,
  samples: [kilnSample],
  matchedWords: [],
  ideaReports: ideas,
  description: '',
  sample: '',
  vocabularies: [dcat, { ...dcat, prefix: 'schema', name: 'Schema.org', terms: [], totalTerms: 3 }],
  concepts: ['Dataset'],
  comparisons: [],
  turtle: '',
  basketJson: '',
};
const found: OntologyReport = {
  ...directory,
  concepts: [],
  vocabularies: [{ ...dcat, terms: [dataset], matchedTerms: 1 }],
  vocabularyScores: scores.map((score) => ({ ...score, matchedTerms: score.prefix === 'dcat' ? 1 : 0 })),
  ideaReports: ideas.map((idea) => ({ ...idea, matchedWords: idea.idea === 'Dataset discovery' ? ['datasets'] : [] })),
  matchedWords: ['datasets'],
  comparisons: [
    { concept: 'Dataset', options: [dataset, alternative], suggestedTerm: dataset.id, reason: 'Matched datasets.' },
  ],
};
const exported: OntologyReport = {
  ...directory,
  turtle: '[] a dcat:Dataset .',
  basketJson: '{"terms":["dcat:Dataset"]}',
};
const request = vi.mocked(exploreVocabularies);

function deferredReport() {
  let resolve!: (report: OntologyReport) => void;
  const promise = new Promise<OntologyReport>((complete) => {
    resolve = complete;
  });
  return { promise, resolve };
}

function submit(text: string) {
  fireEvent.change(screen.getByRole('textbox', { name: 'Find vocabulary terms' }), { target: { value: text } });
  fireEvent.click(screen.getByRole('button', { name: 'Search' }));
}

describe('VocabularyExplorerPage', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    window.localStorage.clear();
    request.mockReset();
    request.mockImplementation(async (query) => {
      if (query.selectedTerms?.length) return exported;
      if (query.description || query.concept || query.vocabulary) return found;
      return directory;
    });
    window.history.replaceState(null, '', '/vocabularies?branch=review');
  });
  afterEach(() => {
    cleanup();
    vi.unstubAllGlobals();
    clearCredential();
    window.history.replaceState(null, '', '/');
  });

  it('takes an explicit Search to the report even after live results are ready', async () => {
    render(<VocabularyExplorerPage />);
    const heading = await screen.findByRole('heading', { name: 'Discovery report' });
    const scroll = vi.fn();
    heading.scrollIntoView = scroll;
    const input = screen.getByRole('textbox', { name: 'Find vocabulary terms' });
    input.focus();
    fireEvent.change(input, { target: { value: 'datasets' } });
    await screen.findByRole('checkbox', { name: 'Select dcat:Dataset' });
    expect(document.activeElement).toBe(input);
    expect(scroll).not.toHaveBeenCalled();
    const search = screen.getByRole('button', { name: 'Search' });
    request.mockClear();
    for (let click = 1; click <= 2; click++) {
      search.focus();
      fireEvent.click(search);
      expect(document.activeElement).toBe(heading);
      expect(scroll).toHaveBeenCalledTimes(click);
    }
    expect(request).not.toHaveBeenCalled();
  });

  it('explains an empty Search and accepts a vocabulary filter without text', async () => {
    render(<VocabularyExplorerPage />);
    const heading = await screen.findByRole('heading', { name: 'Discovery report' });
    const search = screen.getByRole('button', { name: 'Search' });
    const input = screen.getByRole('textbox', { name: 'Find vocabulary terms' });
    fireEvent.change(input, { target: { value: '   ' } });
    search.focus();
    fireEvent.click(search);
    expect(document.activeElement).toBe(input);
    expect(screen.getByRole('alert').textContent).toMatch(/domain|term/i);
    expect(request).toHaveBeenCalledTimes(1);
    await selectOption('Vocabulary', dcat.name);
    await screen.findByRole('checkbox', { name: 'Select dcat:Dataset' });
    expect(screen.queryByRole('alert')).toBeNull();
    fireEvent.click(search);
    expect(document.activeElement).toBe(heading);
    expect(request).toHaveBeenCalledTimes(2);
    await selectOption('Concept', 'Dataset');
    expect(request).toHaveBeenLastCalledWith(
      expect.objectContaining({ vocabulary: 'dcat', concept: 'Dataset' }),
      expect.objectContaining({ branch: 'review' }),
    );
    fireEvent.click(screen.getByRole('button', { name: 'Clear search' }));
    expect(screen.queryByRole('alert')).toBeNull();
    expect(screen.getByRole('combobox', { name: 'Vocabulary' }).textContent).toBe('All vocabularies');
    expect(screen.getByRole('combobox', { name: 'Concept' }).textContent).toBe('All concepts');
  });

  it('submits new text immediately and reuses an in-flight search', async () => {
    const pending = deferredReport();
    request.mockImplementation(async (query) => (query.description ? pending.promise : directory));
    render(<VocabularyExplorerPage />);
    expect(screen.getByRole('status').textContent).toContain('Loading vocabularies…');
    const heading = await screen.findByRole('heading', { name: 'Discovery report' });
    expect(screen.queryByText('Loading vocabularies…')).toBeNull();
    submit('datasets');
    expect(screen.getByText('Finding terms…')).toBeDefined();
    expect(request).toHaveBeenLastCalledWith(expect.objectContaining({ description: 'datasets' }), expect.anything());
    expect(document.activeElement).toBe(heading);
    fireEvent.click(screen.getByRole('button', { name: 'Search' }));
    expect(request).toHaveBeenCalledTimes(2);
    const input = screen.getByRole('textbox', { name: 'Find vocabulary terms' });
    input.focus();
    await act(async () => pending.resolve(found));
    expect(screen.queryByText('Finding terms…')).toBeNull();
    expect(document.activeElement).toBe(input);
  });

  it('retries a failed search when the same text is submitted again', async () => {
    render(<VocabularyExplorerPage />);
    const heading = await screen.findByRole('heading', { name: 'Discovery report' });
    request.mockRejectedValueOnce(new Error('Search unavailable'));
    submit('datasets');
    expect((await screen.findByRole('alert')).textContent).toContain('Search unavailable');
    fireEvent.click(screen.getByRole('button', { name: 'Search' }));
    await screen.findByRole('checkbox', { name: 'Select dcat:Dataset' });
    expect(document.activeElement).toBe(heading);
    expect(request).toHaveBeenCalledTimes(3);
  });

  it('browses by vocabulary or concept and returns to the directory', async () => {
    render(<VocabularyExplorerPage />);
    fireEvent.click(await screen.findByRole('button', { name: /Data Catalog Vocabulary/ }));
    expect(await screen.findByRole('link', { name: 'Data Catalog Vocabulary specification' })).toBeDefined();
    expect(request).toHaveBeenLastCalledWith(expect.objectContaining({ vocabulary: 'dcat' }), expect.anything());
    const suggestion = screen.getByRole('button', { name: /^Open Schema.org/ });
    expect(document.activeElement).toBe(screen.getByRole('heading', { name: 'dcat Data Catalog Vocabulary' }));
    expect(screen.getByText(dcat.useWhen).closest('details')).toBeNull();
    expect(screen.getByText(dcat.considerAlternativesWhen).closest('details')).toBeNull();
    expect(suggestion.closest('details')?.open).toBe(true);
    expect(suggestion.textContent).not.toContain('matching term');
    fireEvent.click(screen.getByRole('button', { name: 'Clear search' }));
    fireEvent.click(screen.getByRole('tab', { name: 'Concepts' }));
    const concept = screen.getByRole('button', { name: 'Dataset' });
    concept.focus();
    fireEvent.click(concept);
    expect(document.activeElement).toBe(screen.getByRole('heading', { name: 'Discovery report' }));
    expect(await screen.findByRole('checkbox', { name: 'Select dcat:Dataset' })).toBeDefined();
    expect(request).toHaveBeenLastCalledWith(
      expect.objectContaining({ concept: 'Dataset' }),
      expect.objectContaining({ branch: 'review' }),
    );
    expect(screen.getByText('Matched datasets')).toBeDefined();
  });

  it('opens an editable sample report from the empty workspace', async () => {
    render(<VocabularyExplorerPage />);
    fireEvent.click(await screen.findByRole('button', { name: 'Kiln firings' }));
    await screen.findByRole('heading', { name: 'Ideas matched to your domain (1)' });
    expect(screen.getByRole('tab', { name: 'Idea report (1)' }).getAttribute('aria-selected')).toBe('true');
    expect((screen.getByRole('textbox') as HTMLTextAreaElement).value).toBe(kilnSample.description);
    expect(request).toHaveBeenLastCalledWith(
      expect.objectContaining({ sample: 'kiln-firings', description: kilnSample.description }),
      expect.anything(),
    );
    const input = screen.getByRole('textbox') as HTMLTextAreaElement;
    fireEvent.change(input, { target: { value: 'My edited firing description.' } });
    fireEvent.click(screen.getByRole('button', { name: 'Reset sample text' }));
    expect(input.value).toBe(kilnSample.description);
    await selectOption('Sample domain', 'Custom domain');
    expect(input.value).toBe('');
    expect(document.activeElement).toBe(input);
  });

  it('compares terms, preserves the selection across searches, and downloads the server export', async () => {
    render(<VocabularyExplorerPage />);
    await screen.findByRole('tab', { name: 'Vocabularies' });
    submit('Kiln crews publish datasets');
    fireEvent.click(await screen.findByRole('checkbox', { name: 'Select dcat:Dataset' }));
    fireEvent.click(screen.getByRole('tab', { name: 'Compare (1)' }));
    expect(screen.getByText(/Matched datasets\./)).toBeDefined();
    fireEvent.click(screen.getByRole('checkbox', { name: 'Select schema:Dataset' }));
    submit('dcat:Dataset');
    fireEvent.click(await screen.findByRole('tab', { name: 'Terms (1)' }));
    expect(await screen.findByRole('checkbox', { name: 'Select dcat:Dataset', checked: true })).toBeDefined();
    fireEvent.click(screen.getByRole('button', { name: 'Download JSON' }));
    await waitFor(() =>
      expect(download).toHaveBeenCalledWith('vocabulary-selection.json', exported.basketJson, 'application/json'),
    );
    expect(request).toHaveBeenLastCalledWith(
      { selectedTerms: ['dcat:Dataset', 'schema:Dataset'], description: 'dcat:Dataset' },
      expect.objectContaining({ branch: 'review' }),
    );
    fireEvent.click(screen.getByRole('button', { name: 'Download Turtle' }));
    await waitFor(() =>
      expect(download).toHaveBeenCalledWith('vocabulary-selection.ttl', exported.turtle, 'text/turtle'),
    );
  });

  it('makes all vocabulary scores, idea assessments, and distinct report downloads available', async () => {
    render(<VocabularyExplorerPage />);
    fireEvent.click(await screen.findByRole('tab', { name: 'Idea report (0)' }));
    expect(screen.getByRole('heading', { name: 'Other ideas to consider (2)' })).toBeDefined();
    submit('datasets');
    await screen.findByRole('heading', { name: 'Ideas matched to your domain (1)' });
    const navigation = within(screen.getByRole('region', { name: 'Browse the catalog' }));
    function visibleScores() {
      return within(screen.getByRole('region', { name: 'Browse the catalog' }))
        .getAllByRole('button', { pressed: false })
        .map((button) => button.textContent);
    }
    expect(visibleScores()).toEqual([expect.stringContaining('1 of 2'), expect.stringContaining('0 of 3')]);
    fireEvent.click(navigation.getByRole('checkbox', { name: 'Most matches first' }));
    await waitFor(() =>
      expect(visibleScores()).toEqual([expect.stringContaining('0 of 3'), expect.stringContaining('1 of 2')]),
    );
    fireEvent.click(screen.getByText('Dataset discovery'));
    expect(screen.getByText('Supports catalog exchange.')).toBeDefined();
    const suggested = screen.getByRole('checkbox', { name: 'Select dcat:Dataset' }).closest('li');
    expect(suggested?.textContent).toContain('Suggested');
    expect(screen.getByRole('checkbox', { name: 'Select schema:Dataset' }).closest('li')?.textContent).not.toContain(
      'Suggested',
    );
    expect(screen.getByRole('checkbox', { name: 'Select schema:Dataset' })).toBeDefined();
    fireEvent.click(screen.getByRole('button', { name: 'Download report (JSON)' }));
    expect(download).toHaveBeenCalledWith('vocabulary-report.json', JSON.stringify(found, null, 2), 'application/json');
    request.mockResolvedValue({
      ...found,
      ideaReports: [found.ideaReports[0], { ...ideas[1], matchedWords: ['date'] }],
    });
    submit('datasets with dates');
    await screen.findByRole('tab', { name: 'Idea report (2)' });
    expect(screen.getByRole('heading', { name: 'Ideas matched to your domain (2)' })).toBeDefined();
  });

  it('keeps catalog navigation and keyboard focus while a sorted report loads', async () => {
    const sorted = deferredReport();
    request.mockImplementation(async (query) =>
      query.catalogOrder ? sorted.promise : query.description ? found : directory,
    );
    render(<VocabularyExplorerPage />);
    await screen.findByRole('button', { name: 'Kiln firings' });
    submit('datasets');
    await screen.findByRole('tab', { name: 'Terms (1)' });
    fireEvent.click(screen.getByRole('button', { name: 'Expand catalog' }));
    const sort = screen.getByRole('checkbox', { name: 'Most matches first' });
    sort.focus();
    fireEvent.click(sort);
    await screen.findByText('Finding terms…');
    expect(document.activeElement).toBe(sort);
    expect(screen.getByRole('button', { name: 'Collapse catalog' }).getAttribute('aria-expanded')).toBe('true');
    expect(screen.queryByRole('button', { name: 'Download report (JSON)' })).toBeNull();
    await act(async () => sorted.resolve(found));
    expect(document.activeElement).toBe(sort);
    expect(screen.getByRole('button', { name: 'Collapse catalog' }).getAttribute('aria-expanded')).toBe('true');
  });

  it('restores the edited sample, filters, view and selection when Studio reopens on the same branch', async () => {
    const page = render(<VocabularyExplorerPage />);
    await screen.findByRole('tab', { name: 'Vocabularies' });
    await selectOption('Sample domain', kilnSample.label);
    const input = screen.getByRole('textbox', { name: 'Find vocabulary terms' }) as HTMLTextAreaElement;
    expect(input.value).toBe(kilnSample.description);
    fireEvent.change(input, { target: { value: 'Edited domain with datasets.' } });
    expect(screen.queryByRole('button', { name: 'Download report (JSON)' })).toBeNull();
    await screen.findByRole('tab', { name: 'Terms (1)' });
    expect(request).toHaveBeenLastCalledWith(
      expect.objectContaining({ sample: 'kiln-firings', description: 'Edited domain with datasets.' }),
      expect.anything(),
    );
    await selectOption('Vocabulary', dcat.name);
    fireEvent.click(await screen.findByRole('checkbox', { name: 'Select dcat:Dataset' }));
    fireEvent.click(screen.getByRole('tab', { name: 'Idea report (1)' }));
    page.unmount();
    window.sessionStorage.clear();
    const restored = render(<VocabularyExplorerPage />);
    expect((screen.getByRole('textbox') as HTMLTextAreaElement).value).toBe('Edited domain with datasets.');
    expect(await screen.findByRole('heading', { name: 'Selected terms (1)' })).toBeDefined();
    expect(screen.getByRole('combobox', { name: 'Vocabulary' }).textContent).toBe(dcat.name);
    expect((await screen.findByRole('tab', { name: 'Idea report (1)' })).getAttribute('aria-selected')).toBe('true');
    fireEvent.change(screen.getByRole('textbox'), { target: { value: '' } });
    expect(screen.getByRole('combobox', { name: 'Sample domain' }).textContent).toBe('Custom domain');
    restored.unmount();
    window.history.replaceState(null, '', '/vocabularies?branch=another');
    render(<VocabularyExplorerPage />);
    await screen.findByRole('tab', { name: 'Vocabularies' });
    expect((screen.getByRole('textbox') as HTMLTextAreaElement).value).toBe('');
    expect(screen.getByText('Selected terms (0)')).toBeDefined();
  });

  it('drops a retired sample from a saved draft and preserves edits and selected terms', async () => {
    const key = 'atlas.vocabulary-explorer.review';
    window.localStorage.setItem(
      key,
      JSON.stringify({ sample: 'retired-example', description: 'My workshop draft.', selected: ['dcat:Dataset'] }),
    );
    render(<VocabularyExplorerPage />);
    await screen.findByRole('heading', { name: 'Selected terms (1)' });
    expect((screen.getByRole('textbox') as HTMLTextAreaElement).value).toBe('My workshop draft.');
    expect(screen.getByRole('combobox', { name: 'Sample domain' }).textContent).toBe('Custom domain');
    expect(request.mock.calls.some(([query]) => query.sample === 'retired-example')).toBe(false);
    expect(request).toHaveBeenLastCalledWith(
      expect.objectContaining({ description: 'My workshop draft.', sample: '' }),
      expect.anything(),
    );
    await waitFor(() =>
      expect(JSON.parse(window.localStorage.getItem(key) ?? 'null')).toMatchObject({
        sample: '',
        description: 'My workshop draft.',
        selected: ['dcat:Dataset'],
      }),
    );
  });

  it('reconciles saved terms against current profiles and exports the surviving IDs in order', async () => {
    const key = 'atlas.vocabulary-explorer.review';
    window.localStorage.setItem(
      key,
      JSON.stringify({
        selected: ['qudt:unit', 'dcat:Retired', 'dcat:Dataset', 'qudt:hasUnit', 'removed:Item'],
      }),
    );
    const qudt = { ...dcat, prefix: 'qudt', terms: [{ ...dataset, id: 'qudt:hasUnit' }] };
    const catalog = { ...directory, vocabularies: [...directory.vocabularies, { ...qudt, terms: [] }] };
    request.mockImplementation(async (query) => {
      if (query.selectedTerms?.length) return exported;
      if (query.vocabulary === 'qudt') return { ...catalog, vocabularies: [qudt] };
      if (query.vocabulary === 'dcat') return found;
      return catalog;
    });
    render(<VocabularyExplorerPage />);
    await screen.findByRole('heading', { name: 'Selected terms (2)' });
    expect(screen.getByText('2 vocabularies')).toBeDefined();
    await waitFor(() =>
      expect(JSON.parse(window.localStorage.getItem(key) ?? 'null').selected).toEqual(['qudt:hasUnit', 'dcat:Dataset']),
    );
    fireEvent.click(screen.getByRole('button', { name: 'Download JSON' }));
    await waitFor(() => expect(download).toHaveBeenCalled());
    expect(request).toHaveBeenLastCalledWith(
      expect.objectContaining({ selectedTerms: ['qudt:hasUnit', 'dcat:Dataset'] }),
      expect.anything(),
    );
    expect(request.mock.calls.filter(([q]) => q.vocabulary === 'qudt')).toHaveLength(1);
    expect(request.mock.calls.filter(([q]) => q.vocabulary === 'dcat')).toHaveLength(1);
    expect(request.mock.calls.some(([q]) => q.vocabulary === 'removed')).toBe(false);
  });

  it('keeps saved selections after a profile read fails and retries before dropping retired terms', async () => {
    const key = 'atlas.vocabulary-explorer.review';
    window.localStorage.setItem(key, JSON.stringify({ selected: ['dcat:Retired'] }));
    let unavailable = true;
    request.mockImplementation(async (query) => {
      if (query.vocabulary !== 'dcat') return directory;
      if (unavailable) throw new Error('Catalog temporarily unavailable');
      return found;
    });
    render(<VocabularyExplorerPage />);
    expect((await screen.findByRole('alert')).textContent).toContain('Catalog temporarily unavailable');
    expect(JSON.parse(window.localStorage.getItem(key) ?? 'null').selected).toEqual(['dcat:Retired']);
    unavailable = false;
    fireEvent.click(screen.getByRole('button', { name: 'Retry' }));
    fireEvent.click(await screen.findByText('Selected terms (0)'));
    const empty = within(screen.getByRole('region', { name: 'Selection' }));
    expect(empty.getByText(/choose terms/i)).toBeDefined();
    await waitFor(() => expect(JSON.parse(window.localStorage.getItem(key) ?? 'null').selected).toEqual([]));
    expect(empty.queryByRole('button', { name: 'Download JSON' })).toBeNull();
  });

  it('uses current catalog text for an unedited sample and clears it when the sample is retired', async () => {
    const first = render(<VocabularyExplorerPage />);
    fireEvent.click(await screen.findByRole('button', { name: 'Kiln firings' }));
    await screen.findByRole('heading', { name: 'Ideas matched to your domain (1)' });
    first.unmount();

    const updated = 'Technicians publish kiln readings as datasets.';
    request.mockImplementation(async (query) =>
      query.description ? found : { ...directory, samples: [{ ...kilnSample, description: updated }] },
    );
    const second = render(<VocabularyExplorerPage />);
    await screen.findByRole('heading', { name: 'Ideas matched to your domain (1)' });
    expect((screen.getByRole('textbox') as HTMLTextAreaElement).value).toBe(updated);
    second.unmount();

    request.mockClear();
    request.mockResolvedValue({ ...directory, samples: [] });
    render(<VocabularyExplorerPage />);
    await screen.findByRole('tab', { name: 'Vocabularies' });
    expect((screen.getByRole('textbox') as HTMLTextAreaElement).value).toBe('');
    expect(request.mock.calls.map(([query]) => query)).toEqual([{}]);
  });

  it('explains vocabulary use, examples and related vocabulary scores, and filters nonmatching terms', async () => {
    const resource = { ...dataset, id: 'dcat:Resource', matchedKeywords: [] };
    request.mockImplementation(async (query) =>
      query.vocabulary
        ? {
            ...found,
            vocabularies: [{ ...dcat, terms: query.matchesOnly ? [dataset] : [dataset, resource], matchedTerms: 1 }],
          }
        : query.description
          ? found
          : directory,
    );
    render(<VocabularyExplorerPage />);
    await screen.findByRole('tab', { name: 'Vocabularies' });
    submit('datasets');
    fireEvent.click(await screen.findByRole('button', { name: /Data Catalog Vocabulary/ }));
    await screen.findByRole('checkbox', { name: 'Select dcat:Resource' });
    fireEvent.click(screen.getByRole('checkbox', { name: 'Show matching terms only' }));
    await screen.findByRole('checkbox', { name: 'Select dcat:Dataset' });
    expect(screen.queryByRole('checkbox', { name: 'Select dcat:Resource' })).toBeNull();
    expect(request).toHaveBeenLastCalledWith(
      expect.objectContaining({ vocabulary: 'dcat', matchesOnly: true }),
      expect.anything(),
    );
    fireEvent.click(screen.getByRole('button', { name: 'Download report (JSON)' }));
    expect(download).toHaveBeenCalledWith('vocabulary-report.json', JSON.stringify(found, null, 2), 'application/json');
    fireEvent.click(screen.getByText('Turtle example'));
    expect(screen.getByText(dataset.exampleTurtle)).toBeDefined();
    expect(screen.getByRole('button', { name: /^Open Schema.org/ }).textContent).toContain('0 matching terms');
    fireEvent.click(screen.getByText('Vocabulary guide'));
    expect(screen.getByText(dcat.considerAlternativesWhen)).toBeDefined();
    fireEvent.click(screen.getByRole('button', { name: /^Open Schema.org/ }));
    await waitFor(() =>
      expect(request).toHaveBeenLastCalledWith(expect.objectContaining({ vocabulary: 'schema' }), expect.anything()),
    );
  });

  it('groups related vocabularies and keeps the domain and selection when opening a related profile', async () => {
    const domain = 'Theatre staff record rights and licenses.';
    const odrl = {
      ...dcat,
      prefix: 'odrl',
      name: 'Open Digital Rights Language',
      relatedVocabularies: [
        { prefix: 'dcterms', relation: 'overlap', reason: 'Attach a rights statement to a work.' },
        { prefix: 'foaf', relation: 'complement', reason: 'Name the group receiving permission.' },
        { prefix: 'schema', relation: 'overlap', reason: 'Publish a license link on the web.' },
      ],
    };
    const scoreRows = [
      ...scores,
      { prefix: 'dcterms', name: 'Dublin Core Terms', matchedTerms: 2, totalTerms: 5 },
      { prefix: 'foaf', name: 'FOAF', matchedTerms: 1, totalTerms: 4 },
      { prefix: 'odrl', name: odrl.name, matchedTerms: 0, totalTerms: 4 },
    ];
    window.localStorage.setItem(
      'atlas.vocabulary-explorer.review',
      JSON.stringify({
        description: domain,
        vocabulary: 'odrl',
        onlyMatches: true,
        selected: ['dcat:Dataset'],
      }),
    );
    request.mockImplementation(async (query) => {
      if (!query.vocabulary) return { ...directory, vocabularyScores: scoreRows };
      const target =
        query.vocabulary === 'odrl' ? odrl : { ...dcat, name: 'FOAF', prefix: 'foaf', relatedVocabularies: [] };
      return { ...found, vocabularyScores: scoreRows, vocabularies: [target] };
    });
    render(<VocabularyExplorerPage />);
    const profile = within(await screen.findByRole('region', { name: odrl.name }));
    expect(profile.getByText('Vocabulary guide').closest('details')?.open).toBe(false);
    expect(profile.getByText('Also consider').closest('details')?.open).toBe(true);
    expect(profile.getByRole('heading', { name: 'Overlaps with' })).toBeDefined();
    expect(profile.getByRole('heading', { name: 'Works alongside' })).toBeDefined();
    expect(profile.queryByRole('heading', { name: 'More specialized' })).toBeNull();
    expect(profile.getAllByRole('button').map((button) => button.textContent)).toEqual([
      expect.stringMatching(/Dublin Core Terms.*rights statement.*2 matching terms/),
      expect.stringMatching(/Schema.org.*license link.*0 matching terms/),
      expect.stringMatching(/FOAF.*group receiving permission.*1 matching term$/),
    ]);
    fireEvent.click(profile.getByRole('button', { name: /^Open FOAF/ }));
    await screen.findByRole('region', { name: 'FOAF' });
    expect(screen.queryByText('Also consider')).toBeNull();
    expect(document.activeElement).toBe(screen.getByRole('heading', { name: 'foaf FOAF' }));
    expect(request).toHaveBeenLastCalledWith(
      expect.objectContaining({ vocabulary: 'foaf', description: domain, matchesOnly: false }),
      expect.objectContaining({ branch: 'review' }),
    );
    expect(screen.getByRole('button', { name: 'Remove dcat:Dataset' })).toBeDefined();
  });

  it('restores the full vocabulary if a saved matches-only filter now has zero hits', async () => {
    window.localStorage.setItem(
      'atlas.vocabulary-explorer.review',
      JSON.stringify({ description: 'A revised domain', vocabulary: 'dcat', onlyMatches: true }),
    );
    request.mockImplementation(async (query) =>
      query.vocabulary
        ? {
            ...directory,
            vocabularies: [{ ...dcat, terms: query.matchesOnly ? [] : [{ ...dataset, matchedKeywords: [] }] }],
          }
        : directory,
    );
    render(<VocabularyExplorerPage />);
    await screen.findByRole('checkbox', { name: 'Select dcat:Dataset' });
    const filter = screen.getByRole('checkbox', { name: 'Show matching terms only', checked: false });
    expect(filter.getAttribute('aria-disabled')).toBe('true');
  });

  it('previews and copies the server selection output and clears the basket', async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText } });
    try {
      render(<VocabularyExplorerPage />);
      await screen.findByRole('tab', { name: 'Vocabularies' });
      await selectOption('Sample domain', kilnSample.label);
      fireEvent.click(await screen.findByRole('checkbox', { name: 'Select dcat:Dataset' }));
      fireEvent.click(screen.getByRole('button', { name: 'Preview exports' }));
      expect(await screen.findByText(exported.basketJson)).toBeDefined();
      expect(request).toHaveBeenLastCalledWith(
        { selectedTerms: ['dcat:Dataset'], description: kilnSample.description, sample: 'kiln-firings' },
        expect.objectContaining({ branch: 'review' }),
      );
      fireEvent.click(screen.getByRole('button', { name: 'Copy JSON' }));
      await waitFor(() => expect(writeText).toHaveBeenCalledWith(exported.basketJson));
      fireEvent.click(screen.getByRole('button', { name: 'Clear selection' }));
      expect(screen.getByText('Selected terms (0)')).toBeDefined();
      expect(screen.getByRole('checkbox', { name: 'Select dcat:Dataset', checked: false })).toBeDefined();
    } finally {
      Reflect.deleteProperty(navigator, 'clipboard');
    }
  });

  it('discards a pending export for a selection that changes', async () => {
    const pending = deferredReport();
    let signal: AbortSignal | undefined;
    request.mockImplementation(async (query, options) => {
      if (query.selectedTerms?.length) {
        signal = options?.signal;
        return pending.promise;
      }
      return query.description ? found : directory;
    });
    render(<VocabularyExplorerPage />);
    await screen.findByRole('tab', { name: 'Vocabularies' });
    submit('datasets');
    const toggle = await screen.findByRole('checkbox', { name: 'Select dcat:Dataset' });
    fireEvent.click(toggle);
    fireEvent.click(screen.getByRole('button', { name: 'Download Turtle' }));
    fireEvent.click(toggle);
    expect(signal?.aborted).toBe(true);
    await act(async () => pending.resolve(exported));
    expect(download).not.toHaveBeenCalled();
  });

  it('exports the visible draft during typing and while its search is still pending', async () => {
    const pending = deferredReport();
    const draft = 'The collection publishes kiln temperature readings.';
    request.mockImplementation(async (query) => {
      if (query.selectedTerms?.length) return exported;
      if (query.description === draft) return pending.promise;
      return query.description ? found : directory;
    });
    render(<VocabularyExplorerPage />);
    await screen.findByRole('tab', { name: 'Vocabularies' });
    submit('datasets');
    fireEvent.click(await screen.findByRole('checkbox', { name: 'Select dcat:Dataset' }));
    const textbox = screen.getByRole('textbox', { name: 'Find vocabulary terms' });
    fireEvent.change(textbox, { target: { value: draft } });
    fireEvent.click(screen.getByRole('button', { name: 'Download Turtle' }));
    await waitFor(() =>
      expect(download).toHaveBeenCalledWith('vocabulary-selection.ttl', exported.turtle, 'text/turtle'),
    );
    expect(request).toHaveBeenCalledWith({ description: draft, selectedTerms: ['dcat:Dataset'] }, expect.anything());
    fireEvent.click(screen.getByRole('button', { name: 'Search' }));
    await waitFor(() =>
      expect(request).toHaveBeenCalledWith(
        expect.objectContaining({ description: draft, vocabulary: '' }),
        expect.anything(),
      ),
    );
    fireEvent.click(screen.getByRole('button', { name: 'Download JSON' }));
    await waitFor(() =>
      expect(download).toHaveBeenCalledWith('vocabulary-selection.json', exported.basketJson, 'application/json'),
    );
    await act(async () => pending.resolve(found));
  });

  it('selects just the visible export for manual copying when both clipboard methods are denied', async () => {
    const denied = () => {
      throw new Error('Clipboard denied');
    };
    Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: denied } });
    const execCommand = Object.getOwnPropertyDescriptor(document, 'execCommand');
    Object.defineProperty(document, 'execCommand', { configurable: true, value: denied });
    try {
      render(<VocabularyExplorerPage />);
      await screen.findByRole('tab', { name: 'Vocabularies' });
      submit('datasets');
      fireEvent.click(await screen.findByRole('checkbox', { name: 'Select dcat:Dataset' }));
      fireEvent.click(screen.getByRole('button', { name: 'Preview exports' }));
      await screen.findByText(exported.basketJson);
      for (const [label, content] of [
        ['Turtle', exported.turtle],
        ['JSON', exported.basketJson],
      ]) {
        fireEvent.click(screen.getByRole('button', { name: 'Copy ' + label }));
        await waitFor(() => expect(window.getSelection()?.toString()).toBe(content));
      }
      expect(screen.getAllByRole('button', { name: /press.+to copy/i })).toHaveLength(2);
    } finally {
      window.getSelection()?.removeAllRanges();
      Reflect.deleteProperty(navigator, 'clipboard');
      if (execCommand) Object.defineProperty(document, 'execCommand', execCommand);
      else Reflect.deleteProperty(document, 'execCommand');
    }
  });

  it('shows recoverable errors, refetches when the credential changes, and ignores abandoned search results', async () => {
    const delayed = deferredReport();
    const empty: OntologyReport = { ...directory, vocabularies: [], concepts: [] };
    request
      .mockRejectedValueOnce(new Error('Unavailable'))
      .mockResolvedValueOnce(directory)
      .mockImplementation(async (query) =>
        query.description === 'earlier' ? delayed.promise : query.description ? empty : directory,
      );
    render(<VocabularyExplorerPage />);
    expect((await screen.findByRole('alert')).textContent).toContain('Unavailable');
    fireEvent.click(screen.getByRole('button', { name: 'Retry' }));
    await screen.findByRole('tab', { name: 'Vocabularies' });
    act(() => setCredential('test-reader'));
    await waitFor(() => expect(request).toHaveBeenCalledTimes(3));
    submit('earlier');
    await screen.findByText('Finding terms…');
    submit('later');
    expect(await screen.findByText('No matching terms')).toBeDefined();
    await act(async () => delayed.resolve(found));
    expect(screen.queryByRole('checkbox', { name: 'Select dcat:Dataset' })).toBeNull();
    expect(screen.getByText('No matching terms')).toBeDefined();
  });
});
