use trogon_atlas_proto as pb;

#[derive(clap::Args)]
pub(super) struct ExploreArgs {
    /// Domain description to match, or an exact compact term ID or full IRI to look up.
    #[arg(long, default_value = "")]
    description: String,
    /// Start from a sample ID listed by explore-vocabularies. Use --description to override its text.
    #[arg(long, default_value = "")]
    sample: String,
    /// Hide unmatched terms while browsing a vocabulary or concept.
    #[arg(long)]
    matches_only: bool,
    /// Keep vocabularies and terms in catalog order.
    #[arg(long)]
    catalog_order: bool,
    /// Show every curated term for this vocabulary prefix, such as skos.
    #[arg(long, default_value = "")]
    vocabulary: String,
    /// Browse terms for a named concept across vocabularies, such as Dataset.
    #[arg(long, default_value = "")]
    concept: String,
    /// Export a compact term ID, such as schema:Person. Repeat to select more.
    #[arg(long = "select", value_name = "PREFIX:TERM")]
    selected_terms: Vec<String>,
}

impl From<ExploreArgs> for pb::ExploreVocabulariesRequest {
    fn from(args: ExploreArgs) -> Self {
        Self {
            description: args.description,
            sample: args.sample,
            matches_only: args.matches_only,
            catalog_order: args.catalog_order,
            vocabulary: args.vocabulary,
            concept: args.concept,
            selected_terms: args.selected_terms,
        }
    }
}

pub(super) fn print_report(
    report: &pb::ExploreVocabulariesResponse,
    detail: bool,
    catalog_order: bool,
) {
    let has_description = !report.description.trim().is_empty();
    if has_description {
        println!("Domain ({})\n{}\n", report.sample, report.description);
        if report.matched_words.is_empty() {
            println!("No terms matched the description.");
        } else {
            println!(
                "Matched words ({})  {}",
                report.matched_words.len(),
                report.matched_words.join(", ")
            );
        }
    }
    let heading = if has_description {
        "Vocabulary matches"
    } else {
        "Vocabulary catalog"
    };
    println!("{heading}");
    let describe_vocabulary = |score: &pb::OntologyVocabularyScore| {
        let terms = if has_description {
            format!(
                "{} of {} terms matched",
                score.matched_terms, score.total_terms
            )
        } else {
            format!("{} catalog terms", score.total_terms)
        };
        format!("{} ({})  {terms}", score.name, score.prefix)
    };
    let mut scores: Vec<_> = report.vocabulary_scores.iter().collect();
    if !catalog_order {
        scores.sort_by_key(|score| std::cmp::Reverse(score.matched_terms));
    }
    for score in scores {
        println!("  {}", describe_vocabulary(score));
    }

    if report.vocabularies.is_empty() {
        println!("This vocabulary has no terms for the selected concept.");
    }
    for vocabulary in &report.vocabularies {
        println!(
            "\n{} ({})  {}",
            vocabulary.name, vocabulary.prefix, vocabulary.specification
        );
        if detail {
            println!(
                "{}\nNamespace  {}\nMaintainer  {}\nScale  {}",
                vocabulary.overview,
                vocabulary.namespace,
                vocabulary.maintainer,
                vocabulary.size_note
            );
            println!(
                "Use when  {}\nConsider alternatives when  {}",
                vocabulary.use_when, vocabulary.consider_alternatives_when
            );
            if !vocabulary.related_vocabularies.is_empty() {
                println!("Also consider");
            }
            for related in &vocabulary.related_vocabularies {
                let relation = match related.relation.as_str() {
                    "overlap" => "Overlaps with",
                    "complement" => "Works alongside",
                    "stepup" => "More specialized",
                    other => other,
                };
                let target = report
                    .vocabulary_scores
                    .iter()
                    .find(|v| v.prefix == related.prefix)
                    .map_or_else(|| related.prefix.clone(), describe_vocabulary);
                println!("  {relation}  {target}\n    {}", related.reason);
            }
        }
        for term in &vocabulary.terms {
            println!(
                "  {} [{}]  {}\n    {}",
                term.id, term.kind, term.guidance, term.iri
            );
            if !term.matched_keywords.is_empty() {
                println!("    Matched {}", term.matched_keywords.join(", "));
            }
            if detail {
                println!("{}", term.example_turtle);
            }
        }
    }
    if !report.comparisons.is_empty() {
        println!("\nRelated catalog terms");
        for comparison in &report.comparisons {
            println!(
                "{}  {}",
                comparison.concept,
                comparison
                    .options
                    .iter()
                    .map(|t| t.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            if !comparison.suggested_term.is_empty() {
                println!(
                    "  Suggested {}. {}",
                    comparison.suggested_term, comparison.reason
                );
            }
        }
    }

    for (needed, heading) in [
        (true, "Ideas indicated by the description"),
        (false, "Other modeling ideas"),
    ] {
        let mut ideas = report
            .idea_reports
            .iter()
            .filter(|row| row.matched_words.is_empty() != needed)
            .peekable();
        if ideas.peek().is_none() {
            continue;
        }
        println!("\n{heading}");
        for row in ideas {
            println!("{}  {}", row.idea, row.question);
            if needed {
                println!(
                    "  Evidence  {}\n  Suggested {}. {}",
                    row.matched_words.join(", "),
                    row.suggested_term,
                    row.reason
                );
            }
            for term in &row.options {
                println!("  {}  {}", term.id, term.guidance);
            }
        }
    }
    if !report.samples.is_empty() {
        println!("\nStart with --sample");
        for sample in &report.samples {
            println!("  {}  {}", sample.id, sample.label);
        }
    }
    if !report.concepts.is_empty() {
        println!("\nBrowse with --concept\n{}", report.concepts.join(", "));
    }
    if !report.turtle.is_empty() {
        println!("\nTurtle\n{}", report.turtle);
    }
    if !report.basket_json.is_empty() {
        println!("\nJSON selection\n{}", report.basket_json);
    }
}
