use trogon_atlas_proto as pb;

pub(super) fn samples() -> Vec<pb::OntologySample> {
    [
        (
            "ferry-dispatch",
            "Ferry dispatch",
            "At low tide the dispatcher moves the island ferry to a floating landing. A map shows each berth's location and the boundary of the dredged channel. Before assigning a crossing, the dispatcher checks whether the proposed route stays within the channel and whether two boats would overlap at the same berth.",
        ),
        (
            "costume-loans",
            "Costume loans",
            "A touring theatre lends its stage costumes to other productions. At pickup, the wardrobe supervisor writes the garment tag, the borrower's name and the return date on a condition sheet. If a jacket comes back with a torn seam, the lending desk can see who entered each note and trace the jacket's repair history before arranging the next loan.",
        ),
        (
            "kiln-firings",
            "Kiln firings",
            "A pottery cooperative fires test tiles before filling a kiln with a new glaze. A potter marks each tile with its glaze batch and shelf number. During the firing the controller logs a temperature reading and the supply voltage in volts. If a glaze blisters, the batch sheet identifies who ran the kiln and which tiles shared that shelf.",
        ),
    ]
    .into_iter()
    .map(|(id, label, description)| pb::OntologySample {
        id: id.to_owned(),
        label: label.to_owned(),
        description: description.to_owned(),
    })
    .collect()
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use crate::ontology_explorer::explore;

    #[test]
    fn samples_explain_a_modeling_decision_with_evidence_from_the_story() {
        let cases = [
            (
                "ferry-dispatch",
                "Where",
                "geo:hasGeometry",
                "geo:sfWithin",
                "within",
            ),
            (
                "costume-loans",
                "Who made it",
                "prov:wasAttributedTo",
                "prov:wasAttributedTo",
                "entered",
            ),
            (
                "kiln-firings",
                "Measurement",
                "qudt:QuantityValue",
                "qudt:QuantityValue",
                "reading",
            ),
        ];
        for (id, idea, suggestion, term_id, keyword) in cases {
            let report = explore(&pb::ExploreVocabulariesRequest {
                sample: id.to_owned(),
                ..Default::default()
            })
            .expect("known sample");
            let decision = report
                .idea_reports
                .iter()
                .find(|row| row.idea == idea)
                .expect("modeling idea");
            assert_eq!(decision.suggested_term, suggestion, "{id}");
            let term = report
                .vocabularies
                .iter()
                .flat_map(|v| &v.terms)
                .find(|term| term.id == term_id)
                .expect("matching term");
            assert_eq!(term.matched_keywords, [keyword], "{id}");
        }
    }
}
