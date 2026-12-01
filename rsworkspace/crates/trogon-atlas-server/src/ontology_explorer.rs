use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
};

use serde_json::json;
use tonic::Status;
use trogon_atlas_proto as pb;

use crate::{
    ontology_catalog::{Term, Vocabulary, VOCABULARIES},
    ontology_ideas::idea_report,
    ontology_keywords::{normalize, term_match},
    ontology_samples::samples,
};

fn canonical_identifier(id: &str) -> &str {
    match id {
        "qudt:unit" => "qudt:hasUnit",
        "http://qudt.org/schema/qudt/unit" => "http://qudt.org/schema/qudt/hasUnit",
        _ => id,
    }
}

enum TermSearch<'a> {
    Browse,
    Identifier(&'a str),
    Text { raw: &'a str, normalized: String },
}

impl<'a> TermSearch<'a> {
    fn parse(description: &'a str) -> Self {
        let raw = description.trim();
        if raw.is_empty() {
            return Self::Browse;
        }
        let identifier = raw
            .strip_prefix('<')
            .and_then(|text| text.strip_suffix('>'))
            .unwrap_or(raw);
        if !identifier.contains(char::is_whitespace)
            && identifier
                .split_once(':')
                .is_some_and(|(prefix, local)| !prefix.is_empty() && !local.is_empty())
        {
            return Self::Identifier(canonical_identifier(identifier));
        }
        Self::Text {
            raw,
            normalized: normalize(raw),
        }
    }

    fn evidence(&self, term: &Term, id: &str, iri: &str) -> Vec<String> {
        match self {
            Self::Browse => Vec::new(),
            Self::Identifier(query) => {
                if *query == id || *query == iri {
                    vec![(*query).to_owned()]
                } else {
                    Vec::new()
                }
            }
            Self::Text { raw, normalized } => term_match(term.keywords, normalized)
                .or_else(|| {
                    let identifier_spelling = raw
                        .as_bytes()
                        .iter()
                        .skip(1)
                        .any(|ch| ch.is_ascii_uppercase() || *ch == b'_');
                    (*raw == term.local && identifier_spelling).then_some(term.local)
                })
                .map(str::to_owned)
                .into_iter()
                .collect(),
        }
    }
}

fn describe_term(
    vocabulary: &Vocabulary,
    term: &Term,
    search: &TermSearch<'_>,
) -> pb::OntologyTerm {
    let id = format!("{}:{}", vocabulary.prefix, term.local);
    let iri = format!("{}{}", vocabulary.namespace, term.local);
    let matched_keywords = search.evidence(term, &id, &iri);
    pb::OntologyTerm {
        id,
        iri,
        kind: term.kind().to_owned(),
        concept: term.concept.to_owned(),
        guidance: term.guidance.to_owned(),
        matched_keywords,
        example_turtle: vocabulary.example_turtle(term),
    }
}

fn vocabulary_report(v: &Vocabulary, search: &TermSearch<'_>) -> pb::OntologyVocabulary {
    let terms: Vec<_> = v
        .terms
        .iter()
        .map(|term| describe_term(v, term, search))
        .collect();
    pb::OntologyVocabulary {
        prefix: v.prefix.to_owned(),
        name: v.name.to_owned(),
        namespace: v.namespace.to_owned(),
        specification: v.specification.to_owned(),
        total_terms: u32::try_from(terms.len()).unwrap_or(u32::MAX),
        matched_terms: match_count(&terms),
        terms,
        overview: v.overview.to_owned(),
        maintainer: v.maintainer.to_owned(),
        size_note: v.size_note.to_owned(),
        use_when: v.use_when.to_owned(),
        consider_alternatives_when: v.consider_alternatives_when.to_owned(),
        related_vocabularies: v
            .related
            .iter()
            .map(|link| pb::OntologyRelatedVocabulary {
                prefix: link.prefix.to_owned(),
                relation: link.relation.to_owned(),
                reason: link.reason.to_owned(),
            })
            .collect(),
    }
}

fn match_count(terms: &[pb::OntologyTerm]) -> u32 {
    u32::try_from(
        terms
            .iter()
            .filter(|term| !term.matched_keywords.is_empty())
            .count(),
    )
    .unwrap_or(u32::MAX)
}

fn comparisons(
    active_concepts: &BTreeSet<&str>,
    catalog: &[pb::OntologyVocabulary],
    search: &TermSearch<'_>,
) -> Vec<pb::OntologyComparison> {
    let mut groups = BTreeMap::<&str, Vec<(&str, &pb::OntologyTerm)>>::new();
    for vocabulary in catalog {
        for term in &vocabulary.terms {
            if active_concepts.contains(term.concept.as_str()) {
                groups
                    .entry(&term.concept)
                    .or_default()
                    .push((&vocabulary.prefix, term));
            }
        }
    }
    groups
        .into_iter()
        .filter_map(|(concept, mut options)| {
            options.sort_by_key(|(_, term)| std::cmp::Reverse(term.matched_keywords.len()));
            let [(first_prefix, best), (_, runner_up), ..] = options.as_slice() else {
                return None;
            };
            let exact_match =
                matches!(search, TermSearch::Identifier(_)) && !best.matched_keywords.is_empty();
            if !exact_match && options.iter().all(|(prefix, _)| prefix == first_prefix) {
                return None;
            }
            let (suggested_term, reason) = if exact_match {
                (
                    best.id.clone(),
                    format!("Matched the exact identifier {}.", best.matched_keywords[0]),
                )
            } else if best.matched_keywords.len() > runner_up.matched_keywords.len() {
                (
                    best.id.clone(),
                    format!("Matched {}.", best.matched_keywords.join(", ")),
                )
            } else {
                (String::new(), String::new())
            };
            Some(pb::OntologyComparison {
                concept: concept.to_owned(),
                options: options.into_iter().map(|(_, term)| term.clone()).collect(),
                suggested_term,
                reason,
            })
        })
        .collect()
}

fn export_selection(
    sample: &str,
    description: &str,
    selected_terms: &[String],
) -> Result<(String, String), Status> {
    if selected_terms.is_empty() {
        return Ok((String::new(), String::new()));
    }
    let mut declarations = String::from("@prefix ex: <https://example.org/model/> .\n@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n");
    let mut references = String::new();
    let mut examples = String::new();
    let mut properties = String::new();
    let mut vocabularies = Vec::new();
    let mut terms = Vec::new();
    let mut prefixes = BTreeSet::new();
    let mut seen = BTreeSet::new();
    for (index, id) in selected_terms.iter().enumerate() {
        let id = canonical_identifier(id);
        if !seen.insert(id) {
            continue;
        }
        let (vocabulary, term) = id
            .split_once(':')
            .and_then(|(prefix, local)| {
                let vocabulary = VOCABULARIES.iter().find(|v| v.prefix == prefix)?;
                let term = vocabulary.terms.iter().find(|t| t.local == local)?;
                Some((vocabulary, term))
            })
            .ok_or_else(|| {
                Status::invalid_argument(format!(
                    "selected_terms[{index}] must be an exact catalog ID such as schema:Person"
                ))
            })?;
        if prefixes.insert(vocabulary.prefix) {
            let _ = writeln!(
                declarations,
                "@prefix {}: <{}> .",
                vocabulary.prefix, vocabulary.namespace
            );
            vocabularies.push(json!({
                "prefix": vocabulary.prefix, "namespace": vocabulary.namespace, "name": vocabulary.name
            }));
        }
        terms.push(json!({
            "id": id,
            "kind": term.kind(),
            "definition": term.guidance,
        }));
        // A reference works for either kind of term without assuming a property's domain or range.
        let _ = writeln!(
            references,
            "<> <http://purl.org/dc/terms/references> {id} ."
        );
        if term.is_class {
            let _ = writeln!(
                examples,
                "ex:{}_{} a {id} ; rdfs:label \"Sample {}\" .",
                vocabulary.prefix, term.local, term.local
            );
        } else {
            let _ = writeln!(properties, "# {id}  {}", term.guidance);
        }
    }
    if !examples.is_empty() {
        references.push_str("\n# Example instances\n");
        references.push_str(&examples);
    }
    if !properties.is_empty() {
        references.push_str("\n# Selected properties\n");
        references.push_str(&properties);
    }
    let basket = json!({
        "format": "atlas-vocabulary-selection",
        "version": 1,
        "domain": sample,
        "description": description,
        "vocabularies": vocabularies,
        "terms": terms,
    });
    Ok((format!("{declarations}\n{references}"), basket.to_string()))
}

pub(super) fn explore(
    request: &pb::ExploreVocabulariesRequest,
) -> Result<pb::ExploreVocabulariesResponse, Status> {
    request.validate_size().map_err(Status::invalid_argument)?;
    let prefix = request.vocabulary.as_str();
    if !prefix.is_empty() && !VOCABULARIES.iter().any(|v| v.prefix == prefix) {
        return Err(Status::invalid_argument(
            "unknown vocabulary prefix; send an empty request to list prefixes",
        ));
    }
    let available: BTreeSet<_> = VOCABULARIES
        .iter()
        .flat_map(|v| v.terms.iter().map(|term| term.concept))
        .collect();
    let concept = request.concept.trim();
    let concept = if concept.is_empty() {
        None
    } else {
        Some(
            available
                .iter()
                .copied()
                .find(|name| name.eq_ignore_ascii_case(concept))
                .ok_or_else(|| {
                    Status::invalid_argument(
                        "unknown concept; send an empty request to list concepts",
                    )
                })?,
        )
    };
    let samples = samples();
    let sample = if request.sample.is_empty() {
        "own"
    } else {
        request.sample.as_str()
    };
    let description = if sample == "own" {
        request.description.as_str()
    } else {
        let preset = samples
            .iter()
            .find(|item| item.id == sample)
            .ok_or_else(|| {
                Status::invalid_argument(
                    "unknown sample; send an empty request to list sample domains",
                )
            })?;
        if request.description.is_empty() {
            &preset.description
        } else {
            &request.description
        }
    };
    let (turtle, basket_json) = export_selection(sample, description, &request.selected_terms)?;
    let search = TermSearch::parse(description);
    let has_description = !matches!(search, TermSearch::Browse);
    let browsing = !prefix.is_empty() || concept.is_some();
    let summary_only = !has_description && !browsing;
    let mut vocabularies: Vec<_> = VOCABULARIES
        .iter()
        .map(|v| vocabulary_report(v, &search))
        .collect();

    // Global findings describe the domain even when a client opens one vocabulary or concept.
    let vocabulary_scores = vocabularies
        .iter()
        .map(|v| pb::OntologyVocabularyScore {
            prefix: v.prefix.clone(),
            name: v.name.clone(),
            matched_terms: v.matched_terms,
            total_terms: v.total_terms,
        })
        .collect();
    let matched_words = vocabularies
        .iter()
        .flat_map(|v| &v.terms)
        .flat_map(|term| &term.matched_keywords)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .cloned()
        .collect();
    let prose = if matches!(search, TermSearch::Identifier(_)) {
        ""
    } else {
        description
    };
    let idea_reports = idea_report(prose, &vocabularies);

    let mut active_concepts = BTreeSet::new();
    for v in &vocabularies {
        if (!prefix.is_empty() && prefix != v.prefix) || summary_only {
            continue;
        }
        for term in &v.terms {
            if concept.is_none_or(|name| name == term.concept)
                && (!has_description || concept.is_some() || !term.matched_keywords.is_empty())
            {
                active_concepts.insert(term.concept.as_str());
            }
        }
    }
    let comparisons = comparisons(&active_concepts, &vocabularies, &search);
    vocabularies.retain_mut(|v| {
        if !prefix.is_empty() && v.prefix != prefix {
            return false;
        }
        if let Some(name) = concept {
            v.terms.retain(|term| term.concept == name);
            v.matched_terms = match_count(&v.terms);
            if v.terms.is_empty() {
                return false;
            }
        }
        if !browsing || request.matches_only {
            v.terms.retain(|term| !term.matched_keywords.is_empty());
        }
        if !request.catalog_order {
            v.terms
                .sort_by_key(|term| std::cmp::Reverse(term.matched_keywords.len()));
        }
        true
    });
    if !request.catalog_order {
        vocabularies.sort_by_key(|v| std::cmp::Reverse(v.matched_terms));
    }
    Ok(pb::ExploreVocabulariesResponse {
        vocabularies,
        comparisons,
        turtle,
        basket_json,
        concepts: if summary_only {
            available.into_iter().map(str::to_owned).collect()
        } else {
            Vec::new()
        },
        vocabulary_scores,
        matched_words,
        idea_reports,
        description: description.to_owned(),
        sample: sample.to_owned(),
        samples: if summary_only { samples } else { Vec::new() },
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn identifier_search_resolves_only_the_exact_term_and_preserves_comparison_context() {
        for (query, id, related) in [
            (
                "prov:wasDerivedFrom",
                "prov:wasDerivedFrom",
                "prov:wasRevisionOf",
            ),
            ("https://schema.org/Person", "schema:Person", "foaf:Person"),
            (
                "<http://www.w3.org/ns/dcat#Dataset>",
                "dcat:Dataset",
                "dcat:dataset",
            ),
            ("dcat:dataset", "dcat:dataset", "schema:Dataset"),
        ] {
            let report = explore(&pb::ExploreVocabulariesRequest {
                description: query.to_owned(),
                ..Default::default()
            })
            .unwrap();
            let terms: Vec<_> = report.vocabularies.iter().flat_map(|v| &v.terms).collect();
            let [term] = terms.as_slice() else {
                panic!("expected one exact match for {query}");
            };
            assert_eq!(term.id, id);
            assert_eq!(term.matched_keywords, [query.trim_matches(['<', '>'])]);
            assert_eq!(report.vocabularies[0].matched_terms, 1);
            let [comparison] = report.comparisons.as_slice() else {
                panic!("expected alternatives for {query}");
            };
            assert_eq!(comparison.suggested_term, id);
            assert!(comparison.reason.contains("identifier"));
            assert!(comparison.options.iter().any(|option| option.id == related));
        }
    }

    #[test]
    fn identifier_search_does_not_fall_back_to_words_in_unrecognized_ids() {
        for query in [
            "other:Person",
            "schema:PERSON",
            "https://example.test/datasets",
        ] {
            let report = explore(&pb::ExploreVocabulariesRequest {
                description: query.to_owned(),
                ..Default::default()
            })
            .unwrap();
            assert!(
                report
                    .vocabularies
                    .iter()
                    .all(|v| v.matched_terms == 0 && v.terms.is_empty()),
                "{query}"
            );
        }
    }

    #[test]
    fn bare_local_name_search_also_finds_terms_without_that_keyword() {
        let report = explore(&pb::ExploreVocabulariesRequest {
            description: "wasDerivedFrom".to_owned(),
            ..Default::default()
        })
        .unwrap();
        assert!(report
            .vocabularies
            .iter()
            .flat_map(|v| &v.terms)
            .any(|term| term.id == "prov:wasDerivedFrom"));
    }

    #[test]
    fn compare_matches_words_and_phrases_across_punctuation() {
        let found = explore(&pb::ExploreVocabulariesRequest {
            description: "A patient's MAP-location and address.".into(),
            ..Default::default()
        })
        .unwrap();
        assert!(found
            .vocabularies
            .windows(2)
            .all(|pair| pair[0].matched_terms >= pair[1].matched_terms));
        let terms = found
            .vocabularies
            .iter()
            .flat_map(|v| &v.terms)
            .collect::<Vec<_>>();
        for (id, evidence) in [
            ("schema:GeoCoordinates", "map location"),
            ("schema:PostalAddress", "address"),
            ("schema:Patient", "patient"),
        ] {
            assert_eq!(
                terms
                    .iter()
                    .find(|term| term.id == id)
                    .unwrap()
                    .matched_keywords,
                [evidence]
            );
        }
        let location = found
            .idea_reports
            .iter()
            .find(|row| row.idea == "Where")
            .unwrap();
        assert_eq!(location.suggested_term, "schema:GeoCoordinates");
        assert!(location.reason.contains("map location"));

        let missed = explore(&pb::ExploreVocabulariesRequest {
            description: "impatient".into(),
            ..Default::default()
        })
        .unwrap();
        assert!(missed
            .vocabularies
            .iter()
            .all(|v| v.terms.is_empty() && v.matched_terms == 0));
        assert_eq!(missed.comparisons, Vec::<pb::OntologyComparison>::new());
    }

    #[test]
    fn compare_by_concept_preserves_distinct_kinds_and_refuses_to_break_ties() {
        let report = explore(&pb::ExploreVocabulariesRequest {
            concept: "dataset".into(),
            description: "datasets".into(),
            ..Default::default()
        })
        .unwrap();
        let [comparison] = report.comparisons.as_slice() else {
            panic!("expected one comparison");
        };
        assert_eq!(comparison.concept, "Dataset");
        assert!(comparison.suggested_term.is_empty() && comparison.reason.is_empty());
        assert!(comparison
            .options
            .iter()
            .any(|t| t.id == "schema:Dataset" && t.kind == "class"));
        assert!(comparison
            .options
            .iter()
            .any(|t| t.id == "dcat:dataset" && t.kind == "property"));
        assert!(report
            .vocabularies
            .iter()
            .flat_map(|v| &v.terms)
            .all(|t| t.concept == "Dataset"));
    }

    #[test]
    fn selection_preserves_first_occurrences_and_escapes_domain_text_in_the_basket() {
        let description = "This is \"quoted\".\nΔ";
        let report = explore(&pb::ExploreVocabulariesRequest {
            description: description.into(),
            vocabulary: "org".into(),
            selected_terms: ["qudt:hasUnit", "schema:Person", "qudt:hasUnit"]
                .map(String::from)
                .to_vec(),
            ..Default::default()
        })
        .unwrap();
        let basket: serde_json::Value = serde_json::from_str(&report.basket_json).unwrap();
        assert_eq!(basket["description"], description);
        assert_eq!(basket["format"], "atlas-vocabulary-selection");
        assert_eq!(basket["version"], 1);
        assert_eq!(basket["terms"].as_array().unwrap().len(), 2);
        assert_eq!(basket["terms"][0]["id"], "qudt:hasUnit");
        assert_eq!(basket["terms"][1]["id"], "schema:Person");
        assert_eq!(
            report.turtle.matches("references> qudt:hasUnit .").count(),
            1
        );
        assert!(report.turtle.contains("# qudt:hasUnit  "));
        assert!(report
            .turtle
            .contains("ex:schema_Person a schema:Person ; rdfs:label \"Sample Person\" ."));
        assert!(!report.turtle.contains(description));
    }

    #[test]
    fn legacy_qudt_unit_spelling_resolves_and_exports_the_current_property() {
        for query in ["qudt:unit", "<http://qudt.org/schema/qudt/unit>"] {
            let report = explore(&pb::ExploreVocabulariesRequest {
                description: query.into(),
                selected_terms: vec!["qudt:unit".into(), "qudt:hasUnit".into()],
                ..Default::default()
            })
            .unwrap();
            let terms: Vec<_> = report.vocabularies.iter().flat_map(|v| &v.terms).collect();
            assert_eq!(terms.len(), 1);
            assert_eq!(terms[0].id, "qudt:hasUnit");
            let basket: serde_json::Value = serde_json::from_str(&report.basket_json).unwrap();
            assert_eq!(basket["terms"].as_array().unwrap().len(), 1);
            assert_eq!(basket["terms"][0]["id"], "qudt:hasUnit");
        }
    }

    #[test]
    fn filtering_terms_preserves_the_domain_report_and_catalog_order() {
        let request = pb::ExploreVocabulariesRequest {
            sample: "ferry-dispatch".into(),
            description:
                "At this location, the route geometry must stay within the dredged channel.".into(),
            selected_terms: vec!["geo:hasGeometry".into()],
            ..Default::default()
        };
        let full = explore(&request).unwrap();
        assert_eq!(full.description, request.description);
        assert_eq!(full.sample, request.sample);
        let preset = explore(&pb::ExploreVocabulariesRequest {
            sample: "ferry-dispatch".into(),
            ..Default::default()
        })
        .unwrap();
        assert!(!preset.description.is_empty() && preset.description != full.description);
        let basket: serde_json::Value = serde_json::from_str(&full.basket_json).unwrap();
        assert_eq!(basket["domain"], "ferry-dispatch");
        assert_eq!(basket["description"], request.description);
        assert_eq!(full.vocabulary_scores.len(), 12);
        assert!(full
            .vocabulary_scores
            .iter()
            .any(|row| row.matched_terms == 0));
        assert_eq!(full.idea_reports.len(), 10);
        let idea = full
            .idea_reports
            .iter()
            .find(|row| row.idea == "Where")
            .unwrap();
        assert_eq!(idea.suggested_term, "geo:hasGeometry");
        assert!(idea.reason.contains("within"));
        assert!(full
            .idea_reports
            .iter()
            .any(|row| row.matched_words.is_empty() && row.suggested_term.is_empty()));
        let filtered = explore(&pb::ExploreVocabulariesRequest {
            vocabulary: "geo".into(),
            concept: "Location".into(),
            matches_only: true,
            catalog_order: true,
            ..request
        })
        .unwrap();
        assert_eq!(full.vocabulary_scores, filtered.vocabulary_scores);
        assert_eq!(full.idea_reports, filtered.idea_reports);
        assert_eq!(full.matched_words, filtered.matched_words);
        let [geo] = filtered.vocabularies.as_slice() else {
            panic!("expected a GeoSPARQL profile")
        };
        assert!(geo
            .terms
            .iter()
            .all(|term| !term.matched_keywords.is_empty() && term.concept == "Location"));
        assert!(geo
            .terms
            .iter()
            .any(|term| term.id == "geo:hasGeometry"
                && term.example_turtle.contains("geo:hasGeometry")));
        assert!(!geo.related_vocabularies.is_empty() && !geo.use_when.is_empty());
        let ordered = explore(&pb::ExploreVocabulariesRequest {
            description: "harbor boundary".into(),
            catalog_order: true,
            ..Default::default()
        })
        .unwrap();
        assert!(ordered
            .vocabularies
            .iter()
            .map(|v| v.prefix.as_str())
            .eq(VOCABULARIES.iter().map(|v| v.prefix)));
    }

    #[test]
    fn time_comparisons_distinguish_overlapping_and_disjoint_bookings() {
        for (description, expected) in [
            ("Bookings overlap", "time:intervalOverlaps"),
            ("Bookings are disjoint", "time:intervalDisjoint"),
            ("Bookings do not overlap", "time:intervalDisjoint"),
            ("No overlapping bookings", "time:intervalDisjoint"),
            ("Bookings are non-overlapping", "time:intervalDisjoint"),
            (
                "Morning bookings do not overlap. Evening bookings overlap.",
                "",
            ),
        ] {
            let report = explore(&pb::ExploreVocabulariesRequest {
                description: description.into(),
                concept: "Time".into(),
                ..Default::default()
            })
            .unwrap();
            let comparison = report
                .comparisons
                .iter()
                .find(|c| c.concept == "Time")
                .unwrap();
            assert_eq!(comparison.suggested_term, expected, "{description}");
        }
    }

    #[test]
    fn accented_role_matches_the_same_terms_in_both_unicode_forms() {
        let role_matches = |description: &str| {
            let report = explore(&pb::ExploreVocabulariesRequest {
                description: description.into(),
                ..Default::default()
            })
            .unwrap();
            report
                .vocabularies
                .into_iter()
                .flat_map(|v| v.terms)
                .map(|term| term.id)
                .collect::<BTreeSet<_>>()
        };
        let expected = role_matches("Assign a role");
        assert!(expected.contains("org:Role") && expected.contains("sioc:Role"));
        for description in ["Assign a rôle", "Assign a ro\u{302}le"] {
            assert_eq!(role_matches(description), expected);
        }
    }

    #[test]
    fn modeling_choices_follow_the_role_an_object_or_person_plays() {
        let cases = [
            (
                "A researcher returned a card in good condition.",
                "schema:Person",
                &["schema:Product", "odrl:assignee", "odrl:Constraint"][..],
            ),
            ("A card is offered for sale.", "schema:Product", &[][..]),
            (
                "A researcher receives permission to copy a photograph.",
                "odrl:assignee",
                &["schema:IndividualProduct"][..],
            ),
            (
                "Each physical copy has an inventory tag.",
                "schema:IndividualProduct",
                &[][..],
            ),
            (
                "Who authored the inspection record?",
                "schema:author",
                &["prov:wasAttributedTo", "prov:wasAssociatedWith"][..],
            ),
            (
                "The person who performed the inspection.",
                "prov:wasAssociatedWith",
                &["prov:wasAttributedTo"][..],
            ),
            (
                "Who authored the novel?",
                "schema:author",
                &["prov:wasAttributedTo"][..],
            ),
            (
                "A license condition limits where a recording may be played.",
                "odrl:Constraint",
                &[][..],
            ),
            (
                "The club operates a maker space.",
                "org:Site",
                &["foaf:maker"][..],
            ),
        ];
        for (description, expected, excluded) in cases {
            let report = explore(&pb::ExploreVocabulariesRequest {
                description: description.into(),
                ..Default::default()
            })
            .unwrap();
            let hits: BTreeSet<_> = report
                .vocabularies
                .iter()
                .flat_map(|v| &v.terms)
                .map(|t| t.id.as_str())
                .collect();
            assert!(hits.contains(expected), "{description}: {hits:?}");
            assert!(
                excluded.iter().all(|id| !hits.contains(id)),
                "{description}: {hits:?}"
            );
        }
    }

    #[test]
    fn odrl_related_vocabulary_scores_match_the_terms_at_each_destination() {
        let request = pb::ExploreVocabulariesRequest {
            description: "Each product has a license that grants permission for reuse.".into(),
            vocabulary: "odrl".into(),
            matches_only: true,
            ..Default::default()
        };
        let report = explore(&request).unwrap();
        let [odrl] = report.vocabularies.as_slice() else {
            panic!("expected one ODRL profile");
        };
        let targets: Vec<_> = odrl
            .related_vocabularies
            .iter()
            .map(|link| (link.prefix.as_str(), link.relation.as_str()))
            .collect();
        assert_eq!(
            targets,
            [
                ("dcterms", "overlap"),
                ("schema", "overlap"),
                ("foaf", "complement")
            ]
        );
        for (prefix, _) in targets {
            let score = report
                .vocabulary_scores
                .iter()
                .find(|score| score.prefix == prefix)
                .unwrap();
            let opened = explore(&pb::ExploreVocabulariesRequest {
                vocabulary: prefix.into(),
                ..request.clone()
            })
            .unwrap();
            let [target] = opened.vocabularies.as_slice() else {
                panic!("expected the {prefix} profile");
            };
            assert_eq!(target.prefix, prefix);
            assert_eq!(target.name, score.name);
            assert_eq!(target.total_terms, score.total_terms);
            assert_eq!(target.terms.len(), score.matched_terms as usize);
            assert_eq!(target.terms.is_empty(), prefix == "foaf");
        }
    }

    #[test]
    fn catalog_is_addressable_and_fits_in_one_basket() {
        let mut ids = BTreeSet::new();
        let mut prefixes = BTreeSet::new();
        for vocabulary in VOCABULARIES {
            assert!(prefixes.insert(vocabulary.prefix));
            assert!(vocabulary.specification.starts_with("https://"));
            assert!(!vocabulary.related.is_empty());
            let mut targets = BTreeSet::new();
            for link in vocabulary.related {
                assert_ne!(link.prefix, vocabulary.prefix);
                assert!(targets.insert(link.prefix));
                assert!(VOCABULARIES
                    .iter()
                    .any(|target| target.prefix == link.prefix));
                assert!(matches!(link.relation, "overlap" | "complement" | "stepup"));
                assert_ne!(link.reason.trim(), "");
            }
            for term in vocabulary.terms {
                assert!(!term.keywords.is_empty() && !term.guidance.is_empty());
                assert!(ids.insert(format!("{}:{}", vocabulary.prefix, term.local)));
            }
        }
        let report = explore(&pb::ExploreVocabulariesRequest {
            selected_terms: ids.into_iter().collect(),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(report.vocabularies.len(), prefixes.len());
        assert_eq!(report.samples, samples());
        assert_eq!(
            report
                .vocabulary_scores
                .iter()
                .map(|row| row.total_terms)
                .sum::<u32>(),
            165
        );
        assert!(report.vocabularies.iter().all(|v| v.terms.is_empty()));
        assert!(report.concepts.contains(&"Dataset".to_owned()));
    }

    #[test]
    fn invalid_filters_selections_and_oversize_inputs_fail_atomically() {
        for input in [
            pb::ExploreVocabulariesRequest {
                sample: "missing".into(),
                ..Default::default()
            },
            pb::ExploreVocabulariesRequest {
                vocabulary: "missing".into(),
                ..Default::default()
            },
            pb::ExploreVocabulariesRequest {
                concept: "missing".into(),
                ..Default::default()
            },
            pb::ExploreVocabulariesRequest {
                selected_terms: vec!["schema:Person".into(), "schema:Missing".into()],
                ..Default::default()
            },
            pb::ExploreVocabulariesRequest {
                selected_terms: vec!["schema:Person".into(); 257],
                ..Default::default()
            },
            pb::ExploreVocabulariesRequest {
                description: "é".repeat(8193),
                ..Default::default()
            },
        ] {
            assert_eq!(
                explore(&input).unwrap_err().code(),
                tonic::Code::InvalidArgument
            );
        }
    }
}
