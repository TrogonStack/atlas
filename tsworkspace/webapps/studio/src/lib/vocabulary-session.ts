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
