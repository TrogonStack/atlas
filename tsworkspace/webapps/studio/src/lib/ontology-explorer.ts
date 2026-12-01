export interface OntologyQuery {
  description?: string;
  vocabulary?: string;
  concept?: string;
  sample?: string;
  selectedTerms?: string[];
  matchesOnly?: boolean;
  catalogOrder?: boolean;
}

export interface OntologyTerm {
  id: string;
  iri: string;
  kind: string;
  concept: string;
  guidance: string;
  matchedKeywords: string[];
  exampleTurtle: string;
}

export interface OntologyVocabularyScore {
  prefix: string;
  name: string;
  matchedTerms: number;
  totalTerms: number;
}

export interface OntologyVocabulary extends OntologyVocabularyScore {
  namespace: string;
  specification: string;
  terms: OntologyTerm[];
  overview: string;
  maintainer: string;
  sizeNote: string;
  useWhen: string;
  considerAlternativesWhen: string;
  relatedVocabularies: { prefix: string; relation: string; reason: string }[];
}

export interface OntologyComparison {
  concept: string;
  options: OntologyTerm[];
  suggestedTerm: string;
  reason: string;
}

export interface OntologyIdeaReport {
  idea: string;
  question: string;
  matchedWords: string[];
  options: OntologyTerm[];
  suggestedTerm: string;
  reason: string;
}

export interface OntologyReport {
  vocabularies: OntologyVocabulary[];
  comparisons: OntologyComparison[];
  ideaReports: OntologyIdeaReport[];
  vocabularyScores: OntologyVocabularyScore[];
  matchedWords: string[];
  samples: { id: string; label: string; description: string }[];
  description: string;
  sample: string;
  turtle: string;
  basketJson: string;
  concepts: string[];
}
