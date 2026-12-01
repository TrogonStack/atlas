# Read a storyboard's vocabulary

Use the caller's branch, audience and selected bounded contexts throughout.
Ask for the storyboard's exact namespace, slug and positive version when
they are absent. Record the reader's visible scope and which contexts the
caller expects the journey to cross.

1. Call get_snapshot_id with `json: true` over all visible namespaces.
   Keep the snapshot ID, identity version, branch, scope and truncation flag.
   For graph tools requested as JSON, parse the `json` string in the response.
   Treat an unreadable response or truncated snapshot as incomplete.
2. Call get_storyboard_projection with the exact storyboard and `json: true`.
   Use the storyboard's authored slice references as the ordered list. Match
   each occurrence to its concrete slice kind and version in the projection.
   Preserve repeated occurrences. Keep entry and outcome entities that belong
   to the storyboard itself. Record any missing slice or clipped projection.
3. For each occurrence, follow its forward model references with
   get_outgoing_references. Use `json: true` and pass each nonempty
   `nextPageToken` back as `page_token` until exhausted. Follow the exact
   target kind and version, including a read model's source events. Exclude
   supersession history. Visit each entity once per occurrence to end cycles.
   Reuse reads across repeated occurrences while retaining their positions.
4. For each reached entity, including the storyboard and its boundary entities,
   call get_incoming_references with `filter_kinds: ["term"]` and
   `json: true`. Follow every page. Keep the Term's exact identity and
   `fromField` for each `embodied_by` or `properties` reference. A property
   hit identifies a binding by its index. Record the owner and full field path
   from that binding. An entity-level hit covers the entity as a whole.
5. Use list_glossary_pointers for the selected contexts and audience, following
   its pages with the same selection. Intersect the published **exact Term
   versions** with the incoming hits. Read each match with get_glossary_term.
   For each occurrence report context, definition, evidence and review state,
   exact owner and the current health of the matching binding. Keep explicit
   missing bindings, stale fields and unresolved inputs visible. A term that
   happens to share a word with a field has no declared link on that basis.
6. Repeat get_snapshot_id with the original scope. Record both observations.
   If their identities, scopes or versions differ, a page is incomplete, a
   dependency is unreadable or a work limit interrupts traversal, mark the
   result incomplete. Equal observations describe the visible content at
   the start and end of the procedure. Each read has its own transaction.
