use std::collections::{BTreeMap, BTreeSet};

use trogon_atlas_proto as pb;

use crate::ontology_keywords::{matches_keyword, normalize, term_match, ACTIVITY_PARTICIPATION};

struct Recommendation {
    term: &'static str,
    reason: &'static str,
}

struct Rule {
    keywords: &'static [&'static str],
    choice: Recommendation,
}

struct Idea {
    name: &'static str,
    question: &'static str,
    options: &'static [(&'static str, &'static str)],
    triggers: &'static [&'static str],
    rules: &'static [Rule],
    fallback: Recommendation,
}

const IDEAS: &[Idea] = &[
    Idea {
        name: "Person",
        question: "Which individual or account needs an identity?",
        options: &[
            ("schema:Person", "Use this class for a person's public profile and descriptive details."),
            ("foaf:Person", "Use this class for a person connected to others through a social graph."),
            ("prov:Person", "Identify the individual responsible for an activity or outcome."),
            ("sioc:UserAccount", "Identify a login or posting identity associated with a person."),
            ("dcterms:Agent", "Record an agent linked to a resource when a detailed profile is unnecessary."),
        ],
        triggers: &["person", "people", "patient", "patients", "customer", "customers", "member", "members", "staff", "doctor", "nurse", "volunteer", "performer", "researcher", "collector", "collectors", "engineer", "engineers", "owner", "collaborator", "collaborators"],
        rules: &[
            Rule {
                keywords: &["follow", "follows", "friend", "friends", "knows"],
                choice: Recommendation { term: "foaf:Person", reason: "The social relationships between people call for the FOAF person model." },
            },
        ],
        fallback: Recommendation { term: "schema:Person", reason: "A general person profile can share its name and details through Schema.org." },
    },
    Idea {
        name: "Organization",
        question: "Does this organization need a public profile, an internal structure, or a provenance role?",
        options: &[
            ("schema:Organization", "Describe the organization people will encounter on the web."),
            ("foaf:Organization", "Give an organization a lightweight identity in a FOAF graph."),
            ("org:FormalOrganization", "Represent a formally established organization with a structure and roles."),
            ("org:OrganizationalUnit", "Identify a division or department within its parent organization."),
            ("prov:Organization", "Identify the organization responsible for a recorded activity."),
        ],
        triggers: &["organization", "organizations", "company", "clinic", "clinics", "society", "shop", "network", "department", "departments", "division", "divisions", "cooperative", "association", "team"],
        rules: &[
            Rule {
                keywords: &["department", "departments", "reports to", "director", "division", "divisions"],
                choice: Recommendation { term: "org:FormalOrganization", reason: "The organization has an internal structure that ORG can express through units, positions and reporting relationships." },
            },
        ],
        fallback: Recommendation { term: "schema:Organization", reason: "The organization's basic identifying information fits a Schema.org profile." },
    },
    Idea {
        name: "Who made it",
        question: "What sort of authorship or responsibility must be recorded?",
        options: &[
            ("schema:author", "Credit the author of a creative work."),
            ("dcterms:creator", "Identify the creator in a catalog or collection record."),
            ("foaf:maker", "Associate a resource with the agent that made it."),
            ("prov:wasAttributedTo", "Record which agent bears responsibility for an entity in a provenance graph."),
            ("prov:wasAssociatedWith", "Connect an activity to an agent that took part in it."),
            ("sioc:has_creator", "Connect an online contribution to the account that posted it."),
        ],
        triggers: &["creator", "author", "wrote", "written", "made", "entered", "created", "posts", "produced", "generated"],
        rules: &[
            Rule {
                keywords: ACTIVITY_PARTICIPATION,
                choice: Recommendation { term: "prov:wasAssociatedWith", reason: "The record identifies who participated in an activity." },
            },
            Rule {
                keywords: &["history", "audit", "audits", "audited", "provenance", "derived", "script", "generated", "changed", "signed off", "wrote it"],
                choice: Recommendation { term: "prov:wasAttributedTo", reason: "The creation record needs an attributable agent as part of its provenance." },
            },
            Rule {
                keywords: &["post", "posts", "thread", "threads", "forum", "replies"],
                choice: Recommendation { term: "sioc:has_creator", reason: "The creator is participating through an account in an online discussion." },
            },
            Rule {
                keywords: &["letter", "letters", "archive", "collection", "collections", "newspaper", "newspapers", "photographs", "library"],
                choice: Recommendation { term: "dcterms:creator", reason: "A collection catalog can use the Dublin Core creator relation across its records." },
            },
        ],
        fallback: Recommendation { term: "schema:author", reason: "A straightforward authorship statement fits the Schema.org author relation." },
    },
    Idea {
        name: "When",
        question: "What does the recorded time describe?",
        options: &[
            ("schema:startDate", "Give the date or time when a scheduled item begins."),
            ("dcterms:created", "Record the creation date of a cataloged resource."),
            ("prov:startedAtTime", "Timestamp the start of an activity whose provenance matters."),
            ("time:hasBeginning", "Connect a temporal entity with an instant at its beginning."),
        ],
        triggers: &["date", "dates", "time", "times", "start", "end", "when", "scheduled", "period", "appointment", "appointments", "history"],
        rules: &[
            Rule {
                keywords: &["overlap", "overlaps", "duration", "depends on", "prerequisite", "scheduled before"],
                choice: Recommendation { term: "time:hasBeginning", reason: "Comparing or ordering intervals requires an explicit temporal model." },
            },
            Rule {
                keywords: &["history", "changed", "audit", "audits", "derived", "ran"],
                choice: Recommendation { term: "prov:startedAtTime", reason: "The timestamp locates an activity in its provenance history." },
            },
            Rule {
                keywords: &["digitizing", "digitized", "created", "letters", "photographs"],
                choice: Recommendation { term: "dcterms:created", reason: "The date records the creation of a cataloged item." },
            },
        ],
        fallback: Recommendation { term: "schema:startDate", reason: "A start date is sufficient for a basic calendar description." },
    },
    Idea {
        name: "Where",
        question: "How will the application use a location?",
        options: &[
            ("schema:address", "Give the postal address for a place or contact."),
            ("schema:GeoCoordinates", "Publish a point with geographic coordinates."),
            ("org:Site", "Identify premises operated by an organization."),
            ("geo:hasGeometry", "Attach geometry for spatial queries and topological relations."),
        ],
        triggers: &["address", "addresses", "location", "venue", "venues", "region", "warehouse", "site", "sites", "clinic", "clinics", "miles", "coast", "premises"],
        rules: &[
            Rule {
                keywords: &["region", "regions", "boundary", "boundaries", "within", "inside", "miles", "area", "areas"],
                choice: Recommendation { term: "geo:hasGeometry", reason: "A spatial query needs geometry for testing boundaries, distance or containment." },
            },
            Rule {
                keywords: &["map location", "on a map", "map service", "coordinates", "latitude", "longitude"],
                choice: Recommendation { term: "schema:GeoCoordinates", reason: "A point with coordinates is sufficient for plotting the location." },
            },
            Rule {
                keywords: &["premises", "facility", "fabrication site", "maker space", "sites", "offices", "branches"],
                choice: Recommendation { term: "org:Site", reason: "ORG sites describe the facilities an organization occupies." },
            },
        ],
        fallback: Recommendation { term: "schema:address", reason: "A postal address is sufficient for the location described." },
    },
    Idea {
        name: "Category or topic",
        question: "Does the model define a classification or apply a topic to something?",
        options: &[
            ("skos:Concept", "Define a concept with labels and relations in a controlled vocabulary."),
            ("dcterms:subject", "Associate a cataloged resource with a subject."),
            ("dcat:theme", "Classify a dataset under a particular theme."),
            ("sioc:topic", "Identify the topic of a community resource such as a post."),
        ],
        triggers: &["category", "categories", "subjects", "tag", "tags", "tagged", "topic", "topics", "theme", "themes", "thesaurus", "board", "boards", "classification", "taxonomy"],
        rules: &[
            Rule {
                keywords: &["broader", "narrower", "thesaurus", "hierarchy", "synonym", "synonyms", "alternative spellings", "spellings", "alternative names", "kinds of"],
                choice: Recommendation { term: "skos:Concept", reason: "The classification needs related concepts, a hierarchy or multiple labels." },
            },
            Rule {
                keywords: &["dataset", "datasets", "portal"],
                choice: Recommendation { term: "dcat:theme", reason: "The theme describes how a dataset is classified in its catalog." },
            },
            Rule {
                keywords: &["post", "posts", "thread", "threads"],
                choice: Recommendation { term: "sioc:topic", reason: "The topic belongs to a discussion or community post." },
            },
            Rule {
                keywords: &["letter", "letters", "item", "items", "document", "documents"],
                choice: Recommendation { term: "dcterms:subject", reason: "A subject relation can connect the item to its cataloged topic." },
            },
        ],
        fallback: Recommendation { term: "skos:Concept", reason: "SKOS can give each category a reusable identity." },
    },
    Idea {
        name: "Measurement",
        question: "Does the value need a displayed unit or machine-processable unit semantics?",
        options: &[
            ("schema:QuantitativeValue", "Publish a numeric value with its unit for display."),
            ("qudt:QuantityValue", "Use a quantity value with a defined unit for calculations and conversion."),
        ],
        triggers: &["weight", "temperature", "pressure", "size", "measurement", "measurements", "kilograms", "pounds", "celsius", "fahrenheit", "centimeters", "milligrams", "liter", "miles", "volts", "megahertz", "milliwatts", "measure"],
        rules: &[
            Rule {
                keywords: &["convert", "converted", "conversion", "pounds", "fahrenheit", "units must", "must always carry"],
                choice: Recommendation { term: "qudt:QuantityValue", reason: "QUDT identifies the unit precisely when readings must be compared or converted." },
            },
            Rule {
                keywords: &["volts", "megahertz", "milliwatts"],
                choice: Recommendation { term: "qudt:QuantityValue", reason: "Engineering measurements need explicit quantities and units for consistent interpretation." },
            },
        ],
        fallback: Recommendation { term: "schema:QuantitativeValue", reason: "A numeric value and display unit fit the general Schema.org representation." },
    },
    Idea {
        name: "Usage rights",
        question: "How are permitted uses communicated or checked?",
        options: &[
            ("dcterms:license", "Link a resource to the applicable license document."),
            ("dcterms:rights", "Record the rights information that accompanies a resource."),
            ("schema:license", "Publish a discoverable license link for a web resource."),
            ("odrl:Policy", "Define machine-readable permissions, duties and prohibitions."),
        ],
        triggers: &["license", "licensed", "licenses", "rights", "copyright", "public domain", "forbid", "forbids", "allow", "permission", "lock", "remove", "reuse", "private", "share", "export rules"],
        rules: &[
            Rule {
                keywords: &["forbid", "forbids", "allow", "allows", "check", "rules", "permission", "lock", "remove", "only read", "export rules"],
                choice: Recommendation { term: "odrl:Policy", reason: "The application needs to evaluate conditions or permissions, which an ODRL policy can express." },
            },
            Rule {
                keywords: &["license", "licensed"],
                choice: Recommendation { term: "dcterms:license", reason: "The resource needs a link to the license governing its use." },
            },
        ],
        fallback: Recommendation { term: "dcterms:rights", reason: "A rights statement can convey the usage information to readers." },
    },
    Idea {
        name: "Dataset",
        question: "Who needs to discover the dataset and obtain its distributions?",
        options: &[
            ("schema:Dataset", "Publish a dataset description for web discovery."),
            ("dcat:Dataset", "Describe a dataset in a data catalog with services and distributions."),
        ],
        triggers: &["dataset", "datasets", "data portal", "data catalog"],
        rules: &[
            Rule {
                keywords: &["portal", "catalog", "download", "api", "formats", "format"],
                choice: Recommendation { term: "dcat:Dataset", reason: "The catalog needs DCAT to describe how the dataset is distributed or accessed." },
            },
        ],
        fallback: Recommendation { term: "schema:Dataset", reason: "Schema.org provides a dataset description for discovery on the web." },
    },
    Idea {
        name: "Post or comment",
        question: "Is the text a simple comment or part of a structured discussion?",
        options: &[
            ("schema:Comment", "Attach a comment to the item being discussed."),
            ("sioc:Post", "Represent a post as part of a thread or discussion container."),
        ],
        triggers: &["comment", "comments", "post", "posts", "reply", "replies", "review", "reviews", "thread", "threads", "forum"],
        rules: &[
            Rule {
                keywords: &["thread", "threads", "replies", "forum", "board", "boards"],
                choice: Recommendation { term: "sioc:Post", reason: "SIOC captures the thread and container relationships in a discussion." },
            },
        ],
        fallback: Recommendation { term: "schema:Comment", reason: "A Schema.org comment can carry a simple response." },
    },
];

pub(super) fn idea_report(
    description: &str,
    vocabularies: &[pb::OntologyVocabulary],
) -> Vec<pb::OntologyIdeaReport> {
    let text = normalize(description);
    let terms: BTreeMap<_, _> = vocabularies
        .iter()
        .flat_map(|v| &v.terms)
        .map(|term| (term.id.as_str(), term))
        .collect();
    let mut reports: Vec<_> = IDEAS
        .iter()
        .map(|idea| idea.assess(&text, &terms))
        .collect();
    reports.sort_by_key(|report| report.matched_words.is_empty());
    reports
}

impl Idea {
    fn assess(
        &self,
        text: &str,
        terms: &BTreeMap<&str, &pb::OntologyTerm>,
    ) -> pb::OntologyIdeaReport {
        let mut evidence: BTreeSet<&str> = self
            .triggers
            .iter()
            .copied()
            .filter(|word| matches_keyword(text, word))
            .collect();
        let mut options = Vec::with_capacity(self.options.len());
        let mut exact = None;
        for &(id, guidance) in self.options {
            if let Some(&term) = terms.get(id) {
                evidence.extend(term.matched_keywords.iter().map(String::as_str));
                if term
                    .matched_keywords
                    .iter()
                    .any(|word| word == &term.id || word == &term.iri)
                {
                    exact = Some(term);
                }
                options.push(pb::OntologyTerm {
                    guidance: guidance.to_owned(),
                    ..term.clone()
                });
            }
        }
        let (suggested_term, reason) = if let Some(term) = exact {
            (
                term.id.clone(),
                format!("The identifier resolves to {}.", term.id),
            )
        } else if evidence.is_empty() {
            (String::new(), String::new())
        } else if let Some((choice, word)) = self
            .rules
            .iter()
            .find_map(|rule| term_match(rule.keywords, text).map(|word| (&rule.choice, word)))
        {
            (
                choice.term.to_owned(),
                format!("{} The description mentions “{word}”.", choice.reason),
            )
        } else {
            (
                self.fallback.term.to_owned(),
                self.fallback.reason.to_owned(),
            )
        };
        pb::OntologyIdeaReport {
            idea: self.name.to_owned(),
            question: self.question.to_owned(),
            matched_words: evidence.into_iter().map(str::to_owned).collect(),
            options,
            suggested_term,
            reason,
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use crate::ontology_explorer::explore;

    fn reports(description: &str) -> Vec<pb::OntologyIdeaReport> {
        explore(&pb::ExploreVocabulariesRequest {
            description: description.to_owned(),
            ..Default::default()
        })
        .expect("valid description")
        .idea_reports
    }

    #[test]
    fn facility_and_activity_reports_identify_the_relationship_in_the_description() {
        for (description, idea, expected) in [
            (
                "The company operates a fabrication site.",
                "Where",
                "org:Site",
            ),
            (
                "We record who ran the equipment inspection.",
                "Who made it",
                "prov:wasAssociatedWith",
            ),
            (
                "We trace the history of who entered the inspection note.",
                "Who made it",
                "prov:wasAttributedTo",
            ),
            (
                "Who authored the inspection record?",
                "Who made it",
                "schema:author",
            ),
            (
                "Identify the authorship of the record.",
                "Who made it",
                "schema:author",
            ),
            (
                "Who authored the maintenance record in this audited workflow?",
                "Who made it",
                "prov:wasAttributedTo",
            ),
            (
                "The person who performed the inspection.",
                "Who made it",
                "prov:wasAssociatedWith",
            ),
            ("Who authored the novel?", "Who made it", "schema:author"),
            ("Book authorship", "Who made it", "schema:author"),
            ("Author", "Who made it", "schema:author"),
        ] {
            let rows = reports(description);
            let row = rows
                .iter()
                .find(|row| row.idea == idea)
                .expect("known idea");
            assert_eq!(row.suggested_term, expected, "{description}");
        }
    }

    #[test]
    fn all_comparison_options_and_suggestions_exist_in_the_catalog() {
        let rows = reports("");
        assert_eq!(rows.len(), IDEAS.len());
        for (idea, row) in IDEAS.iter().zip(rows) {
            assert_eq!(row.idea, idea.name);
            assert_eq!(row.options.len(), idea.options.len(), "{}", idea.name);
            assert_eq!(row.matched_words, Vec::<String>::new());
            assert_eq!(row.suggested_term, "");
            assert_eq!(row.reason, "");
            for choice in idea
                .rules
                .iter()
                .map(|rule| &rule.choice)
                .chain([&idea.fallback])
            {
                assert!(
                    row.options.iter().any(|option| option.id == choice.term),
                    "{}",
                    choice.term
                );
            }
        }
    }

    #[test]
    fn provenance_takes_priority_over_archive_and_forum_attribution() {
        let rows = reports("An archive keeps a forum post's author and a history.");
        let row = rows
            .iter()
            .find(|row| row.idea == "Who made it")
            .expect("creator idea");
        assert!(row.matched_words.iter().any(|word| word == "author"));
        assert_eq!(row.suggested_term, "prov:wasAttributedTo");
        assert!(row.reason.contains("history"));
        let unmatched = rows.partition_point(|row| !row.matched_words.is_empty());
        assert!(unmatched > 0 && unmatched < rows.len());
        assert!(rows[unmatched..]
            .iter()
            .all(|row| row.suggested_term.is_empty()));
    }

    #[test]
    fn triggers_can_recommend_a_default_without_a_direct_term_match() {
        let rows = reports("A coast");
        let place = rows
            .iter()
            .find(|row| row.idea == "Where")
            .expect("place idea");
        assert_eq!(place.matched_words, ["coast"]);
        assert!(place
            .options
            .iter()
            .all(|option| option.matched_keywords.is_empty()));
        assert_eq!(place.suggested_term, "schema:address");
        assert_ne!(place.reason, "");
    }
}
