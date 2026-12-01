import type { OntologyReport } from './ontology-explorer';

export type VocabularyView = 'terms' | 'compare' | 'ideas';

export interface VocabularySession {
  description: string;
  sample: string;
  vocabulary: string;
  concept: string;
  view: VocabularyView;
  sortByMatches: boolean;
  onlyMatches: boolean;
  selected: string[];
}

export function readVocabularySession(key: string): VocabularySession {
  const initial: VocabularySession = {
    description: '',
    sample: '',
    vocabulary: '',
    concept: '',
    view: 'terms',
    sortByMatches: true,
    onlyMatches: false,
    selected: [],
  };
  try {
    const value = JSON.parse(window.localStorage.getItem(key) ?? 'null');
    if (!value || typeof value !== 'object') return initial;
    for (const field of ['description', 'sample', 'vocabulary', 'concept'] as const) {
      if (typeof value[field] === 'string') initial[field] = value[field];
    }
    if (value.view === 'ideas' || value.view === 'compare') initial.view = value.view;
    initial.sortByMatches = value.sortByMatches !== false;
    initial.onlyMatches = value.onlyMatches === true;
    if (Array.isArray(value.selected)) {
      initial.selected = [...new Set<string>(value.selected.filter((id: unknown) => typeof id === 'string'))].slice(
        0,
        256,
      );
    }
  } catch {
    // Blocked or outdated browser storage must not prevent discovery.
  }
  return initial;
}

export function saveVocabularySession(key: string, session: VocabularySession) {
  try {
    window.localStorage.setItem(key, JSON.stringify(session));
  } catch {
    // The current session stays available in React state.
  }
}

export async function resolveSavedTerms(
  saved: string[],
  catalog: OntologyReport,
  readProfile: (prefix: string) => Promise<OntologyReport>,
) {
  const current = new Set(catalog.ideaReports.flatMap((idea) => idea.options.map((term) => term.id)));
  const resolve = (id: string) => {
    if (id === 'qudt:unit' && current.has('qudt:hasUnit')) return 'qudt:hasUnit';
    return current.has(id) ? id : null;
  };
  const prefixes = new Set(saved.filter((id) => resolve(id) === null).map((id) => id.split(':', 1)[0]));
  await Promise.all(
    catalog.vocabularies
      .filter((v) => prefixes.has(v.prefix))
      .map(async ({ prefix }) => {
        const report = await readProfile(prefix);
        const profile = report.vocabularies.find((v) => v.prefix === prefix);
        if (!profile) throw new Error(`Atlas did not return the ${prefix} vocabulary.`);
        for (const term of profile.terms) current.add(term.id);
      }),
  );
  return new Map(saved.map((id) => [id, resolve(id)]));
}
