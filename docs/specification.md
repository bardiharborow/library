# Self-hosted library web app

**Product and engineering specification · Version 1.0 · 2 January 2027**

A member searches once to find a book, see which physical copies are on which shelves, and download an available digital edition. A librarian can add a print copy by ISBN and leave the application to find a matching e-book. The digital edition gets its own bibliographic identity. It never inherits the print copy’s ISBN, barcode or location.

**Acceptance scenario.** A librarian adds two physical copies of the same edition. The library records one Work, one print Instance and two Items. The import worker finds an eligible English EPUB, verifies its source and file integrity, then creates a digital Instance and Item. Members see both formats on one Work page and just the EPUB publication in OPDS. Moving one copy changes one shelf record. Removing a member from the `library_users` group stops the application from issuing new download links to browsers and paired readers within the freshness window defined in section 9.2. Previously issued links remain usable until they expire, as described in section 11.3.

## Contents

| Product and catalog | Delivery and operation |
| --- | --- |
| [1. Scope and decisions](#1-scope-and-decisions) | [8. Physical inventory](#8-physical-inventory) |
| [2. Member and staff workflows](#2-member-and-staff-workflows) | [9. Identity and authorization](#9-identity-and-authorization) |
| [3. System architecture](#3-system-architecture) | [10. OPDS 2.0](#10-opds-20) |
| [4. BIBFRAME catalog](#4-bibframe-catalog) | [11. S3 storage and delivery](#11-s3-storage-and-delivery) |
| [5. Metadata acquisition](#5-metadata-acquisition) | [12. Application interfaces](#12-application-interfaces) |
| [6. E-book sources](#6-e-book-sources) | [13. Deployment and operations](#13-deployment-and-operations) |
| [7. Automatic imports](#7-automatic-imports) | [14. Verification and release](#14-verification-and-release) |

## 1. Scope and decisions

The specification uses **must** for release requirements, **should** for expected behavior with a documented exception, and **may** for optional behavior. **Default** identifies a configurable product decision. The examples use fictional local records and non-routable example names. Linked sources identify the external standards and policies behind requirements. Local choices, such as schedules and limits, are part of this design.

| Decision | Required behavior |
| --- | --- |
| Audience | Only signed-in people in the OpenID Connect (OIDC) group `library_users` can discover records, view covers, inspect holdings, use OPDS or retrieve files. Staff are librarians, who must also be in `library_librarians`. There are no other groups or roles. |
| Collection | Catalog any material described by BIBFRAME. Manage digital files plus individual physical copies, barcodes, shelf locations and inventory checks. |
| Adding works | Query Open Library, the Library of Congress (LC) and Wikidata where relevant. Support manual entry and RDF import when sources are unavailable or incomplete. |
| Catalog | Implement the full LC BIBFRAME vocabulary and model in RDF, with graph editing, validation, exchange, provenance and a term inventory. |
| Acquisition | Automatically seek a digital edition on addition of a Work and on scheduled checks for missing files. A qualifying match goes live without staff approval. |
| Readers | Supply OPDS Catalog 2.0 over HTTPS. Support OIDC-capable clients and an optional device credential for clients limited to HTTP Basic. |
| Storage | Use a private, versioned S3 bucket for originals, derivatives and quarantined uploads. Browsers and readers transfer files directly to and from the bucket, using signed forms and links that the application issues after authorization. File content never streams through the application. |

**Reference installation.** One self-hosted library, one OIDC issuer and multiple collections and locations. The host supplies DNS, HTTPS, an identity provider and S3 storage that browsers and readers can reach over HTTPS. Section 13 defines deployment checks.

**Boundaries.** This release has no loans, holds, renewals, fines, time-limited digital loans, full-text indexing of book contents, built-in reading application or public feed. Members read files in their chosen software. OPDS 1.x support is outside scope. File delivery starts with EPUB, PDF and UTF-8 plain text. Additional formats use the same storage and delivery interfaces. These format choices do not limit what can be cataloged.

## 2. Member and staff workflows

### 2.1 Find a work

- The signed-in home page shows search, recently added works, collections, authors, subjects and an **Available digitally** shortcut. Display only authorized counts, suggestions, covers, relationships and results.
- Search the local catalog by preferred, alternate and transliterated titles, creator and contributor names, subjects, series, language, identifiers, classification and shelf mark. Authorized staff can also scan an exact barcode. Rank exact identifiers first, then exact title and creator, then token matches. Provide a clear way to remove filters.
- Treat diacritics, punctuation and case flexibly for retrieval. Keep original scripts and spelling for display. Mark every title, name and other catalog text with its `lang` when known and with `dir="auto"`, so that mixed scripts read and display correctly within one list. A Work result groups matching Instances, shows why it matched and distinguishes physical holdings from downloadable formats.
- Filter by collection, creator, subject, material type, language, publication range, digital format, availability and location. Combine selections within one facet by OR and across facets by AND. Default to relevance for searches and title for browsing. Break ties by stable resource ID.
- A Work page lists contributors with roles, subjects, relationships, editions and translations. Each edition shows its own publication facts and holdings. Display the shelf path, shelf mark and public inventory status for each visible copy. Display format, size, language, source and a **Download** action for each eligible file. Offer an explicit **No digital copy available** state.
- Keep the query, filters, sort and cursor in the page address, so that Back, reload and bookmarks restore the same search. Preserve scroll position on return, including when the browser has to load the page again. Offer stable links to Works and Instances. Staff-only notes, procurement evidence, identifiers used for operations and raw source payloads never appear on member pages.

### 2.2 Add and maintain records

1. A librarian enters an ISBN, LCCN, DOI, Open Library ID, Wikidata QID, LC URI, Gutenberg number, or title and creator. A USB scanner must work as a keyboard. Scanners usually send Enter after a code, so Enter in a scan field must look up or add that code, and never submit an unfinished record. Use text fields without autocorrection for codes, not number fields, which can drop leading zeros. **Create manually**, **Import RDF** and **Add file** are alternative starting points.
2. Search local identifiers first. Show **Add a copy**, **Add another edition**, **Link to existing work** and **Create new work** as distinct actions. External results appear independently as they arrive, as described in section 3.2, with provider status and the level each result describes.
3. Present a comparison of proposed and existing values, language, source, the basis for each confidence assessment and conflicts. Let the operator accept or edit individual values, retain alternatives or lock a local assertion. Never require remote service availability to save local work.
4. Allow an incomplete draft. On catalog publication, validate the chosen profile, show actionable errors next to the affected property, and commit the graph, holdings and work event together. The confirmation page links to the saved record and the import job.
5. Run acquisition asynchronously. A librarian can leave the page, then see **Available**, **No match yet**, **Needs review**, **Retry scheduled** or **Suppressed**, with reasons and the next action. A source failure leaves the catalog entry usable.

Librarians can compare revisions, undo a change as a new revision, split an incorrectly grouped edition, merge duplicates with a preview of affected links, retire a record and export its graph. Merges retain aliases and prior provenance. Reassign Items explicitly on split. Prevent orphaned Items, circular aliases and silent barcode changes. A merge that changes the audience requires re-evaluation before delivery resumes.

### 2.3 Manage the library

- **Inventory** supports shelf scans, moves, missing-copy reconciliation and CSV reports as defined in section 8.
- **Imports** shows queued work, provider health, ambiguous matches, duplicates, failures, job history and the next run. Support filtering, bulk retry, suppression with a reason, and a dry run showing decisions and estimated bytes.
- **Reader devices** provides the feed address, sign-in instructions, one-time credential display, expiry, a last-used timestamp and revocation. Never show another person’s devices to a member.
- **Administration** offers read-only effective group mappings, policy simulation, source configuration, quotas, audit history, storage checks and backup status. It cannot directly make a user a member.
- Every core task must be usable with a keyboard, touch and a screen reader. Meet [WCAG 2.2 AA](https://www.w3.org/TR/WCAG22/) for the application, including focus after dialogs, text alternatives, reflow at high zoom, status announcements and errors conveyed without color. Provide a typed fallback for every scan workflow. Show form errors beside their fields and in a summary that receives focus, and keep everything the person entered.

## 3. System architecture

Use a web application and a separately runnable background worker from the same versioned image. A reverse proxy terminates HTTPS. PostgreSQL stores RDF terms and quads, operational records, search projections and the durable job queue. The reference deployment requires no standalone search server, triple store or message broker.

| Component | Responsibility | Failure behavior |
| --- | --- | --- |
| Proxy and access boundary | TLS, trusted client address, request bounds, no shared caching of private routes | Reject untrusted ingress before serving collection data. |
| Web and API process | OIDC, authorization, catalog editing, search, inventory, OPDS, and signing of upload forms and download links | Fail closed on authorization or database outage. A storage outage leaves metadata readable. |
| Catalog module | RDF dataset, vocabulary registry, validation, provenance and change sets | Reject invalid commits atomically. Keep staged drafts and reports. |
| Worker and scheduler | Metadata lookup, source snapshots, matching, file checks, indexing, reconciliation and backups | Retry from durable checkpoints. A failed connector cannot stall other sources. |
| Isolated file processor | Media identification, archive bounds, malware checks, structural validation and cover generation | No network or persistent credentials. A timeout cannot publish a file. |
| S3 | Encrypted, versioned objects with opaque keys and checksums. Receives uploads from browsers and serves downloads to members directly | An unverified or missing version is unavailable for download. |

### 3.1 Authority and consistency

The RDF dataset is authoritative for bibliographic description and current descriptive holding links. A transactional inventory table enforces barcode uniqueness, current shelf membership and workflow state. The same command writes the Item graph and inventory row. Delivery requires a verified asset and an authorized request. An imported URL cannot grant access.

| Logical record | Minimum fields and invariants |
| --- | --- |
| `resource`, `graph_revision` | Stable IRI, local ID, state, collection scope, revision, predecessor, author, time and profile version. Never reuse IDs. |
| `term`, `quad` | IRI, scoped blank node or literal with lexical form, datatype and optional language. Unique graph, subject, predicate and object combination per revision. Index forward and reverse edges. |
| `assertion_evidence` | Statement reference, provider, source IRI and revision, retrieved time, content digest, mapping version, confidence evidence, editor decision and lock. Permit multiple sources for the same assertion. |
| `source_record`, `identity_link` | Provider, entity kind, stable external key, snapshot and link status. A confirmed source entity maps to one active local identity at that level. Ambiguous candidates stay separate. |
| `location`, `copy`, `movement`, `stocktake` | Acyclic hierarchy, immutable location ID, Item IRI, unique local barcode, condition, current state, placement, version and append-only events. |
| `asset`, `asset_version`, `attachment` | Logical file, immutable object reference, media type, length, digest, scan result, Item, source edition, representation and active version. A replacement retains the prior version. |
| `suppression` | Target, scope, version, effective dates, reason and block history. |
| `principal`, `session`, `device` | Issuer and subject, encrypted grant reference, last verified claims time, expiry, revocation generation and device verifier. No local membership table. |
| `event`, `job`, `audit` | Transactional outbox, unique event key, kind, subject, input revision, lease, attempts, due time, result and correlation ID. Audit changes without recording secrets. |

Use immutable revisions with deltas or snapshots. A commit locks the affected resources in ID order, checks versions, writes all effects and enqueues an event in one database transaction. A worker acknowledges only committed work. Search and OPDS projections can be rebuilt entirely from current records. They carry the revision they represent. Recheck current visibility and file state before returning results, counts or signed links. Withdrawals and group changes cannot wait for reindexing.

### 3.2 Web pages and scripts

The server renders every page as complete HTML. Every member and staff task must work with scripts disabled, blocked or failed, using links and ordinary forms. Scripts may only improve a page that already works.

| Need | Without scripts | With scripts |
| --- | --- | --- |
| Lookup results and job progress | The page shows the current state of each source and a **Refresh** link. Never reload a page automatically. | Update results in place without moving focus, and announce meaningful changes politely. |
| Advanced graph editor | Add, change, reorder and remove values through form submissions that keep the draft. | Edit in place and look up terms while typing. |
| Scanning | Each scan submits a small form, and the next page focuses the scan field. | Add scans to the list without loading a page. |
| File upload | Choose the purpose and format, then send the signed form. | Check file size, type and form expiry before sending. |
| Session limits | Keep a submission that arrives after expiry, as described in section 9.1. | Warn before expiry and offer to extend. |

- Load scripts, styles, fonts and icons only from the application’s origin. Avoid inline scripts, inline event handlers and inline styles.
- Send pages that contain collection or personal data with `Cache-Control: private, no-store`. Do not depend on the browser keeping such a page in memory for Back.
- Support web platform features that are [Baseline](https://web.dev/baseline) Widely available. Newer features may be used only where a page stays complete without them. Publish this policy with the release.
- Give every image its dimensions or reserve its space, so that loading covers does not move the page.

## 4. BIBFRAME catalog

### 4.1 Conformance contract

Implement the [LC model](https://www.loc.gov/bibframe/docs/bibframe2-model.html), [vocabulary and cataloging notes](https://www.loc.gov/bibframe/docs/index.html) and the full published [BIBFRAME ontology](https://id.loc.gov/ontologies/bibframe.rdf). The model is commonly called BIBFRAME 2.0. The ontology has its own version history. The LC MARC conversion programs have another release sequence. Track these independently.

**BF-01 · Release manifest.** At build time, retrieve and review the current LC production ontology, compare it with the [LC source repository](https://github.com/lcnetdev/bibframe-ontology), and vendor an immutable snapshot. Record the retrieval URL, version IRI, `owl:versionInfo`, date, SHA-256 digest, term counts by declaration, extension snapshots, shapes and migration version. Capture the upstream commit when using Git. Reproduce the build offline. Never follow a mutable branch during normal service. A discrepancy between published and repository snapshots must be resolved and recorded before release.

Use the complete current production release at implementation time.

**BF-02 · Complete coverage.** Generate a registry from every in-namespace class and property declaration, including additional RDF or OWL declaration kinds in later releases. Capture labels, definitions, examples, domain and range expressions, subclasses, subproperties, inverses, symmetry, status and history. Include generic support for any valid RDF predicate, even when its vocabulary is unavailable. The canonical prefix `bf:` expands to `http://id.loc.gov/ontologies/bibframe/`. Use HTTPS when fetching data without silently rewriting its identifiers.

**BF-03 · Edit all terms.** Supply guided forms for common records and a schema-driven advanced editor with property lookup, help text, literal and resource inputs, language and datatype controls, repeatable values, nested resources, links to existing nodes, reverse links and graph inspection. Every active class can be instantiated and every active property added, changed, queried, removed and exported through the UI and API. Retain and expose deprecated terms in a legacy editing mode with migration guidance. Editing a guided form must preserve everything outside its change set.

**BF-04 · Extensions.** Bundle the separate [LC extension](https://id.loc.gov/ontologies/bflc.rdf) with its own version. Preserve MADS/RDF authorities, SKOS concepts, RDFS labels, RDF lists, external namespaces, local predicates and unrecognized terms. Configured profiles may add fields, labels, lookup sources and constraints. They cannot remove core vocabulary capabilities. No application-specific field may mint a new term under `bf:`.

### 4.2 Modeling rules

The table guides default cataloging. All other classes and properties remain available through the registry.

| Concept | Modeling rule |
| --- | --- |
| Work | `bf:Work` records the intellectual content. Add content-specific classes such as `bf:Text`, `bf:Audio` and `bf:Cartography` as supported. Record language, contributions, subjects, genre/form, classification and relationships at the appropriate level. A Work may have no local copy. |
| Hub and relationships | Support `bf:Hub`, `bf:expressionOf`, `bf:hasExpression`, direct properties and qualified `bf:Relation` nodes with `bf:relationship` and `bf:associatedResource`. Preserve translations, adaptations, parts, reproductions, series and predecessor links. A Hub is optional. |
| Instance | `bf:Instance` describes a published embodiment. Link by `bf:instanceOf` or its inverse `bf:hasInstance`. Record edition, identifiers, provision activities, place, date, publisher, extent, media, carrier and digital characteristics. Give print and independently issued digital editions separate identities. |
| Item | `bf:Item` represents a held physical or electronic copy. Link by `bf:itemOf` or `bf:hasItem`. Use `bf:heldBy`, `bf:sublocation`, `bf:shelfMark`, identifiers and appropriate access notes. A file version alone does not create a new Item. |
| Titles and identifiers | Use title resources including variant, parallel and transliterated titles. Preserve punctuation, parts and responsibility statements. Use `bf:identifiedBy` with typed identifiers such as `bf:Isbn`, `bf:Lccn`, `bf:Doi`, `bf:Barcode` or `bf:Local` and `rdf:value`. Retain qualifiers, source, status and original spelling. |
| Agents and authorities | Model each contribution through `bf:Contribution`, `bf:agent` and role IRIs. Distinguish author, translator, editor, illustrator and narrator. Preserve persons, organizations, meetings, families, events, temporal subjects, topics and places. Support local authorities and approved external IRIs. |
| Description and administration | Model source, conventions, creation/change dates and responsibility with `bf:AdminMetadata` where appropriate. Preserve notes and acquisition information. Keep private audit evidence and authorization logic in separate restricted records. |
| Other materials | Support serials, continuing resources, multipart works, collections, music and performance, still and moving images, datasets, manuscripts, tactile material and mixed media. Guided book fields never determine which graphs can be stored. |

Separate translations and substantial adaptations into linked Works under the default profile. Model formats as different Instances when separately published, separately identified, or materially different. Alternate encodings of one issuance may share a digital Item when bibliographic evidence confirms they represent the same issuance. Never attach a digital file directly to a physical copy. Keep separate edition evidence even when two files have identical bytes.

### 4.3 Graph identity, exchange and validation

- Mint persistent HTTPS IRIs beneath a configured canonical origin, e.g. `https://library.example/id/w1`. Keep external IRIs intact. Use a reviewed mapping to associate external records with local entities. Never infer `owl:sameAs` solely from matching strings. Follow authorized local aliases after merges, preserving the former ID.
- Maintain distinct named graphs for source assertions, accepted descriptions, evidence and derived facts. Scope blank-node labels to an input dataset, preserving shared identity across its graphs. Support cycles, multilingual literals, repeated predicates, structured values and ordered RDF collections. Preserve the lexical value of typed literals. Do not conflate an IRI with its label.
- Implement a bounded, documented inference layer for subclass, subproperty, domain, range, inverse and symmetric relationships from trusted ontology files. Keep deductions separable, explainable and retractable. Prevent duplicate inverse triples and recursive traversal loops. Use explicit collection policy for every traversal, including inferred links.
- Accept and emit Turtle, RDF/XML and JSON-LD 1.1 for representable single graphs. Support TriG and N-Quads for datasets. Preserve named graph boundaries in dataset exchange. Export a resource’s bounded description with its owned nested nodes and links to independent resources. Offer a full authorized dataset export separately. Explain any nonrepresentable construct before serialization, return a failure with a lossless format choice, and never silently flatten a dataset.
- Provide a restricted staff graph query interface supporting triple patterns, type and relationship filters and bounded [SPARQL 1.1](https://www.w3.org/TR/sparql11-query/) `SELECT`, `ASK` and `CONSTRUCT`. Apply permitted graph selection before evaluation. Disable federation, remote graph loads and updates. Default to a 5-second budget and 1,000 result rows. Large authorized exports use jobs and are downloaded through a signed link.
- Parse imports in isolation with explicit base IRIs, bounded expansion, no external XML entities or remote schema resolution, and only pinned JSON-LD contexts. Stage unresolved data with diagnostics. Imported graphs cannot alter ontology definitions, application policy, storage pointers or permissions.
- Use [RDF 1.1](https://www.w3.org/TR/rdf11-concepts/), [JSON-LD 1.1](https://www.w3.org/TR/json-ld11/) and [SHACL](https://www.w3.org/TR/shacl/). Check exchange by graph or dataset isomorphism, allowing prefix, ordering and blank-node label changes. A graph digest may use [RDF Dataset Canonicalization](https://www.w3.org/TR/rdf-canon/) under resource limits. Never use serialized text equality to assess RDF equivalence.

**Validation tiers**

| Stage | Blocking condition | Handling |
| --- | --- | --- |
| Parse and stage | Unsafe input, invalid RDF syntax, unsupported serialization or resource budget exceeded | Reject safely or retain bounded original in restricted staging. Return precise diagnostics. |
| Save draft | Corrupt local IDs, invalid change set, out-of-scope mutation or inconsistent ownership | Reject the transaction. Incomplete bibliographic values are allowed. |
| Publish locally | Work has no displayable title or approved supplied title, managed Instance lacks a primary Work, managed Item lacks one unambiguous parent, barcode collides, or a required managed holding field is absent | Report local shape ID, focus node, property path, severity and remediation. The source graph remains exportable. |
| Publish file | Unsafe or missing object, unresolved match or suppressed source | Keep the description available where authorized. Exclude file and its acquisition link. |

These are open local shapes. An independently valid external graph can have additional relationships, incomplete descriptions or multiple Works associated with an aggregate. Keep them. Designate a primary local navigation parent separately when necessary. Treat ontology domain and range as semantic statements. A missing type can produce an inference or a warning, without imposing a universal closed-world cardinality rule.

### 4.4 Worked catalog example

The following Turtle describes the first of two print copies and a later digital edition. The second copy would have a different Item IRI and barcode. The protected electronic locator addresses the application. Storage keys, evidence and device grants remain internal.

```turtle
@prefix bf:   <http://id.loc.gov/ontologies/bibframe/> .
@prefix rdf:  <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix lib:  <https://library.example/id/> .
@prefix rel:  <http://id.loc.gov/vocabulary/relators/> .

lib:w1 a bf:Work, bf:Text ;
    bf:title [ a bf:Title ; bf:mainTitle "Harbor Atlas"@en ] ;
    bf:language <http://id.loc.gov/vocabulary/languages/eng> ;
    bf:contribution [ a bf:Contribution ; bf:agent lib:a1 ; bf:role rel:aut ] ;
    bf:hasInstance lib:i1, lib:i2 .

lib:a1 a bf:Person ; rdfs:label "Avery Finch" .
lib:org1 a bf:Organization ; rdfs:label "Example Library" .
lib:s7 a bf:Sublocation ; rdfs:label "Main / Maps / Bay 3 / Shelf 7" .

lib:i1 a bf:Instance, bf:Print ;
    bf:instanceOf lib:w1 ;
    bf:title [ a bf:Title ; bf:mainTitle "Harbor Atlas"@en ] ;
    bf:hasItem lib:c1 .

lib:c1 a bf:Item ; bf:itemOf lib:i1 ; bf:heldBy lib:org1 ;
    bf:identifiedBy [ a bf:Barcode ; rdf:value "000042" ] ;
    bf:sublocation lib:s7 ;
    bf:shelfMark [ a bf:ShelfMark ; rdfs:label "MAP 12 FIN" ] .

lib:i2 a bf:Instance, bf:Electronic ;
    bf:instanceOf lib:w1 ;
    bf:title [ a bf:Title ; bf:mainTitle "Harbor Atlas"@en ] ;
    bf:editionStatement "Digital edition"@en ;
    bf:hasItem lib:d1 .

lib:d1 a bf:Item ; bf:itemOf lib:i2 ; bf:heldBy lib:org1 ;
    bf:electronicLocator <https://library.example/opds/files/f1> .
```

A BIBFRAME import of this example alone creates no downloadable object. The OPDS example in section 10 assumes a separate verified attachment.

### 4.5 Example local validation shape

The following SHACL fragment tests the parent and barcode of a managed physical copy. During local publication validation, project the operational type `app:ManagedPhysicalItem` onto each managed physical Item in a temporary graph. For the example above this adds `lib:c1` to the target set. Combine the validation graph with its trusted local catalog data, and keep the operational type out of ordinary BIBFRAME exports.

```turtle
@prefix app: <https://library.example/profile/> .
@prefix bf:  <http://id.loc.gov/ontologies/bibframe/> .
@prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .
@prefix sh:  <http://www.w3.org/ns/shacl#> .

app:PhysicalCopyShape a sh:NodeShape ;
    sh:targetClass app:ManagedPhysicalItem ;
    sh:class bf:Item ;
    sh:property [
        sh:path [ sh:alternativePath ( bf:itemOf [ sh:inversePath bf:hasItem ] ) ] ;
        sh:class bf:Instance ; sh:minCount 1 ; sh:maxCount 1
    ] ;
    sh:property [
        sh:path bf:identifiedBy ;
        sh:qualifiedValueShape [
            sh:class bf:Barcode ;
            sh:property [ sh:path rdf:value ; sh:minCount 1 ; sh:maxCount 1 ;
                          sh:nodeKind sh:Literal ; sh:minLength 1 ]
        ] ;
        sh:qualifiedMinCount 1 ; sh:qualifiedMaxCount 1
    ] .
```

The shape accepts either direction of the holding relationship and permits other identifier types. Normalize barcode values in the inventory service and enforce cross-copy uniqueness with a database constraint. A SHACL report alone cannot serialize concurrent inserts.

## 5. Metadata acquisition

### 5.1 Provider contracts

Implement all three primary connectors. Each must support a capability check, bounded candidate search, retrieval by stable identifier, normalization to an RDF proposal, evidence capture and a typed failure outcome. The operator can disable individual providers. Show the reason when a lookup is skipped. Never send ordinary member searches to external catalogs.

| Provider and priority | Requests and result | Limits and caveats |
| --- | --- | --- |
| [Open Library search](https://openlibrary.org/dev/docs/api/search) and [record APIs](https://openlibrary.org/dev/docs/api/books) | Prefer `/isbn/{isbn}.json` for an ISBN. Follow validated redirects, then load the relevant `/books/{OLID}.json`, `/works/{OLID}.json` or `/authors/{OLID}.json`. For text use `/search.json` with encoded title, author, narrow fields and a result cap. Retrieve the selected edition before proposing publisher, date or ISBN. | Use identified, interactive requests with a contact address and cache. Start at one request per second per installation. [Usage guidance](https://openlibrary.org/developers/api) currently distinguishes one anonymous and three identified requests per second. Use [monthly dumps](https://openlibrary.org/developers/dumps) for bulk work. |
| [LC Linked Data Service](https://www.loc.gov/apis/additional-apis/linked-data-service/) | Search the published Work, Instance, name and subject datasets through the [documented API](https://id.loc.gov/views/pages/swagger-api-docs/). Retrieve selected IRIs in a supported RDF representation. Prefer the original graph for LC descriptions, authorized name and subject forms, identifiers, languages and relators. | Preserve LC resource and authority IRIs. Do not assume they identify local holdings. Use a configured bulk snapshot for large loads. Throttle independently from `www.loc.gov`. |
| [LC catalog search](https://www.loc.gov/apis/additional-apis/search-retrieval-via-url/) | Where needed, use a supported SRU catalog endpoint and escaped CQL for ISBN, LCCN or bibliographic search. Optionally convert returned MARCXML with a pinned [LC converter](https://github.com/lcnetdev/marc2bibframe2). Retain original and conversion report. | Respect [per-service limits](https://www.loc.gov/apis/json-and-yaml/working-within-limits/). Cap SRU and LCCN MARCXML below their separate published ceilings and suspend requests for the full block interval. The [loc.gov JSON API](https://www.loc.gov/apis/json-and-yaml/) covers digital collections and is insufficient for a general catalog search. |
| [Wikidata](https://www.wikidata.org/wiki/Wikidata:Data_access) | Resolve a QID with `/wiki/Special:EntityData/{QID}.json`. Use entity search for names and bounded, parameterized identifier queries or a local index for crosswalks. Capture revision, statement IDs, rank, qualifiers, references, labels and aliases. | Prefer direct lookups. Limit remote queries to narrow matches with a timeout. No recursive entity crawl. Use dumps for large batches. |

**Automatic enrichment on add.** Start the applicable provider lookups when the librarian submits a search or an identifier. If entry starts from a file, inspect it safely and derive search keys from its metadata. On first publication, enqueue any missing lookups for manual and imported Works unless the librarian selected local-only entry. Use provider dumps or local indexes for batch enrichment. Record which adapters succeeded, which failed and which were skipped. Reuse fresh comparisons and never block saving on a provider.

Apply unambiguous, corroborated values automatically only to empty, unlocked fields. Leave uncertain identities, conflicting values and changes to the Work’s language or edition grouping for review. If enrichment supplies a missing match key, wake the e-book job immediately. Coalesce it with any pending job for the same target.

When an ISBN is entered, check local holdings and query Open Library and LC concurrently within limits. Resolve Wikidata links discovered in either response, or search by identifier when possible. Direct identifiers start with their owning provider. Text searches present multiple candidates. For an author or a subject, prefer the authorized entity where the identity is confirmed. A title-only result can suggest a match but cannot silently create an authority link.

### 5.2 Mapping and resolution

| Input | Proposal | Guard |
| --- | --- | --- |
| Open Library Work title, alternate names, linked authors and subjects | Work, title nodes, contribution candidates and topics | An Open Library grouping can span translations. Check language and version before mapping. |
| Open Library Edition ISBN, publication date, publisher, edition and pagination | Instance, typed identifiers, `bf:Publication` under `bf:provisionActivity`, edition statement and extent | Use the specific record. Never zip together parallel arrays of aggregated search values to invent an edition. |
| LC Work or Instance graph, LCCN and controlled headings | Preserve nested LC descriptions, typed identifiers and authority URIs with original provenance | Reconcile identities separately. An LC holding never becomes a local copy by import. |
| Wikidata edition or translation [P629](https://www.wikidata.org/wiki/Property:P629), ISBN [P212](https://www.wikidata.org/wiki/Property:P212) and [P957](https://www.wikidata.org/wiki/Property:P957) | Propose Work and Instance links or related Works after checking type, language and edition | An edition relationship alone cannot distinguish a translation from another printing. Ignore deprecated statements as match evidence. |
| Wikidata [P648](https://www.wikidata.org/wiki/Property:P648) and [P2034](https://www.wikidata.org/wiki/Property:P2034) | Cross-reference Open Library entities by ID kind and Gutenberg e-books by number | Verify the target source record independently, including contributors and language. |
| Embedded EPUB package or PDF metadata | Candidate title, identifiers, creator, publisher, language, provenance and file characteristics | Treat as untrusted. Never let a file override a staff choice, grant access or trigger a network request. |

Keep original and normalized forms. Map source language codes to controlled language IRIs and BCP 47 tags while retaining the provider’s raw code and any script or regional qualifiers. Validate ISBN check digits, compare ISBN-10 with its convertible ISBN-13, preserve leading zeros and reject invalid identifiers as exact-match evidence. Normalize DOI wrappers, LCCN formatting and provider-specific ID syntax by scheme. Scope local IDs by issuer. Preserve uncertain dates as supplied. Never synthesize a day or month for display or OPDS.

A confirmed staff value takes precedence. Next prefer an exact edition source for edition facts, LC authority links for controlled entities, and corroborated sources for missing fields. Keep conflicts in the review queue with the original values and source links. A later refresh may fill an empty unlocked property or propose a diff. Deleting a value may create a durable rejection so refresh cannot reintroduce it. Every accepted assertion must be traceable to source evidence or a local action. Model derivations with [PROV-O](https://www.w3.org/TR/prov-o/) where exported.

### 5.3 Reliability and caching

- Cache by connector, normalized query, language and schema version. By default, cache positive results for 24 hours and confirmed empty results for 6 hours. Honor provider cache restrictions, ETags and `Last-Modified`. Never cache a timeout, CAPTCHA or throttle as a negative result.
- Share provider budgets across workers and replicas. By default, return partial results after 8 seconds if any providers are still pending. Queue pending responses for up to 30 seconds per request. Use a descriptive application User-Agent with operator contact. Honor `Retry-After`, provider block windows and lower advertised limits. Stop on an access challenge. Do not rotate identities to evade limits.
- At a schema change, quarantine malformed responses, alert with a redacted sample and offer other sources. If the full response is omitted, keep its digest, source reference, retrieval time and accepted facts.
- Follow the [cover API guidance](https://openlibrary.org/dev/docs/api/covers) separately. Do not harvest covers. Display an approved local cover or an application-generated placeholder. Never embed third-party tracking requests in member pages or OPDS.

## 6. E-book sources

### 6.1 Project Gutenberg implementation

1. Read the [offline catalog](https://www.gutenberg.org/ebooks/offline_catalogs.html) from its published distribution, verify a complete parse, and atomically swap a staged index only after sanity checks. Store Gutenberg number, titles, creators and roles, language, subjects, file descriptors, modification times and snapshot identity. Preserve the last good snapshot on failure. The weekly CSV is a discovery fallback.
2. Respect the [robot policy](https://www.gutenberg.org/policy/robot_access.html) and [mirror instructions](https://www.gutenberg.org/help/mirroring.html). For small libraries use an HTTPS mirror that supports selective automated transfers. For bulk loads use filtered private synchronization, including the generated collection for EPUB. A separate local mirror process may use the documented rsync method. Keep mirror input isolated from production storage. Do not crawl the main site, poll individual HTML pages or treat every catalog URL as a valid download endpoint.
3. Map a validated source descriptor to a relative path within the approved mirror. Reject unexpected hosts, redirects or paths. Without a configured transfer route, retain the match and report `source_unavailable`. Link to the source using the [landing-page form](https://www.gutenberg.org/policy/linking.html) `https://www.gutenberg.org/ebooks/{number}`.
4. Track upstream revisions and compare digests. A newer generated file is a new candidate. Run matching and safety checks again before promotion. Never propagate a mirror deletion directly to stored objects.

### 6.2 LC Open Access Books implementation

Use the [collection, item and resource endpoints](https://www.loc.gov/apis/json-and-yaml/requests/endpoints/) on `www.loc.gov`. Look up a candidate with `/collections/open-access-books/?fo=json&q={encodedQuery}`, then fetch its validated item ID with `fo=json`. Capture the item ID and available downloadable resources. Select a complete EPUB or PDF associated with the matched edition. Thumbnails, page images, previews and viewer URLs are ineligible.

Cache positive candidates and unresolved matches. Default to 10 JSON requests per minute across the installation, below the [published limit](https://www.loc.gov/apis/json-and-yaml/working-within-limits/) of 20. Keep separate transfer budgets for resource hosts.

## 7. Automatic imports

### 7.1 Triggers and scope

**IMP-01.** Committing an active new Work, including one created by batch import, must enqueue a lookup in the same database transaction. A draft triggers this on first publication. Re-evaluate after an identity, contributor or language correction, after a confirmed link, and after removal of the last valid digital representation unless suppressed. A new physical copy of an already satisfied Work must not create another digital copy.

**IMP-02.** Refresh configured source indexes daily with jitter. At the default 03:00 UTC plus installation-specific jitter, scan for active, unsuppressed Works with an unsatisfied target, even after downtime. Trigger a catch-up run on restart. Partition large runs and persist a high-water mark. Source index updates should also recheck affected unmatched identifiers. No subscription may create unrelated Works by default.

**IMP-03.** A target consists of Work, language, edition constraints and desired format policy. The default seeks one usable representation in the Work’s recorded language, preferring EPUB, then PDF, then text as available from the selected source. A librarian may request a particular edition, additional languages or explicit formats. Only opt-in targets seek upgrades to a complete holding. A missing object behind an existing record first triggers repair of that same version. Never silently replace it with another edition.

The nightly check uses the same decision path as an addition. Both entry points stop when the target is satisfied or suppressed.

```mermaid
flowchart TD
    A["Work published"] --> C["Check digital target"]
    B["Scheduled scan"] --> C
    C -->|Missing and eligible| D{"Clear edition match?"}
    D -->|No match| E["Retry after source refresh"]
    D -->|Ambiguous| F["Queue for review"]
    D -->|Yes| G{"Preflight checks pass?"}
    G -->|No| H["Keep metadata and record reason"]
    G -->|Yes| I["Stage file in private S3"]
    I --> J{"File checks pass?"}
    J -->|No| K["Withhold and record reason"]
    J -->|Yes| L["Commit digital holding"]
    L --> M["Update web and OPDS"]
```

### 7.2 Deterministic matching

Normalize comparison keys while retaining original strings. Compare titles including part numbers, linked creator identities, contributor roles, language tags, source edition, translation, abridgment, series and volume. Use controlled aliases for known name and language variants. A missing discriminator is unknown. Never count a missing value as a match.

| Evidence | Action |
| --- | --- |
| Confirmed source edition ID or exact validated edition identifier, with compatible content, language, edition and contributor evidence | Reuse the confirmed digital Instance or create it under the matched Work. Verify identifier kind and conflicts first. |
| Unique matching Work by confirmed crosswalk, or exact normalized distinctive title plus independently resolved primary creator, with matching language, part and version | Create a separate digital Instance under that Work. Require compatible translator for translations and compatible scope for multipart works. |
| Several proven equivalent files of the same digital issuance | Prefer the configured format, then approved provider order, then stable source ID. Retain alternatives in the decision history. |
| Similar title, unknown language, title alone, anonymous work without an independent ID, unverified creator, conflicting translation, anthology versus single work, or multiple unresolved candidates | Explain the ambiguity and request a match decision. Do not fetch speculative files. A confirmed choice resumes all remaining gates. |
| No supported match | Record the checked source revisions and schedule another check. Leave the catalog record intact. |

An exact print ISBN establishes the print edition. It can seed the search for a related e-book through a Work link. It cannot identify that e-book by itself. Two different digital editions may both describe the Work. Never resolve an edition ambiguity by ranking a provider higher. A staff-confirmed mapping is reusable only while its material facts still agree.

### 7.3 Worker contract

| State | Action and durable outcome |
| --- | --- |
| `queued → matching` | Lease the target and load the current revision, suppressions and source snapshots. Exit as `satisfied` when a valid attachment already covers the target. |
| `matching → preflight` | Persist candidate IDs, evidence and reason. Alternatives are `no_match`, `needs_review` or `suppressed`. |
| `preflight → fetching` | Check source route, target scope, byte quota and expected media. Stop if any check fails. |
| `fetching → quarantined` | The worker transfers the source file with limits to a fresh private key. A staff upload enters at `quarantined`, because the browser has already sent it to S3. Compute length and SHA-256. Record the exact version or abort incomplete upload. |
| `quarantined → verified` | Check format, structure, malware and source identifiers. Keep unsafe or indeterminate objects inaccessible. |
| `verified → published` | Verify final S3 version. Recheck current Work revision, target, import settings and suppression in the commit. Upsert Instance, Item, attachment and projection events atomically. |
| `retry_wait`, `needs_review`, `blocked` or `failed` | Store step, sanitized reason, due time or resolution action. A blocked target cannot be revived by the nightly run. |
| `published → withdrawn` | Stop issuing download links immediately. Invalidate all affected projections and scheduled work. Preserve a tombstone and the decision history. |

- **Idempotency.** Coalesce outstanding work by target. Deduplicate a source attempt by provider, source edition, representation, upstream revision or digest, target and policy version. Enforce one active attachment per Item and representation slot. Use a lease with heartbeat, expiry and a fencing value so a stale worker cannot commit after reassignment.
- **Retries.** For transient transfer or service failures use delays of 1 minute, 5 minutes, 30 minutes, 2 hours and 12 hours with jitter and any longer provider delay. Then alert and park the job. Reopen on a successful health check, source change or explicit retry. A confirmed empty result returns to the next daily run.
- **Concurrency.** If metadata, policy or a decision changed during download, re-evaluate before attachment. Concurrent staff uploads take precedence where already approved. If two workers finish, publish once and mark surplus staged objects for cleanup. A worker-created digital Instance must not recursively trigger another Work import.
- **Limits.** Default to two transfers per installation, one per provider and a 2 GiB daily automated byte budget. Reserve bytes before transfer and reconcile actual usage. Pause when limits are reached and report the resumption time. Operator-managed snapshots and backups have separate budgets.
- **Audit.** The Work timeline shows which sources were checked, authority links used, reasons for acceptance or rejection, media selected, policy applied and next action. Record staff resolutions separately from automated decisions.

## 8. Physical inventory

**INV-01 · Copy identity.** One physical object has one managed `bf:Item`, one stable local copy ID and one unique active barcode. Treat barcodes as strings and preserve leading zeros. A generated barcode is allowed when a book lacks one. Replacing a label retires its former value and records the reason. A retired barcode cannot silently identify another object. An ISBN identifies an edition and is unsuitable as a copy key.

**INV-02 · Location.** Support an ordered tree such as Main / Maps / Bay 3 / Shelf 7. Each node has a stable ID, name, sibling-unique code, sort key, active state and optional scannable label. A shelf has a distinct location code. Store the holding organization and shelf as links. Store the class or call number separately from the shelf. Allow an explicit intake location for unshelved copies. Prevent cycles and removal of occupied shelves. A rename updates display paths without changing Item identity.

**INV-03 · Status and movement.** Staff can add, move, mark missing, find, mark under repair, restore to shelf and withdraw a copy. Track condition separately. Default states are `intake`, `shelved`, `missing`, `repair` and `withdrawn`. Missing copies retain a last-known location labeled as such. Only shelved copies count as present on a shelf. Withdrawing one copy leaves its siblings, Instance and Work intact. Reinstatement requires a reason and a valid placement.

For a move, scan the destination and one or more barcodes, preview mismatches and confirm. Verify librarian access, copy version and destination state. Atomically update the current location, RDF link and movement event per copy. Preserve prior and new locations, actor and timestamp. Report conflicts per row. A repeated request with the same key must not duplicate events.

**INV-04 · Stocktake.** Open a session for a shelf or subtree, freeze its expected copy IDs and versions, and accept scans in any order. Classify matches, duplicates, unknown barcodes, unexpected copies, absent copies and copies moved during the session. Show proposed corrections before closing the session. Never mark an unseen copy missing from an abandoned scan. Recheck versions before any correction. Close with a dated report and an export available only to librarians.

**INV-05 · Batch work.** Provide UTF-8 CSV templates for copy import and movement using local Instance IRI, barcode, location code, shelf mark, condition and status as appropriate. Validate the entire file in preview, including duplicates within the batch. Require explicit confirmation of valid rows and produce a line-level results file. Preserve original values and guard spreadsheet exports against formula interpretation. Provide printable shelf and copy labels with human-readable fallback text.

## 9. Identity and authorization

### 9.1 OIDC sign-in

**AUTH-01.** Configure one trusted HTTPS issuer, exact callback and post-logout URLs, the web client, the API audience, approved native clients, required scopes and a group claim path. Use an established OIDC implementation following [OpenID Connect Core](https://openid.net/specs/openid-connect-core-1_0.html), [Discovery](https://openid.net/specs/openid-connect-discovery-1_0.html) and [OAuth security best practice](https://www.rfc-editor.org/rfc/rfc9700.html).

- Use authorization code flow with PKCE S256, a one-use state bound to the initiating browser, nonce and exact redirect matching. Require the `openid` scope. Request only necessary additional claims. Authenticate the confidential web client at the token endpoint. Verify the discovered issuer exactly and limit discovery traffic to trusted infrastructure.
- Validate signatures using issuer keys and configured algorithms. Check issuer, audience, authorized party when applicable, expiry, issued-at, applicable not-before time and nonce. Bound clock skew to 60 seconds. Refresh keys once on an unknown key ID and reject if unresolved. Reject untrusted key URLs, token type confusion and unsigned tokens.
- Use `(iss, sub)` as the identity key. Email, name and preferred username are display data. Never merge pairwise subjects through email. Use a consistent subject configuration for clients needing shared device management.
- Store session and refresh material server-side, encrypted with a separately managed key. The browser receives only a rotated opaque cookie with the `__Host-` prefix, `Secure`, `HttpOnly`, `SameSite=Lax` and `Path=/`. On every cookie-authenticated mutation, validate a CSRF token bound to the session and require an `Origin` header equal to the configured origin. Reject a missing or `null` origin. Default idle timeout is 30 minutes and absolute web session lifetime 12 hours. Refreshing a token cannot extend the absolute limit.
- Warn at least 2 minutes before the idle limit and let the person extend it with one action. Warn before the absolute limit too, which cannot be extended. Renew group evidence in the background where the provider allows it. If a form arrives with a recently expired session and a valid CSRF token for it, do not apply it. Keep its fields encrypted for up to 1 hour, bound to the same issuer and subject, and offer them for review after a new sign-in with every permission checked again. Never keep a submission from a session that was signed out or revoked. This also applies when group evidence expires and cannot be renewed.
- When a page visit needs a session, redirect to sign-in and then return to the requested address. Accept only a path on the application’s own origin as the return address. Requests to the API, covers and other subresources receive 401 instead, without a Basic challenge. Section 10.2 covers OPDS.
- Start sign-in, including the repeated sign-in for pairing, from a link. Never answer a form submission with a redirect to the provider, because some browsers apply the form restrictions in section 13.2 to redirects.
- Logout is a form submission that ends the local session, expires the cookie, sends `Clear-Site-Data: "cache", "storage"` and revokes associated refresh material where supported. Omit the `"cookies"` directive, which would also sign people out of other applications on the same domain. Then show a signed-out page on the application’s origin, with a link to end the provider’s session where supported. Offer **Sign out all devices** separately. Handle provider revocation and supported logout notifications. On global sign-out, revoke paired devices and sessions, and reject native grants issued before the principal’s revocation time. Require a fresh OIDC sign-in to establish a new grant. Never enable local passwords, implicit flow or a password grant.

### 9.2 Group policy

**AUTH-02.** Derive every human privilege from configured OIDC group claims. For each client type, configure one authoritative source of group values, either a validated ID token for browser sign-in, subject-matched UserInfo, or a validated API access token from the same issuer for native access. Never union inconsistent claim sources. Declare whether the provider emits direct or expanded group memberships.

Require an array of stable string identifiers at the configured path, default `/groups`. Match exact case-sensitive values. Ignore unknown groups. Missing, malformed, truncated or [overage-indicated claims](https://learn.microsoft.com/en-us/security/zero-trust/develop/configure-tokens-group-claims-app-roles) grant no access. Never follow a claim-supplied endpoint. Configure the identity provider to emit the relevant subset if necessary. A person may be in one or both of the groups below.

| Group | Capabilities added | Restrictions |
| --- | --- | --- |
| `library_users` | Enter the library, search, view published records and holdings, download eligible files, use OPDS and manage own reader devices | Mandatory for every human, including librarians. Collections marked librarians-only stay hidden. |
| `library_librarians` | Everything staff can do: create and edit descriptions, reconcile sources, manage copies and shelves, run inventory, upload files, review, retry, withhold or reinstate imports, export graphs, configure sources, schedules and quotas, inspect audit events, revoke any reader device, and use librarians-only collections | Grants nothing without `library_users`. Cannot change group membership or see device secrets. |

These are the only two groups the application uses. The operator may map each to a different issuer value in version-controlled configuration, for providers that emit opaque group IDs, but cannot add groups or divide librarian capabilities. Apply the mandatory `library_users` test first, then add librarian capabilities, then apply collection, resource and channel constraints. Explicit blocks take precedence.

A collection is visible either to all members or to librarians only. A record in any librarians-only collection is hidden from other members, even if it is also in a general list. Prevent leaks through shared authority backlinks, aggregates, facet totals, cover URLs, exports, jobs and conditional responses. Workers use scoped machine credentials under policy and never receive human privileges from editable metadata.

**AUTH-03.** Group evidence is valid for at most 5 minutes from its verified issue or live retrieval time and never past the applicable grant expiry. Use fresh OIDC evidence or require reauthentication at that boundary. Reading a cached token cannot restart the clock. Invalidate immediately on local revocation or group-policy changes. If the issuer reports a loss of membership, stop the session and disable its device grants. If only `library_librarians` is lost, keep the session and devices but remove librarian capabilities at once. If the issuer is unavailable, deny new access once evidence expires.

### 9.3 Reader authentication

**Native reader.** Registered public clients use an external browser, authorization code with PKCE and approved redirect URIs per [RFC 8252](https://www.rfc-editor.org/rfc/rfc8252.html). Present a short-lived API access token using [Bearer](https://www.rfc-editor.org/rfc/rfc6750.html), with the library audience, a user subject, `opds.read` scope and current group evidence. Validate [JWT access tokens](https://www.rfc-editor.org/rfc/rfc9068.html) with an explicit token profile or use protected [introspection](https://www.rfc-editor.org/rfc/rfc7662.html) for opaque tokens. Reject an ID token as an API credential. An OAuth scope can narrow access but cannot replace groups.

**Compatibility mode.** Implement this selectable feature for OPDS 2.0 clients that accept only a username and password. It is off by default. Use [HTTP Basic](https://www.rfc-editor.org/rfc/rfc7617.html) over HTTPS with a generated, revocable credential representing one OIDC-authorized device.

1. In the web app, the member selects **Pair reader**, signs in again through OIDC, gives the reader a name and consents to a device-specific grant. Verify the same issuer and subject. Obtain a distinct renewable grant for the device where available, using provider-approved offline access if needed.
2. Display a random, non-identifying device username and a high-entropy secret once. Show the exact feed URL to enter separately. Never collect or proxy the user’s identity-provider password. Store a one-way credential verifier, grant reference, scope, subject, expiry, last use and revocation state. A lost secret must be replaced.
3. Accept this credential only on `GET` and `HEAD` under `/opds/`, including its covers and file routes. Enforce a strict read-only ceiling even for staff. Never accept it for a web session, administrative endpoint, general API, RDF export or device enrollment. Rate-limit failures per device and origin.
4. Check revocation on every request. Refresh group evidence through the bound grant before the 5-minute boundary, serializing rotating refreshes per device. Require the same subject and fresh membership. If silent renewal is unavailable, offer a short pairing that stops when the original evidence expires and requires web reauthorization. Never extend a device on the strength of its secret alone.
5. Default renewable device lifetime is 30 days. Revoke immediately on unpairing, member removal once detected, grant rejection or global sign-out. Disable and destroy the associated grant on expiry. Show replacement instructions in the web app. No credential or token may appear in a URL, analytics event, crash report or access log.

A third-party reader must support OPDS 2.0 JSON and send credentials to the same HTTPS origin for protected feed, image and file requests. It must follow the redirect from an image or file route to the S3 endpoint without forwarding the `Authorization` header, since S3 rejects a signed link that arrives with a second credential. Basic mode does not add Atom parsing to an older reader.

## 10. OPDS 2.0

**OPDS-01.** Publish a catalog that conforms to the [OPDS Catalog 2.0 living standard](https://specs.opds.io/opds-2.0.html) using the [Readium metadata model](https://readium.org/webpub-manifest/). Pin the [feed](https://specs.opds.io/schema/feed.schema.json) and [publication](https://specs.opds.io/schema/publication.schema.json) schemas and their dependencies. Advertise `/opds/` from signed-in HTML with an alternate link of type `application/opds+json`. Use absolute HTTPS links on one configured origin, independent of the incoming Host header.

| GET or HEAD route | Representation and behavior |
| --- | --- |
| `/opds/` | Navigation feed with titled links to recently added, all digital editions, authors, subjects, collections and languages, plus templated search. |
| `/opds/recent`, `/opds/all` | Publication feeds sorted by acquisition time descending or normalized title ascending, then Instance IRI. |
| `/opds/authors`, `/opds/subjects`, `/opds/collections`, `/opds/languages` | Navigation feeds. Append `/{id}` to list publications in that authorized subset. |
| `/opds/search{?query,title,author}` | [RFC 6570](https://www.rfc-editor.org/rfc/rfc6570.html) template. The `query` parameter supports basic search. Additional filters and facets use the local index and the same access checks. |
| `/opds/publications/{instanceId}` | Single `application/opds-publication+json` response for an eligible digital Instance. |
| `/opds/covers/{id}`, `/opds/files/{id}` | Authorize the request, then redirect to a short-lived signed S3 link for the exact image or file version. S3 supplies the media type and byte range support. |
| `/opds/auth` | When compatibility mode is enabled, a public authentication description containing no holdings, identities or secrets. |

**OPDS-02.** A feed must return `application/opds+json`, UTF-8 JSON, a metadata title, a `self` link and at least one nonempty `navigation`, `publications` or `groups` collection. Navigation links have titles. Repeated sections use titled groups with a single collection each. An empty search returns 200, `numberOfItems` equal to zero, a self link, a search link and a navigation link back to the root. Omit the empty publications array. Do not manufacture a publication to convey a message.

**OPDS-03.** A digital Instance produces one publication if it has at least one deliverable file for the caller. Use one acquisition link per eligible representation. Suppress print-only, metadata-only, blocked and quarantined records. Use `"rel": "acquisition"` for a protected permanent file. OPDS reserves `download` and its open-access alias for unrestricted acquisition. Borrowing, buying and previewing have different semantics.

| Source | OPDS projection |
| --- | --- |
| Instance IRI and title, with Work title fallback | Stable `identifier` and `title`. Never identify a digital publication with a print ISBN. |
| Role-qualified contributions | Author, translator, editor, narrator or other applicable Readium contributors. Preserve multiple agents and identifiers where available. |
| Work languages, subjects, series and description | BCP 47 language values, approved subject labels, series membership and sanitized plain text. |
| Instance provision and publication facts | Publisher and exact publication date when known. Use `modified` for the last change affecting the projection, in UTC. |
| Approved local cover or placeholder | `images` with protected JPEG or PNG, actual dimensions when known. Do not expose a private source URL. |
| Ready attachments | Same-origin application links with explicit media type, which redirect to S3 when followed. Keep keys, tokens, signed URLs and private evidence out of the feed. |

**OPDS-04.** The default page size is 30 and the maximum is 100. Supply `self`, `start` and applicable `next`, `previous` and `first` links. Add `last` and totals when exact, with one-based `currentPage` if numbered. Use opaque cursors bound to sort, filters, collection audience and snapshot. Recheck authorization on every page. A policy change or expired snapshot must lead to a clear restart response, never an unfiltered result. Provide format, language and ordering facets with titled links. Only compute counts over eligible publications.

### 10.1 Example feed

This complete one-result feed assumes the file for `lib:i2` is a verified EPUB. Returning the nested publication by itself at the `self` address must give the same publication metadata and links.

```json
{
  "metadata": {
    "title": "Recently added",
    "numberOfItems": 1,
    "itemsPerPage": 30,
    "currentPage": 1
  },
  "links": [
    {
      "rel": "self",
      "href": "https://library.example/opds/recent",
      "type": "application/opds+json"
    },
    {
      "rel": "start",
      "href": "https://library.example/opds/",
      "type": "application/opds+json"
    },
    {
      "rel": "search",
      "href": "https://library.example/opds/search{?query,title,author}",
      "templated": true,
      "type": "application/opds+json"
    }
  ],
  "publications": [
    {
      "metadata": {
        "@type": "http://schema.org/Book",
        "identifier": "https://library.example/id/i2",
        "title": "Harbor Atlas",
        "author": "Avery Finch",
        "language": "en",
        "modified": "2027-01-02T03:15:00Z"
      },
      "links": [
        {
          "rel": "self",
          "href": "https://library.example/opds/publications/i2",
          "type": "application/opds-publication+json"
        },
        {
          "rel": "acquisition",
          "href": "https://library.example/opds/files/f1",
          "type": "application/epub+zip"
        }
      ],
      "images": [
        {
          "href": "https://library.example/opds/covers/i2",
          "type": "image/jpeg",
          "width": 600,
          "height": 900
        }
      ]
    }
  ]
}
```

### 10.2 Discovery and errors

An OPDS request must never receive a browser login redirect. For missing or invalid credentials return 401 with a Bearer challenge. If device compatibility is enabled, also send a separate `WWW-Authenticate: Basic realm="Library reader"` challenge, a `Link` to the authentication document with relation `http://opds-spec.org/auth/document`, and the document below as `application/opds-authentication+json` for GET. The document describes the Basic option without advertising legacy OAuth flows. Native client OIDC configuration comes from the registered client and issuer discovery.

```json
{
  "id": "https://library.example/opds/auth",
  "title": "Library sign-in",
  "description": "Sign in on the library website and pair this reader. Use the generated device credentials.",
  "authentication": [
    {
      "type": "http://opds-spec.org/auth/basic",
      "labels": {
        "login": "Device username",
        "password": "Device password"
      }
    }
  ]
}
```

This discovery option follows the [Authentication for OPDS draft](https://drafts.opds.io/authentication-for-opds-1.0). Treat it as an interoperability extension. With compatibility off, omit the Basic challenge and document. Return 403 for authenticated users without membership, 404 for inaccessible individual resources, 429 with retry guidance for throttling and 503 for temporary service failures. Never include hidden titles in errors. Apply `Cache-Control: private, no-store` and `Vary: Authorization, Cookie, Accept` throughout protected OPDS delivery.

## 11. S3 storage and delivery

### 11.1 Bucket and permissions

Use an Amazon S3 general-purpose bucket or an S3-compatible bucket that passes the same integration suite. The service must support presigned `GET` and `HEAD` requests, including response header overrides and version IDs, and browser `POST` uploads with a signed policy. Support configuration of endpoint, region, bucket, addressing style, certificate trust, signing credentials and encryption mode. Require TLS with certificate verification, server-side encryption, versioning, private ownership and blocked anonymous access. On AWS enable Block Public Access and disable ACLs. The configured endpoint must be reachable over HTTPS by browsers and readers, because signatures cover its host name. Its host name must differ from the application’s. Otherwise stored files would share the application’s origin, and readers could forward their credentials to S3. See [S3 security guidance](https://docs.aws.amazon.com/AmazonS3/latest/userguide/security-best-practices.html) and [versioning](https://docs.aws.amazon.com/AmazonS3/latest/userguide/Versioning.html).

| Key pattern | Access |
| --- | --- |
| `quarantine/{jobId}/{uploadId}` | Upload role signs forms that create objects under this prefix only. Ingest role writes files the worker acquires and aborts incomplete transfers. Verifier reads pinned versions. Web delivery has no read permission. |
| `objects/{assetId}/{versionId}` | Promotion role creates immutable keys. Delivery role signs links to read the exact published version. |
| `derivatives/{assetId}/{versionId}/{kind}` | Restrict creation and validate each derivative independently. Covers and thumbnails inherit blocks on the source. |
| `exports/{jobId}/{objectId}` | Worker writes completed exports. Delivery role signs links for the requesting staff member only. Expire after 24 hours. |

IDs in keys are opaque application identifiers. Persist the actual S3 version ID separately. Limit credentials by operation, bucket and prefix. Use workload identities or mounted secrets. The delivery process cannot list the bucket, overwrite objects or purge versions. Put lifecycle and hard-deletion permissions in a separate maintenance role. Browsers and readers reach the bucket only through signed forms and links. Upload forms submitted by navigation and redirected downloads need no CORS rules.

### 11.2 File intake

1. For a staff upload, authorize the request, reserve quota, record a pending upload bound to the actor, purpose, format and proposed Item, and select a fresh quarantine key. Return a signed [S3 `POST` form](https://docs.aws.amazon.com/AmazonS3/latest/API/sigv4-HTTPPOSTConstructPolicy.html). Its policy fixes the bucket, exact key, content type, encryption and return address, limits the size with `content-length-range`, and expires after 1 hour by default. Default limit is 512 MiB per e-book, 15 MiB per cover. S3 enforces the limit on the bytes received. Covers, RDF and CSV import files use the same form. API clients declare the file size. The web page cannot know it without scripts, so it reserves the limit for that kind of file.
2. The browser sends the file straight to S3, which redirects it back to the application. API clients report completion explicitly. Both only mark the pending upload as ready for checking, can be repeated safely, and are never proof of what was uploaded. The worker finds the object, pins its version ID and compares its length with the declared size, or with the limit if none was declared. It then releases any unused quota. It ignores and later removes any further version sent with the same form. A periodic check picks up uploads whose browser never returned, and releases the quota of expired forms that were never used.

   Show the size limit, accepted formats and form expiry beside the file field. If S3 rejects a form, the browser shows S3’s own error page, which the application cannot change. Say so before sending, and explain that going back and requesting a new form is safe. Scripts prevent the common cases by checking the file and the expiry first. A session that expires during an upload must not lose the file. The person signs in on return, and the periodic check finds the upload either way.
3. For an automatic import, the worker transfers the file from the approved source to quarantine, since S3 cannot fetch it. Apply the same size limits to actual received bytes, including when Content-Length is absent. Abort partial transfers. This work never runs in the web process.
4. Compute a full-stream SHA-256 digest and record actual length. Verify transfer checksums when supported. Re-read the pinned version for an independent full digest when needed. [S3 ETags and multipart checksums](https://docs.aws.amazon.com/AmazonS3/latest/userguide/checking-object-integrity-upload.html) do not universally represent a whole-file content digest.
5. In an isolated process, check detected type, extension, internal structure, encryption and malware scan. Reject traversal, unsafe links, unsupported encryption, disguised executables and archive bombs. Default archive limits are 10,000 entries, 2 GiB total expansion and a 100-fold expansion ratio. Use bounded CPU, memory and wall time. A scanner outage parks the job.
6. Validate EPUB packages with [EPUBCheck](https://www.w3.org/publishing/epubcheck/) for their declared version. Distinguish permitted font obfuscation from protected content. Reject active scripts and remote dependencies under the automatic profile. Validate PDF structure and reject encrypted or active payloads. Validate UTF-8 text and serve it as an attachment. Never render untrusted document HTML in the application origin.
7. Check artifact identity and source. Deduplicate only within the same security boundary. Keep separate logical attachments for distinct Items even when their bytes match. Avoid cross-audience existence disclosures.
8. Copy the accepted version within S3 to a new immutable final key, verify length, digest and version, then commit the active reference. Retain prior approved versions according to policy. A database failure after a copy leaves an unreferenced private object for reconciliation, with no accessible URL.

### 11.3 Downloads and recovery

Every download starts at a stable, authenticated application URL. On each request, verify membership, channel, collection, attachment state and the current object version. Then return a 302 redirect to an S3 [presigned URL](https://docs.aws.amazon.com/AmazonS3/latest/userguide/using-presigned-url.html), with `Cache-Control: private, no-store`. Covers and completed exports work the same way, apart from the cover caching below. The application must not proxy the content, even as a fallback.

- **Scope.** Sign for the request’s own method, `GET` or `HEAD`, and for one key and pinned version ID. Set `response-content-type`, a safe `response-content-disposition` filename and `response-cache-control` in the signature. Serve e-books as attachments.
- **Lifetime.** Links expire after 5 minutes by default, which is also the maximum. Signing credentials must remain valid for at least that long. S3 checks expiry when a request starts, so a longer download can finish.
- **Ranges and resumption.** S3 handles byte ranges, conditional requests and their [HTTP semantics](https://www.rfc-editor.org/rfc/rfc9110.html). A client resuming after expiry returns to the application URL, which repeats every check and issues a new link to the same version if it is still active.
- **Revocation.** A signed link is a bearer credential. Anyone holding it can use it until it expires, and the application cannot repeat its checks in that time. Loss of membership or a withdrawal stops new links at the next check, while links already issued can start a download for up to 5 more minutes. For an urgent withdrawal, also deny the delivery role access to the object, which disables its outstanding links. Already downloaded bytes cannot be recalled.
- **Confidentiality.** Never put signed links in pages, feeds, API bodies, logs or analytics. Issue them only as redirects to authorized requests. Upload forms appear only in the response to the staff member who requested them.
- **Cover caching.** Web pages load covers from `/covers/{id}`, never from `/opds/`, where a Basic challenge could open the browser’s password prompt. This redirect may use `Cache-Control: private` with a `max-age` at least 30 seconds shorter than the link’s remaining lifetime, and `Vary: Cookie`. Sign the same limit into the image response. Cached covers then outlast a revocation by no more than the link itself would. Covers in OPDS, downloads and exports keep `no-store`.

If a pinned version is missing or corrupt, stop issuing links, notify staff and try an exact verified recovery from backup. Do not fall back to an unchecked current version. Retry upstream retrieval only under the source policy. A changed digest must pass the full pipeline as a new version. Reconcile unreferenced objects and incomplete multipart uploads daily. Expire ordinary unreferenced staging after 24 hours, subject to active job leases. To purge an asset, withdraw it first, check all referenced copies, then remove eligible object versions, derivatives and unfinished uploads. A delete marker alone leaves earlier versions in place. Record each deletion and keep a minimal suppression record across backup restores.

## 12. Application interfaces

Publish a versioned OpenAPI contract for the application API, including error schemas, field-level validation, pagination and examples. Keep OPDS and RDF representations at their stable URLs independently of API version. Application API mutations require an authenticated web session with CSRF protection and, except for managing one’s own reader devices, `library_librarians`. Reads accept only credentials scoped to the route. Signed-in OPDS clients cannot call the management API with reader tokens.

Web pages submit ordinary `GET` and `POST` forms to their own HTML routes, outside the versioned API. These routes run the same commands, with the same authorization, validation and audit, as the API operations below. A hidden field carries the idempotency key and another the expected revision, since forms cannot set `Idempotency-Key` or `If-Match`, or use `PATCH` and `DELETE`. After success, redirect with 303 to the result, except when showing a device secret once. After a validation error or a conflict, return the page with the same status as the API, the entered values and a way to resolve the problem.

| Method and path | Behavior |
| --- | --- |
| `GET /api/v1/search` | Accept `q`, filters, sort and cursor. Return authorized Work summaries, matching Instance IDs, availability and facets. |
| `POST /api/v1/lookups` | Accept typed identifiers or title, creator and language. Return 202 with location of a provider comparison job. |
| `POST /api/v1/works` | Commit a draft or publish a reviewed graph with optional Instances and copies. Return 201 with persistent IDs, revision and matching job reference when triggered. |
| `GET /id/{id}` | Resolve an authorized resource. Negotiate HTML or a supported RDF representation. Include `Vary: Accept` alongside credential variation. Apply staff-only field restrictions. |
| `POST /api/v1/changesets` | Apply an explicit set of asserted quad additions and deletions, expected resource revisions, evidence and explanation. Supports validation-only mode. |
| `POST /api/v1/graph-query` | Run a bounded, read-only catalog query against authorized graphs. Return a result set or requested graph format. |
| `POST /api/v1/imports`, `POST /api/v1/exports` | Stage a graph or CSV from a completed upload, preview diagnostics, or request an authorized export. Confirm an import by immutable preview ID and digest. Recheck all revisions and permissions. |
| `POST /api/v1/locations`, `PATCH /api/v1/locations/{id}` | Create, rename, reparent or retire a shelf or other location with hierarchy checks. |
| `POST /api/v1/copies`, `POST /api/v1/moves` | Create a local physical Item or commit validated placement changes. |
| `POST /api/v1/stocktakes`, `POST /api/v1/stocktakes/{id}/scans`, `POST /api/v1/stocktakes/{id}/close` | Start, record and reconcile a shelf inventory. |
| `POST /api/v1/uploads` | Reserve an upload for a proposed Item, cover or import file, with its size, type and purpose. Return 201 with the upload ID, the signed S3 form address and fields, the size limit and the expiry. The request never carries the file. |
| `POST /api/v1/uploads/{id}/complete` | Report that S3 has accepted the file. Return 202 with the checking job. Repeated calls return the same job. |
| `GET /api/v1/assets/{id}/content`, `GET /api/v1/exports/{id}/content` | Authorize the request and redirect to a short-lived signed S3 link. Device credentials use the OPDS route only. |
| `GET /covers/{id}` | Authorize the web session and redirect to a signed S3 link for a cover, with the caching in section 11.3. Accept no other credentials. |
| `GET /api/v1/jobs/{id}`, `POST /api/v1/jobs/{id}/retry` | Return permitted progress, outcomes and retry guidance, or re-evaluate a failed job under current policy. |
| `POST /api/v1/suppressions` | Block reimport of a specific target with a reason, scope and version. |
| `GET /api/v1/devices`, `POST /api/v1/devices`, `DELETE /api/v1/devices/{id}` | List the caller’s devices, complete a pairing, or revoke one. Return a secret once on successful creation only. |

Mutations that create records, jobs or transfers must accept an `Idempotency-Key` scoped to actor, route and payload digest. Keep completed outcomes for at least 24 hours. A replay returns the original outcome without disclosing a credential again. Reject a changed payload under the same key with 409. For single-resource API edits require `If-Match` against a revision ETag, returning 428 if absent and 412 when stale. Multi-resource changes require explicit per-resource revisions and fail as a unit on conflict, except clearly labeled row-by-row batch operations.

Use [RFC 9457 problem details](https://www.rfc-editor.org/rfc/rfc9457.html) for API errors with `type`, `title`, `status`, stable machine code, correlation ID and optional permitted field paths. Distinguish invalid syntax (400), missing authentication (401), forbidden action (403), concealed or absent resource (404), unacceptable format (406), conflict (409), oversized input (413), unsupported input type (415), validation failure (422), throttling (429) and unavailable dependency (503). Never leak raw provider bodies or storage URIs in errors. S3 reports its own errors for a rejected upload or an expired link, in its own format. Section 11.2 describes how the upload page handles this.

**Example lookup request** for `POST /api/v1/lookups`

```json
{
  "identifier": { "scheme": "isbn", "value": "9780140328721" },
  "language": "en",
  "providers": ["openlibrary", "lc", "wikidata"]
}
```

**Example partial response** from `GET /api/v1/jobs/j16`. An unavailable source must remain distinguishable from an empty response.

```json
{
  "id": "j16",
  "kind": "metadata_lookup",
  "state": "partial",
  "sources": [
    { "provider": "openlibrary", "state": "matched", "proposalId": "p18" },
    { "provider": "lc", "state": "retry_wait", "reason": "rate_limited" },
    { "provider": "wikidata", "state": "no_match" }
  ],
  "canSaveManually": true
}
```

## 13. Deployment and operations

### 13.1 Reference installation

Supply a Docker Compose deployment with a reverse proxy, application, worker, isolated scanner and PostgreSQL. Connect it to the operator’s OIDC issuer and S3 endpoint. Provide health checks, an environment template, pinned image digests, upgrade instructions and a restore command. Avoid dependencies on a vendor control plane, remote fonts, analytics or an external search service.

The following is illustrative configuration. Replace example origins, group IDs, source settings and secret references before starting. Credential files must be readable only by the process that needs them.

```yaml
origin: https://library.example
identity:
  issuer: https://identity.example
  web_client_id: library-web
  client_secret_file: /run/secrets/oidc-client
  api_audience: https://library.example/opds/
  groups_pointer: /groups
  max_claim_age_seconds: 300
  users_group: library_users
  librarians_group: library_librarians
  reader_pairing: false
  device_lifetime_days: 30
storage:
  bucket: example-private-library
  endpoint: https://s3.example
  region: example-region-1
  require_versioning: true
  download_link_seconds: 300
  upload_form_seconds: 3600
  encryption: SSE-S3
acquisition:
  on_work_publish: true
  missing_schedule_utc: "0 3 * * *"
  jitter_minutes: 30
  preferred_formats: [epub, pdf, txt]
  sources: [gutenberg, lc_open_access]
  gutenberg_mirror: https://mirror.example/gutenberg/
  daily_bytes: 2147483648
```

**Commissioning sequence**

1. Provision compute, private network, TLS, database, versioned bucket, encryption, backup destination and secrets. Configure server time synchronization, which signed links and forms depend on. Trust forwarding headers only from configured proxies. Do not expose PostgreSQL, the scanner, bucket administration or diagnostics to readers.
2. Register the web client with exact callback `/oidc/callback` on the configured origin and required group claims. Configure native clients separately. Create the `library_users` and `library_librarians` groups at the provider, and put librarians in both. A group change at the issuer is the recovery path if no librarian can sign in.
3. Run migrations once under a lock.
4. Configure contact details, source settings and approved mirror paths. Enable reader pairing if members need it. A disabled source must not block manual cataloging.
5. Enable backups, imports and scheduling. A minimal liveness response, sign-in endpoints and the optional authentication document may be public. None may reveal catalog content. Protect readiness details, metrics and administrative tools.

### 13.2 Security and privacy

- Follow [OWASP file upload](https://cheatsheetseries.owasp.org/cheatsheets/File_Upload_Cheat_Sheet.html) and [outbound request](https://cheatsheetseries.owasp.org/cheatsheets/Server_Side_Request_Forgery_Prevention_Cheat_Sheet.html) guidance. Use adapter-specific approved origins, ports and path patterns. Recheck redirects and DNS results, reject private, loopback, link-local and metadata-service destinations for external lookups, and isolate explicitly configured internal S3, identity and mirror endpoints. A user-supplied IRI is never a general fetch instruction.
- Parameterize database, CQL and SPARQL inputs. Escape untrusted text. Send the browser protections listed below. Keep application and source credentials separate. Use non-root containers with resource limits and read-only filesystems except bounded work areas.
- Send these headers on every application response, including errors:

  | Header | Value |
  | --- | --- |
  | `Content-Security-Policy` | For pages: `default-src 'none'`, `script-src` with a fresh nonce per response, `style-src 'self'`, `font-src 'self'`, `connect-src 'self'`, `img-src 'self'` plus the S3 origin, `form-action 'self'`, `base-uri 'none'`, `frame-ancestors 'none'` and `require-trusted-types-for 'script'`. Add the S3 origin to `form-action` on upload pages only. Other responses allow nothing. |
  | `Referrer-Policy` | `same-origin`. Other sites and S3 receive no referrer. Do not use `no-referrer`, which makes browsers send `Origin: null` with the application’s own forms and fails the check in section 9.1. |
  | `Strict-Transport-Security` | `max-age=31536000`. Include subdomains only if the operator confirms that all of them support HTTPS. |
  | `X-Content-Type-Options` | `nosniff` |
  | `Cross-Origin-Opener-Policy` | `same-origin-allow-popups` |
  | `Cross-Origin-Resource-Policy` | `same-origin` |
  | `Permissions-Policy` | `camera=(), geolocation=(), microphone=()`. Scanners act as keyboards and need no camera. |

- Minimize records of reading activity. Do not retain raw search queries, individual reading histories, passwords, tokens, authorization headers, presigned URLs, upload form fields or document content in logs. Redact query strings at the proxy and exception collector. S3 access logs, if enabled, record downloads by client address, so restrict access to them and apply the same retention as security logs. Log staff changes, group policy revisions, device issuance and revocation, denials and operational failures using opaque IDs.
- Default retention is 30 days for security logs, 90 days for completed job diagnostics and one year for staff change audit. Delete abandoned pairing data and expired credentials. Encrypt backups and restrict audit access. Use aggregate counters without title, barcode or user labels.

### 13.3 Reliability, capacity and support

The following targets apply at the reference load.

| Measure | Release target |
| --- | --- |
| Reference load | 50,000 Works, 100,000 Instances, 150,000 Items, 20 simultaneous members, 5 staff and 2 ingest workers. Reference hardware is 4 vCPU, 16 GiB RAM, SSD and separate S3. |
| Interactive performance | Warm p95 below 750 ms for local search or an OPDS page of 30, below 500 ms for an exact barcode, below 1 second for a local save. Exclude identity-provider time and upstream fetches. |
| Page experience | Largest Contentful Paint within 2.5 seconds, Interaction to Next Paint within 200 ms and Cumulative Layout Shift within 0.1 for home, search, Work and scan pages. |
| Delivery | p95 below 500 ms to authorize a download and return its signed link, and below 2 seconds to the first byte from healthy S3. File size must not affect application memory or bandwidth. |
| Freshness | Queue a Work event in its commit. Start eligible matching within 60 seconds at reference load with quota available. Reflect changes in search within 30 seconds. Apply local denials on the next access check. |
| Recovery | Database and asset recovery point within 24 hours, recovery time within 8 hours at reference scale. |

Monitor queue depth and oldest age, retries, source throttling, stale snapshots, failed scans, review backlog, missing objects, storage growth, group refresh failures, denied requests, index lag, backup age and restore results. Alert the operator on a failed backup, integrity mismatch, exhausted capacity, denied storage access or a stalled daily run. Provide a redacted diagnostics bundle. Failed source probes degrade only that connector.

**Backup and restore.** Capture a consistent database recovery point and a manifest of referenced S3 keys, immutable versions, lengths and digests. Keep those versions available until an independent encrypted backup is verified. Back up policies, ontology snapshots, provenance, suppression records and configuration. Protect key recovery material separately. Versioning alone cannot recover the whole library after loss of the storage account.

Perform automated backups at least daily with enough margin to meet the recovery target. Retain 30 daily copies by default. Quarterly, restore into an isolated environment with outbound imports and serving disabled. Restore the database and matching objects, remap changed S3 version IDs after digest verification, replay later withdrawals and suppression records from a separately protected journal, invalidate restored grants, rebuild projections and test a sample of physical and digital holdings. Keep delivery disabled for any record with uncertain current status.

**Upgrade and exit.** Before upgrading, take a recovery point, run migrations against a copy, review ontology and connector diffs, validate graph round trips and test group denial. Drain workers before an incompatible change. Revert to compatible images and schema or restore the recovery point on failure. Support an operator export of RDF datasets, inventory CSV, original files, checksums, matching evidence and a manifest linking Items to objects. Exclude credentials and session material.

## 14. Verification and release

Use recorded provider fixtures in continuous integration. Include positive, incomplete, contradictory and changed source responses. Run live smoke tests separately at permitted rates. Test both the web interface and the wire protocols. A screen showing the expected title is insufficient evidence of a successful import.

| ID | Test | Required result |
| --- | --- | --- |
| T01 | Add a known ISBN, then scan a second copy. | Relevant providers are queried, the local candidate is offered on repeat, the catalog contains one print Instance and two Items, and exactly one active digital target. |
| T02 | LC times out, Open Library returns an edition and Wikidata returns conflicting facts. | Save is possible. Provider statuses, alternatives and evidence are visible. Refresh preserves a locked title. |
| T03 | Compare a novel, a translation by another translator, a volume and an anthology with very similar titles. | No false merge, wrong-edition attachment or automatic file transfer on an ambiguous match. |
| T04 | Exercise every declared term in the pinned BIBFRAME and LC extension inventories, using a matrix keyed by term IRI and release. Include fixtures for exceptional structures, real LC examples and the [LC RDF source](https://github.com/lcnetdev/bibframe-ontology/blob/main/bibframe.rdf) snapshot `http://id.loc.gov/ontologies/bibframe-3-0-1/`. | The matrix has the same terms as an independently parsed copy of the ontology. The 3.0.1 snapshot yields 226 classes, 160 object properties, 70 datatype properties and 5 symmetric properties before inference. Complete IRI-set coverage, explicit legacy handling, advanced editing, query and exchange tests pass. No active term is available only in read-only raw text. |
| T05 | Round-trip a multilingual graph containing a Hub, a serial, roles, a music medium, a cartographic scale, a cyclic relationship, a blank node shared across graphs and an unknown extension. | Lossless dataset exchange is isomorphic. Guided edits change only selected assertions. A single-graph export cannot silently discard graph boundaries. |
| T06 | Import an external graph with extra parents, a remote locator and an access note. | Staging preserves all triples, local validation explains required choices, and no file, permission or retrieval job originates just from the locator. |
| T07 | Add a Work with a clear Gutenberg match and an original EPUB. | The worker uses an approved transfer route. Without approval clicks, it stores verified bytes in S3, records the match, creates a digital Instance and Item, and offers the EPUB through the web app and OPDS. |
| T08 | Add a Work with no match. Introduce a matching edition in the next snapshot and restart during the scheduled run. | Checkpoint recovery finds it once. A separate suppressed target stays suppressed. No unrelated Work is added. |
| T09 | Run two workers, replay the event and interrupt one after the S3 copy but before commit. | One attachment becomes active. A stale lease cannot publish. An orphan is reconciled without deleting a referenced version. |
| T10 | Scan a shelf with a duplicate, an unknown copy, a misplaced book and a concurrent move. | Each discrepancy is classified. The move conflict requires review. No unconfirmed status change occurs. Leading zeros survive export and re-import. |
| T11 | Log in with correct and incorrect issuer, audience, nonce, expiry, key and claim shapes, including overage and `library_librarians` without `library_users`. | Only a valid identity with required membership can enter. Key rotation works. A missing group mapping denies access everywhere. |
| T12 | Remove `library_users` while a browser, native reader and paired Basic reader are active. Repeat with membership unchanged past the 5-minute boundary, and with the issuer interrupted during refresh. | The application issues no new links, including for HEAD and resumed downloads, once the freshness bound passes. Links already issued fail within 5 minutes of issue. An expired claim is never reused. Removing only `library_librarians` ends librarian access within the same bound and leaves member access working. With membership unchanged, a renewable device keeps working. |
| T13 | Pair two devices, revoke one and attempt an administrative call using the other. | Revocation applies on the next request, the other device retains only reader access and the identity-provider password never enters the app. |
| T14 | As a member who is not a librarian, access a librarians-only collection through search, known IRIs, counts, relations, thumbnails, OPDS, graph queries and exports. | No unauthorized title, existence signal, count, signed link or byte leaks. |
| T15 | Validate root, facets, multi-page search, zero results, one publication and an authentication challenge. | Schema and semantic checks pass. Search expands `query` correctly, the empty feed remains navigable, and each publication has a usable protected acquisition link. |
| T16 | Use a registered Bearer client and an independent Basic-only OPDS 2.0 reader. Follow feed, cover and acquisition links, then resume a partial EPUB. Record the reader versions and any limitations. | Same-origin credentials work and are not forwarded to S3, no login HTML is returned, an expired link is replaced through the application URL, the final digest matches, and the download is absent after withdrawal even through an old cursor. |
| T17 | Send an invalid archive, active PDF, disallowed redirect, oversized response and unsupported RDF context. | Bounded processing stops safely, no internal destination is reached, and no rejected content becomes visible. |
| T18 | Try anonymous bucket reads and inspect browser and proxy logs. Corrupt a stored object and simulate an S3 outage. | Bucket denies anonymous access. Logs have no secrets or reading history. Affected delivery stops, metadata remains available, and verified recovery is possible. |
| T19 | Restore a backup taken before a withdrawal and before a reader revocation. | Withdrawn material stays hidden. Restored device grants are invalid. Verified Items, shelf assignments and checksums reconcile within the recovery target. |
| T20 | Run the reference load, and measure page experience in a repeatable lab setup with a mid-range phone and network profile. Separately, complete search, cataloging, upload, copy moves, pairing and conflict resolution by keyboard alone, at 400% zoom, and with NVDA in Firefox, VoiceOver in Safari on macOS and iOS, and TalkBack in Chrome. | Every target in section 13.3 is met. Each task can be completed in every combination, with no open WCAG 2.2 A or AA failure. Tested versions and measurements are recorded. |
| T21 | Upload a file with a signed form. Repeat with an oversized file, a changed key, an expired form, a second file through the same form and a browser that never returns. Download a large file. | S3 rejects the first three variations. Only the pinned version is checked and published, and the abandoned upload is still found. No file content passes through the web process in either direction. |
| T22 | Submit the application’s own forms in current Chrome, Firefox and Safari, then the same mutations from another site, with a `null` origin and without a CSRF token. Inspect headers on pages, errors, redirects and API responses. Sign out. | Only the application’s own forms succeed, including uploads to S3. Headers match section 13.2, with no policy violations in normal use. Sign-out completes, and Back reveals no collection data. |
| T23 | Let a session and its group evidence expire during a long edit and during an upload. Repeat after signing out, after losing membership and as a different person. | A warning appears in time and the idle limit can be extended. Entered values return for review after the same person signs in, and are never applied automatically or shown to anyone else. The uploaded file is found. |
| T24 | Repeat the core member and staff tasks with scripts disabled. Then search, filter, open a Work and go back, with and without scripts. Load covers with compatibility mode on and an expired session. | Every task can be completed. The same results, filters and scroll position return. No browser password prompt appears. |
| T25 | Install from the supplied instructions. Write, upload, read and delete objects under a disposable prefix. Run a dry-run match against a known fixture. Sign in as a member, a librarian, an account with only `library_librarians` and an account with neither. | Migrations and manifests are intact, anonymous S3 access is denied and the fixture matches. Only the member and the librarian can enter, with the right capabilities. |

### Release evidence

A release must include the pinned vocabulary manifest and coverage matrix, RDF exchange fixtures, provider mapping and policy tests, OPDS validation reports, client compatibility results, group denial tests, direct upload and download tests, accessibility results, the browser support policy, installation and recovery instructions, and a dated restore report. Publish a source capability table showing which connectors can search, resolve identifiers, download and refresh.

The operator must be able to trace one downloaded file back to its S3 version, digest, safety checks, source edition, matching evidence, BIBFRAME Item, Instance and Work. The operator must also be able to withdraw that file without losing the Work, changing a shelf record or allowing a scheduled job to restore access.
