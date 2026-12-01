# Explore standard vocabularies for a domain

Open **Vocabulary explorer** from **Overview** or **Glossary** in Atlas Studio.
Describe what your application does, or choose **Ferry dispatch** under
**Start with a sample domain**. The dispatcher needs to know whether a ferry
route stays within a dredged channel. Open the **Where** recommendation to see
which words led Atlas to suggest a geometry for that route. You can edit the
description and compare the updated report. Matching runs on your Atlas server.

The catalog includes Schema.org, FOAF, the W3C Organization Ontology (ORG),
SKOS, DCMI Metadata Terms, PROV-O, OWL-Time, GeoSPARQL, DCAT, ODRL, QUDT and
SIOC. It includes a curated set of classes and properties from each standard.
Open a vocabulary's specification for its full contents.

## Read a discovery report

**Browse the catalog** shows how many terms matched in each vocabulary. Each
bar shows the fraction of that vocabulary's terms that matched. Expand the
catalog on a small screen to see the scores. **Matched words** shows the phrases
that produced those hits. A term contributes one hit even when several
keywords fit. Edit the description to see how the evidence changes.

Open a vocabulary to inspect its terms, usage guidance, namespace and related
vocabularies. Open a term's **Turtle example** to see it used as a class or
property. Use **Most matches first** to switch between score and catalog
order, or **Show matching terms only** to narrow the detail. The overall
scores and idea recommendations still describe the entire domain.

Open **Idea report** for modeling questions about people, organizations,
authorship, time, location, categories, measurements, usage rights, datasets
and discussions. Each indicated idea shows the evidence, alternatives and a
suggested term with a reason. In **Costume loans**, the wardrobe team needs to
trace who entered a repair note. **Who made it** suggests `prov:wasAttributedTo`.
In **Kiln firings**, the potter records the supply voltage in volts.
**Measurement** suggests `qudt:QuantityValue` so the reading carries a unit.
Ideas without evidence remain available for review.
Use **Compare** to inspect other terms grouped by concept, including distinct
uses of the same name such as the class `dcat:Dataset` and property
`dcat:dataset`.

Choose **Download report (JSON)** to save the scores, matched words, idea
recommendations and term details for the current view.

## Explore from the CLI or MCP

Run the command without arguments to list the catalog, concepts and sample
IDs. Use a sample as supplied or describe your own domain.

```sh
trogon-atlas explore-vocabularies --sample ferry-dispatch
trogon-atlas explore-vocabularies --description 'Does the ferry route stay within the harbor boundary?'
trogon-atlas explore-vocabularies --sample kiln-firings --vocabulary qudt --matches-only
trogon-atlas explore-vocabularies --concept Location --catalog-order
```

Look up an exact compact identifier such as `prov:wasDerivedFrom` or a full
IRI such as `https://schema.org/Person` with `--description`. Atlas also
accepts the older `qudt:unit` spelling and exports the current
`qudt:hasUnit` property.

Use the CLI's JSON output to save the complete result or extract the
recommendations supported by your description.

```sh
trogon-atlas --format json explore-vocabularies --sample ferry-dispatch > report.json
jq '.data.ideaReports[] | select(.suggestedTerm != "") | {idea, suggestedTerm, reason}' report.json
```

For MCP, call `explore_vocabularies` with the same inputs. This request returns
the ferry dispatch report, matching GeoSPARQL terms and both selection exports.

```json
{
  "sample": "ferry-dispatch",
  "vocabulary": "geo",
  "matches_only": true,
  "selected_terms": ["geo:Geometry", "geo:sfWithin"]
}
```

## Export a selection

Select terms in Studio as you browse vocabularies and compare options.
Your browser remembers the selection and domain for this Atlas branch.
Preview, copy or download the selection as Turtle or JSON.
The Turtle contains example instances for classes, notes on properties and
a reference to each selected IRI. The JSON uses the `atlas-vocabulary-selection`
format and records the sample, effective description, namespaces and terms in
selection order.

Use repeated `--select` arguments to export the same selection from the CLI.

```sh
trogon-atlas --format json explore-vocabularies --sample ferry-dispatch \
  --select geo:Geometry --select geo:sfWithin > selection.json
jq -er '.data.turtle' selection.json > selection.ttl
jq -er '.data.basketJson' selection.json > basket.json
```

Exploration is read-only. To adopt a term in your model, use the
[glossary authoring and review workflow](generate-and-maintain-a-glossary.md).
