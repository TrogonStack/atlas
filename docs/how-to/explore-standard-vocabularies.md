# Explore standard vocabularies for a domain

From **Overview**, open your **Account** menu. If you use an API key, select
the **Atlas Studio** name or logo instead. Choose **Feature Preview**, select
**Vocabulary explorer**, and turn it on. Studio saves your choice in this
browser. Close the dialog and open **Vocabulary explorer** from the navigation.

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

Describe the action and the fact the model must remember. For example, a
researcher returning a card in good condition identifies a person. A researcher
receiving permission to copy a photograph also identifies a party to a policy.
“Who performed the inspection?” suggests `prov:wasAssociatedWith`, linking
the activity to its participant. “Who authored the inspection record?”
suggests `schema:author`. When the description asks for a history of who
authored that record, Atlas suggests `prov:wasAttributedTo`. Use the terms
that express the facts your model needs to remember.

Open a vocabulary and read **Use it when** and **Skip it when**. For example,
PROV-O fits a workflow that traces a result through several activities. For a
record that needs only its creator and creation date, the profile points to
`dcterms:creator` and `dcterms:created`. Open **Vocabulary guide** for the
namespace, maintainer and scope. Each term's **Turtle example** shows it used
as a class or property.

Use **Most matches first** to switch between score and catalog order, or
**Show matching terms only** to narrow the current vocabulary. Opening another
vocabulary shows its full term list, including when no terms matched. The
overall scores and idea recommendations still describe the entire domain.

### Compare related vocabularies

Open **ODRL** from the catalog and look under **Also consider**. Dublin Core
Terms and Schema.org overlap with ODRL on licensing. Use `dcterms:license`
or `schema:license` to link a work to its license. Use ODRL to express which
actions a policy permits and under what conditions. FOAF works alongside ODRL
when a rule's assignee is a group you want to describe with `foaf:Group`.
If the assignee is an organization, you can describe it with `schema:Organization`.

Choose a related vocabulary to inspect its terms with the same domain
description and selection. When you supply a description, each count shows how
many terms matched in the destination vocabulary. A related vocabulary can
still be worth opening with zero matches. When a vocabulary offers a more
specialized option, that group explains what the destination adds.

### Compare ways to model an idea

The **Idea report** tab counts the ideas supported by your description. Open
it for modeling questions about people, organizations,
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

The CLI and MCP use the Atlas server's vocabulary discovery capability
independently of the Studio preview switch.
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

To read the related vocabularies for ODRL in the terminal, open its profile
with a description. In JSON and MCP responses, each `relatedVocabularies`
entry identifies its destination by prefix. Look up that prefix in
`vocabularyScores` for the destination's name and match count.

```sh
trogon-atlas explore-vocabularies --vocabulary odrl \
  --description 'A theatre group needs permission to publish a costume photograph.'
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
Preview, copy or download the selection as Turtle or JSON. If the browser
blocks clipboard access, use the copy shortcut on the selected export text.
When you reopen Studio, it checks saved picks against the current catalog so
you can still export valid terms if a previously selected term has been retired.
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
