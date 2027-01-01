-- Generated from ontology/bibframe-3.0.1.rdf by `cargo run -p bibframe_diesel_codegen`.

CREATE TYPE literal_property AS ENUM (
    'rdfs:label',
    'rdf:value',
    'qualifier',
    'date',
    'count',
    'code',
    'part',
    'mainTitle',
    'subtitle',
    'partNumber',
    'partName',
    'variantType',
    'originDate',
    'historyOfWork',
    'instrumentalType',
    'ensembleType',
    'voiceType',
    'musicSerialNumber',
    'musicOpusNumber',
    'musicThematicNumber',
    'musicKey',
    'legalDate',
    'version',
    'validDate',
    'natureOfContent',
    'temporalCoverage',
    'pattern',
    'hierarchicalLevel',
    'collectionOrganization',
    'degree',
    'duration',
    'ascensionAndDeclination',
    'coordinates',
    'equinox',
    'exclusionGRing',
    'outerGRing',
    'credits',
    'awards',
    'numberOfHands',
    'phonogramDate',
    'schedulePart',
    'edition',
    'itemPortion',
    'classificationPortion',
    'spanEnd',
    'table',
    'tableSeq',
    'responsibilityStatement',
    'editionStatement',
    'editionEnumeration',
    'provisionActivityStatement',
    'seriesStatement',
    'seriesEnumeration',
    'subseriesStatement',
    'subseriesEnumeration',
    'distributionStatement',
    'manufactureStatement',
    'productionStatement',
    'publicationStatement',
    'preferredCitation',
    'firstIssue',
    'lastIssue',
    'copyrightDate',
    'custodialHistory',
    'acquisitionTerms',
    'dimensions',
    'physicalLocation',
    'noteType',
    'changeDate',
    'creationDate',
    'generationDate'
);

CREATE TYPE resource_property AS ENUM (
    'relatedTo',
    'hasInstance',
    'instanceOf',
    'hasExpression',
    'expressionOf',
    'itemOf',
    'hasItem',
    'eventContent',
    'eventContentOf',
    'hasEquivalent',
    'hasPart',
    'partOf',
    'accompaniedBy',
    'accompanies',
    'hasDerivative',
    'derivativeOf',
    'precededBy',
    'succeededBy',
    'references',
    'referencedBy',
    'issuedWith',
    'otherPhysicalFormat',
    'hasReproduction',
    'reproductionOf',
    'dataSource',
    'hasSeries',
    'seriesOf',
    'hasSubseries',
    'subseriesOf',
    'supplement',
    'supplementTo',
    'arrangement',
    'arrangementOf',
    'translation',
    'translationOf',
    'originalVersion',
    'originalVersionOf',
    'index',
    'indexOf',
    'otherEdition',
    'findingAid',
    'findingAidOf',
    'separatedFrom',
    'splitInto',
    'replacementOf',
    'replacedBy',
    'mergerOf',
    'mergedToForm',
    'continues',
    'continuesInPart',
    'absorbed',
    'absorbedBy',
    'continuedBy',
    'continuedInPartBy'
);

-- The property that reads the same statement backwards; NULL if there is none.
-- A symmetric property is its own inverse.
CREATE FUNCTION resource_property_inverse(property resource_property)
RETURNS resource_property LANGUAGE sql IMMUTABLE PARALLEL SAFE
    RETURN CASE property
        WHEN 'relatedTo' THEN 'relatedTo'::resource_property
        WHEN 'hasInstance' THEN 'instanceOf'::resource_property
        WHEN 'instanceOf' THEN 'hasInstance'::resource_property
        WHEN 'hasExpression' THEN 'expressionOf'::resource_property
        WHEN 'expressionOf' THEN 'hasExpression'::resource_property
        WHEN 'itemOf' THEN 'hasItem'::resource_property
        WHEN 'hasItem' THEN 'itemOf'::resource_property
        WHEN 'eventContent' THEN 'eventContentOf'::resource_property
        WHEN 'eventContentOf' THEN 'eventContent'::resource_property
        WHEN 'hasEquivalent' THEN 'hasEquivalent'::resource_property
        WHEN 'hasPart' THEN 'partOf'::resource_property
        WHEN 'partOf' THEN 'hasPart'::resource_property
        WHEN 'accompaniedBy' THEN 'accompanies'::resource_property
        WHEN 'accompanies' THEN 'accompaniedBy'::resource_property
        WHEN 'hasDerivative' THEN 'derivativeOf'::resource_property
        WHEN 'derivativeOf' THEN 'hasDerivative'::resource_property
        WHEN 'precededBy' THEN 'succeededBy'::resource_property
        WHEN 'succeededBy' THEN 'precededBy'::resource_property
        WHEN 'references' THEN 'referencedBy'::resource_property
        WHEN 'referencedBy' THEN 'references'::resource_property
        WHEN 'issuedWith' THEN 'issuedWith'::resource_property
        WHEN 'otherPhysicalFormat' THEN 'otherPhysicalFormat'::resource_property
        WHEN 'hasReproduction' THEN 'reproductionOf'::resource_property
        WHEN 'reproductionOf' THEN 'hasReproduction'::resource_property
        WHEN 'hasSeries' THEN 'seriesOf'::resource_property
        WHEN 'seriesOf' THEN 'hasSeries'::resource_property
        WHEN 'hasSubseries' THEN 'subseriesOf'::resource_property
        WHEN 'subseriesOf' THEN 'hasSubseries'::resource_property
        WHEN 'supplement' THEN 'supplementTo'::resource_property
        WHEN 'supplementTo' THEN 'supplement'::resource_property
        WHEN 'arrangement' THEN 'arrangementOf'::resource_property
        WHEN 'arrangementOf' THEN 'arrangement'::resource_property
        WHEN 'translation' THEN 'translationOf'::resource_property
        WHEN 'translationOf' THEN 'translation'::resource_property
        WHEN 'originalVersion' THEN 'originalVersionOf'::resource_property
        WHEN 'originalVersionOf' THEN 'originalVersion'::resource_property
        WHEN 'index' THEN 'indexOf'::resource_property
        WHEN 'indexOf' THEN 'index'::resource_property
        WHEN 'otherEdition' THEN 'otherEdition'::resource_property
        WHEN 'findingAid' THEN 'findingAidOf'::resource_property
        WHEN 'findingAidOf' THEN 'findingAid'::resource_property
        WHEN 'separatedFrom' THEN 'continuedInPartBy'::resource_property
        WHEN 'splitInto' THEN 'continuesInPart'::resource_property
        WHEN 'replacementOf' THEN 'replacedBy'::resource_property
        WHEN 'replacedBy' THEN 'replacementOf'::resource_property
        WHEN 'mergerOf' THEN 'mergedToForm'::resource_property
        WHEN 'mergedToForm' THEN 'mergerOf'::resource_property
        WHEN 'continues' THEN 'continuedBy'::resource_property
        WHEN 'continuesInPart' THEN 'splitInto'::resource_property
        WHEN 'absorbed' THEN 'absorbedBy'::resource_property
        WHEN 'absorbedBy' THEN 'absorbed'::resource_property
        WHEN 'continuedBy' THEN 'continues'::resource_property
        WHEN 'continuedInPartBy' THEN 'separatedFrom'::resource_property
    END;

-- Whether statements using the property belong in a link table of their own, not
-- in resource_relationship. A property shares its table with its inverse.
CREATE FUNCTION resource_property_has_link_table(property resource_property)
RETURNS boolean LANGUAGE sql IMMUTABLE PARALLEL SAFE
    RETURN property IN (
        'hasInstance',
        'instanceOf',
        'itemOf',
        'hasItem',
        'eventContent',
        'eventContentOf',
        'otherPhysicalFormat',
        'hasReproduction',
        'reproductionOf',
        'arrangement',
        'arrangementOf'
    );

-- The class that a literal property's subjects must have; NULL if any will do.
CREATE FUNCTION literal_property_domain(property literal_property)
RETURNS text LANGUAGE sql IMMUTABLE PARALLEL SAFE
    RETURN CASE property
        WHEN 'mainTitle' THEN 'Title'
        WHEN 'subtitle' THEN 'Title'
        WHEN 'partNumber' THEN 'Title'
        WHEN 'partName' THEN 'Title'
        WHEN 'variantType' THEN 'VariantTitle'
        WHEN 'originDate' THEN 'Work'
        WHEN 'historyOfWork' THEN 'Work'
        WHEN 'instrumentalType' THEN 'MusicInstrument'
        WHEN 'ensembleType' THEN 'Ensemble'
        WHEN 'voiceType' THEN 'MusicVoice'
        WHEN 'musicSerialNumber' THEN 'Work'
        WHEN 'musicOpusNumber' THEN 'Work'
        WHEN 'musicThematicNumber' THEN 'Work'
        WHEN 'musicKey' THEN 'Work'
        WHEN 'legalDate' THEN 'Work'
        WHEN 'version' THEN 'Work'
        WHEN 'validDate' THEN 'Work'
        WHEN 'temporalCoverage' THEN 'Work'
        WHEN 'pattern' THEN 'CollectionArrangement'
        WHEN 'hierarchicalLevel' THEN 'CollectionArrangement'
        WHEN 'collectionOrganization' THEN 'CollectionArrangement'
        WHEN 'degree' THEN 'Dissertation'
        WHEN 'ascensionAndDeclination' THEN 'Cartographic'
        WHEN 'coordinates' THEN 'Cartographic'
        WHEN 'equinox' THEN 'Cartographic'
        WHEN 'exclusionGRing' THEN 'Cartographic'
        WHEN 'outerGRing' THEN 'Cartographic'
        WHEN 'numberOfHands' THEN 'MediumComponent'
        WHEN 'schedulePart' THEN 'Classification'
        WHEN 'edition' THEN 'Classification'
        WHEN 'itemPortion' THEN 'Classification'
        WHEN 'classificationPortion' THEN 'Classification'
        WHEN 'spanEnd' THEN 'Classification'
        WHEN 'table' THEN 'Classification'
        WHEN 'tableSeq' THEN 'Classification'
        WHEN 'responsibilityStatement' THEN 'Instance'
        WHEN 'editionStatement' THEN 'Instance'
        WHEN 'editionEnumeration' THEN 'Instance'
        WHEN 'provisionActivityStatement' THEN 'Instance'
        WHEN 'seriesStatement' THEN 'Instance'
        WHEN 'subseriesStatement' THEN 'Instance'
        WHEN 'subseriesEnumeration' THEN 'Instance'
        WHEN 'distributionStatement' THEN 'Instance'
        WHEN 'manufactureStatement' THEN 'Instance'
        WHEN 'productionStatement' THEN 'Instance'
        WHEN 'publicationStatement' THEN 'Instance'
        WHEN 'dimensions' THEN 'Instance'
        WHEN 'physicalLocation' THEN 'Item'
        WHEN 'noteType' THEN 'Note'
        WHEN 'changeDate' THEN 'AdminMetadata'
        WHEN 'creationDate' THEN 'AdminMetadata'
        WHEN 'generationDate' THEN 'AdminMetadata'
    END;

INSERT INTO class (name, parent, class_table, label, definition) VALUES
    ('DescriptionLevel', NULL, 'description_level', 'Description level', 'Designation of the descriptive content of the metadata'),
    ('Relationship', NULL, 'relationship', 'Relationship', 'Type of relationship between resources'),
    ('Work', NULL, 'work', 'Work', 'Resource reflecting a conceptual essence of a cataloging resource'),
    ('Instance', NULL, 'instance', 'Instance', 'Resource reflecting an individual, material embodiment of a Work'),
    ('Item', NULL, 'item', 'Item', 'Single example of an Instance'),
    ('Hub', NULL, 'hub', 'Hub', 'An abstract resource that functions as a bridge between two Works'),
    ('Text', 'Work', 'work', 'Text', 'Resource intended to be perceived visually and understood through the use of language in written or spoken form'),
    ('Cartography', 'Work', 'work', 'Cartography', 'Resource that shows spatial information, including maps, atlases, globes, digital, and other cartographic resources'),
    ('Audio', 'Work', 'work', 'Audio', 'Resources expressed in an audible form, including music or other sounds'),
    ('NotatedMusic', 'Work', 'work', 'Notated music', 'Graphic, non-realized representations of musical works intended to be perceived visually'),
    ('NotatedMovement', 'Work', 'work', 'Notated movement', 'Graphic, non-realized representations of movement intended to be perceived visually, e.g. dance'),
    ('Dataset', 'Work', 'work', 'Dataset', 'Data encoded in a defined structure, including numeric data, environmental data, etc., used by applications software'),
    ('StillImage', 'Work', 'work', 'Still image', 'Resource expressed through line, shape, shading, etc., intended to be perceived visually as a still image or images in two dimensions, including two-dimensional images and slides and transparencies'),
    ('MovingImage', 'Work', 'work', 'Moving image', 'Images intended to be perceived as moving, including motion pictures (using live action and/or animation) or video recordings of performances or events'),
    ('Object', 'Work', 'work', 'Three-dimensional object', 'Resource in a form intended to be perceived visually in three-dimensions, including man-made objects such as models, sculptures, clothing, and toys, as well as naturally occurring objects such as specimens mounted for viewing'),
    ('Multimedia', 'Work', 'work', 'Software or multimedia', 'Electronic resource which is a computer program or consists of multiple media types that are software driven, such as videogames'),
    ('MixedMaterial', 'Work', 'work', 'Mixed material', 'Resource comprised of multiple types which is not driven by software, e.g. an archival collection of text, photographs and sound recordings'),
    ('Print', 'Instance', 'instance', 'Printed', 'Resource that is printed'),
    ('Manuscript', 'Work', 'work', 'Manuscript', 'Resource which is written in handwriting or typescript'),
    ('Archival', 'Instance', 'instance', 'Archival controlled', 'Resources organically created, accumulated, and/or used by a person, family, or organization in the course of conduct of affairs and preserved because of their continuing value'),
    ('Tactile', 'Instance', 'instance', 'Tactile material', 'Resource that is intended to be perceived by touch'),
    ('Collection', 'Work', 'work', 'Collection', 'Aggregation of resources, generally gathered together artificially'),
    ('Electronic', 'Instance', 'instance', 'Electronic', 'Resource that is intended for manipulation by a computer, accessed either directly or remotely'),
    ('Arrangement', 'Work', 'work', 'Arrangement', 'Resource that represents an arrangement of another resource'),
    ('MusicAudio', 'Audio', 'work', 'Music audio', 'Music resource expressed in an audible form'),
    ('NonMusicAudio', 'Audio', 'work', 'Non-music audio', 'Resource expressed in an audible form, including spoken word and other non-musical sounds'),
    ('Integrating', 'Work', 'work', 'Integrating resource', 'Resource that is added to or changed by updates that do not remain discrete but are integrated into the whole'),
    ('Kit', 'MixedMaterial', 'work', 'Kit', 'Resource that contains a mixture of various components issued as a unit and intended primarily for instructional purposes'),
    ('Monograph', 'Work', 'work', 'Monograph', 'Resource that is issued as a single physical unit or intangible single logical unit'),
    ('Serial', 'Work', 'work', 'Serial', 'Resource that is issued in successive parts, usually numbered, that has no predetermined conclusion'),
    ('Series', 'Work', 'work', 'Series', 'Resource with a collective title that applies to a group of separate resources, each of which also has its own title'),
    ('Microform', 'Instance', 'instance', 'Microform', 'Resource that contains microimages, either transparent or opaque, that may be reproductions of existing textual or graphic materials or may be original publications'),
    ('Note', NULL, 'note', 'Note', 'Information, usually in textual form, on attributes of a resource or some aspect of a resource'),
    ('Identifier', NULL, 'identifier', 'Identifier', 'Token or name that is associated with a resource, such as a URI or an ISBN'),
    ('Unit', NULL, 'unit', 'Unit', 'Units in which a value is expressed'),
    ('Role', NULL, 'role', 'Role', 'Function played or provided by a contributor, e.g., author or illustrator'),
    ('Source', NULL, 'source', 'Source', 'Resource from which value or label came or was derived'),
    ('Status', NULL, 'status', 'Status', 'Designation of the validity or position of something, e.g., whether something is incorrect or available'),
    ('Relation', NULL, 'relation', 'Relation', 'Associated resource and its relationship to the resource being described'),
    ('Agent', NULL, 'agent', 'Agent', 'Entity having a role in a resource, such as a person or organization'),
    ('Person', 'Agent', 'agent', 'Person', 'Individual or identity established by an individual (either alone or in collaboration with one or more other individuals)'),
    ('Family', 'Agent', 'agent', 'Family', 'Two or more persons related by birth, marriage, adoption, civil union, or similar legal status, or who otherwise present themselves as a family'),
    ('Organization', 'Agent', 'agent', 'Organization', 'Corporation or group of persons and/or organizations that acts, or may act, as a unit'),
    ('Jurisdiction', 'Agent', 'agent', 'Jurisdiction', 'Legal or political unit administering a geographic area'),
    ('Meeting', 'Agent', 'agent', 'Meeting', 'Gathering of individuals or representatives of various bodies for the purpose of discussing and/or acting on topics of common interest'),
    ('Topic', NULL, 'topic', 'Topic', 'Concept or area of knowledge'),
    ('Temporal', NULL, 'temporal', 'Temporal concept', 'Chronological period'),
    ('Place', NULL, 'place', 'Place', 'Geographic location'),
    ('Event', NULL, 'event', 'Event entity', 'Something that happens at a certain time and location, such as a performance, speech, or athletic event'),
    ('Contribution', NULL, 'contribution', 'Contribution', 'Agent and role with respect to the resource being described'),
    ('PrimaryContribution', 'Contribution', 'contribution', 'Primary contribution', 'Contribution for which the agent is the name chosen as the name part of the name and title access point'),
    ('Content', NULL, 'content', 'Content type', 'Categorization reflecting the fundamental form of communication in which the content is expressed and the human sense through which it is intended to be perceived'),
    ('Media', NULL, 'media', 'Media type', 'Categorization reflecting the general type of intermediation device required to view, play, run, etc., the content of a resource'),
    ('Carrier', NULL, 'carrier', 'Carrier type', 'Categorization reflecting the format of the storage medium and housing of a carrier'),
    ('GenreForm', NULL, 'genre_form', 'Genre/form', 'Form category or genre to which a resource belongs'),
    ('Title', NULL, 'title', 'Title entity', 'Title information relating to a resource: work title, preferred title, instance title, transcribed title, translated title, variant form of title, etc.'),
    ('VariantTitle', 'Title', 'title', 'Title variation', 'Title associated with the resource that is different from the Work or Instance title'),
    ('KeyTitle', 'VariantTitle', 'title', 'Key title', 'Unique title for a continuing resource that is assigned by the ISSN International Center in conjunction with an ISSN'),
    ('AbbreviatedTitle', 'VariantTitle', 'title', 'Abbreviated title', 'Title as abbreviated for citation, indexing, and/or identification'),
    ('ParallelTitle', 'VariantTitle', 'title', 'Parallel title proper', 'Title in another language and/or script'),
    ('CollectiveTitle', 'VariantTitle', 'title', 'Collective title', 'Title for a compilation of resources'),
    ('TransliteratedTitle', 'VariantTitle', 'title', 'Transliterated title', 'Title transliterated from one script to another'),
    ('Language', NULL, 'language', 'Language entity', 'Language entity'),
    ('MusicMedium', NULL, 'music_medium', 'Music medium information', 'Summary statement of the medium for a musical work'),
    ('MusicInstrument', NULL, 'music_instrument', 'Musical instrument', 'Instrument for which a musical work is appropriate'),
    ('Ensemble', NULL, 'ensemble', 'Ensemble', 'Composition of the ensemble, including the size of the ensemble and the medium of performance components'),
    ('MusicEnsemble', 'Ensemble', 'ensemble', 'Music ensemble', 'Ensemble for which a musical work is appropriate'),
    ('MusicVoice', NULL, 'music_voice', 'Music voice', 'Voice for which a musical work is appropriate'),
    ('OpusNumber', 'Identifier', 'identifier', 'Opus number', 'An opus number assigned to a musical work'),
    ('SerialNumber', 'Identifier', 'identifier', 'Serial number', 'A serial number assigned to a work'),
    ('ThematicCatalogNumber', 'Identifier', 'identifier', 'Thematic catalog number', 'A numeric or alphanumeric designation of a musical work as found in a thematic index or catalog'),
    ('VideogamePlatformId', 'Identifier', 'identifier', 'Videogame platform identifier', 'An identifier assigned to a videogame platform'),
    ('GeographicCoverage', NULL, 'geographic_coverage', 'Geographic coverage', 'Geographic coverage of the content of the resource'),
    ('IntendedAudience', NULL, 'intended_audience', 'Intended audience information', 'Information that identifies the specific intended or target audience or intellectual level for which the content described is considered appropriate; also used to record interest and motivation levels and special learner characteristics'),
    ('CollectionArrangement', NULL, 'collection_arrangement', 'Organization of materials information', 'Information about the organization and arrangement of a collection of items'),
    ('Dissertation', NULL, 'dissertation', 'Dissertation information', 'Information about a work presented as part of the formal requirements for an academic degree'),
    ('Summary', NULL, 'summary', 'Summary', 'Description of the content of a resource, such as an abstract, summary, etc.'),
    ('Capture', NULL, 'capture', 'Capture of content', 'Information about place and date associated with the capture (i.e., recording, filming, etc.) of the content of a resource'),
    ('Notation', NULL, 'notation', 'Notation', 'Information on the alphabet, script, or symbol system used to convey the content of the resource, including specialized scripts, typefaces, tactile notation, movement notation, and musical notation'),
    ('ContentAccessibility', NULL, 'content_accessibility', 'Content accessibility information', 'Information that assists those with a sensory impairment for greater understanding of content, e.g., captions'),
    ('Script', 'Notation', 'notation', 'Script', 'Information on the script, or symbol system used to convey the content of a text resource'),
    ('MusicNotation', 'Notation', 'notation', 'Music notation', 'Information on the symbol system used to convey the content of a music resource'),
    ('TactileNotation', 'Notation', 'notation', 'Tactile notation', 'Information on the symbol system used to convey the content of a tactile resource'),
    ('MovementNotation', 'Notation', 'notation', 'Movement notation', 'Information on the symbol system used to convey the content of a movement resource'),
    ('Illustration', NULL, 'illustration', 'Illustrative content', 'Information about content intended to illustrate a resource'),
    ('SupplementaryContent', NULL, 'supplementary_content', 'Supplementary material', 'Index, bibliography, appendix, etc. intended to supplement the primary content of a resource'),
    ('ColorContent', NULL, 'color_content', 'Color content', 'Color characteristics of a resource, e.g., black and white, multicolored, etc.'),
    ('SoundContent', NULL, 'sound_content', 'Sound content', 'Indication of whether the production of sound is an integral part of the resource'),
    ('AspectRatio', NULL, 'aspect_ratio', 'Aspect ratio', 'Proportional relationship between an image''s width and its height'),
    ('MusicFormat', NULL, 'music_format', 'Notated music format', 'Layout for content of a resource that is presented in the form of musical notation'),
    ('Scale', NULL, 'scale', 'Scale', 'Ratio of the dimensions of a form contained or embodied in a resource to the dimensions of the entity it represents, e.g., for images or cartographic resources'),
    ('Cartographic', NULL, 'cartographic', 'Cartographic information', 'Content that represents the whole or part of the earth, any celestial body, or imaginary place at any scale'),
    ('Projection', NULL, 'projection', 'Projection', 'Method or system used to represent the surface of the earth or of a celestial sphere on a plane'),
    ('Classification', NULL, 'classification', 'Classification entity', 'System of coding and organizing materials according to their subject'),
    ('ClassificationDdc', 'Classification', 'classification', 'DDC Classification', 'Dewey Decimal Classification number used for subject access'),
    ('ClassificationLcc', 'Classification', 'classification', 'LCC Classification', 'Library of Congress Classification number used for subject access'),
    ('ClassificationUdc', 'Classification', 'classification', 'UDC Classification', 'Universal Decimal Classification number used for subject access'),
    ('ClassificationNlm', 'Classification', 'classification', 'NLM classification', 'National Library of Medicine Classification number used for subject access'),
    ('ClassificationNal', 'Classification', 'classification', 'NAL classification', 'National Library of Agriculture number used for subject access'),
    ('DramaticRole', NULL, 'dramatic_role', 'Dramatic role', 'The dramatic role performed by a contributing agent'),
    ('EnsembleSize', NULL, 'ensemble_size', 'Ensemble size', 'A designation of the size of the individual musical ensemble'),
    ('KeyMode', NULL, 'key_mode', 'Key and mode', 'Key and mode, or key only if no mode is present, of a music work'),
    ('MediumComponent', NULL, 'medium_component', 'Medium component', 'An individual component of a medium of performance, gathering together the medium of performance, medium count, number of hands, and component qualifier'),
    ('MediumComponentQualifier', NULL, 'medium_component_qualifier', 'Medium component qualifier', 'Relates a medium component to a qualifier (solo, optional, etc.) that affects the medium component'),
    ('MediumOfPerformance', NULL, 'medium_of_performance', 'Medium of performance', 'An individual instrument, voice, ensemble, or instrumental group'),
    ('Mode', NULL, 'mode', 'Mode', 'Mode (not associated with a key) of a musical work'),
    ('Tempo', NULL, 'tempo', 'Tempo', 'The speed of pace of a music work, whether declared in a score or performed'),
    ('Frequency', NULL, 'frequency', 'Frequency', 'Information about intervals at which the parts of a serially produced resource or the updates to an integrating resource are issued'),
    ('PubFrequency', NULL, 'pub_frequency', 'Publication Frequency', 'Information about the publication frequency of a resource'),
    ('Issuance', NULL, 'issuance', 'Mode of issuance', 'Information about whether a resource is issued in one or more parts, the way it is updated, and its intended termination'),
    ('ProvisionActivity', NULL, 'provision_activity', 'Provider entity', 'Information about the agent or place relating to the publication, printing, distribution, issue, release, or production of a resource'),
    ('Distribution', 'ProvisionActivity', 'provision_activity', 'Distributor', 'Information relating to distribution of a resource'),
    ('Manufacture', 'ProvisionActivity', 'provision_activity', 'Manufacturer', 'Information relating to manufacture of a resource'),
    ('Publication', 'ProvisionActivity', 'provision_activity', 'Publisher', 'Information relating to publication of a resource'),
    ('Production', 'ProvisionActivity', 'provision_activity', 'Producer', 'Information relating to production of a resource'),
    ('Modification', 'ProvisionActivity', 'provision_activity', 'Modification', 'Information relating to modification of a resource'),
    ('AcquisitionSource', NULL, 'acquisition_source', 'Acquisition source', 'Information about an organization, person, etc., from which a resource may be obtained'),
    ('CopyrightRegistration', NULL, 'copyright_registration', 'Copyright registration', 'Copyright or Legal Deposit registration information'),
    ('CoverArt', NULL, 'cover_art', 'Cover art', 'Cover illustration of a resource'),
    ('Review', NULL, 'review', 'Review', 'Review of a resource'),
    ('TableOfContents', NULL, 'table_of_contents', 'Table of contents', 'Table of contents of a resource'),
    ('Relief', NULL, 'relief', 'Relief', 'Relief term specified on a cartographic resource'),
    ('CaptureStorage', 'SoundCharacteristic', 'sound_characteristic', 'Capture and Storage Technique', 'Specifies the sound capture and storage technique used on a sound recording resource'),
    ('Extent', NULL, 'extent', 'Extent', 'Number and type of units and/or subunits making up a resource'),
    ('Material', NULL, 'material', 'Material', 'Substance or composition of the resource'),
    ('BaseMaterial', 'Material', 'material', 'Base material', 'Underlying physical material of a resource'),
    ('AppliedMaterial', 'Material', 'material', 'Applied material', 'Physical or chemical substance applied to a base material of a resource'),
    ('Emulsion', NULL, 'emulsion', 'Emulsion', 'Suspension of light-sensitive chemicals used as a coating on a microfilm or microfiche, e.g., silver halide'),
    ('Mount', NULL, 'mount', 'Mount', 'Physical material or object used for the support or backing to which the base material of a resource has been attached'),
    ('ProductionMethod', NULL, 'production_method', 'Production method', 'Process used to produce a resource'),
    ('Generation', NULL, 'generation', 'Generation', 'Relationship between an original carrier and the carrier of a reproduction made from the original'),
    ('Layout', NULL, 'layout', 'Layout', 'Arrangement of text, images, tactile notation, etc., in a resource'),
    ('BookFormat', NULL, 'book_format', 'Book format', 'Result of folding a printed sheet to form a gathering of leaves'),
    ('FontSize', NULL, 'font_size', 'Font size', 'Size of the type used to represent the characters and symbols in a resource'),
    ('Polarity', NULL, 'polarity', 'Polarity', 'Relationship of the colors and tones in an image to the colors and tones of the object reproduced'),
    ('ReductionRatio', NULL, 'reduction_ratio', 'Reduction ratio', 'Size of a micro-image in relation to the original from which it was produced'),
    ('Binding', NULL, 'binding', 'Binding method', 'Information about methods used to bind a published or unpublished resource, or other binding information'),
    ('SoundCharacteristic', NULL, 'sound_characteristic', 'Sound characteristic', 'Technical specification relating to the encoding of sound in a resource'),
    ('RecordingMethod', 'SoundCharacteristic', 'sound_characteristic', 'Type of recording', 'Method used to encode audio content for playback, e.g., analog, digital'),
    ('RecordingMedium', 'SoundCharacteristic', 'sound_characteristic', 'Recording medium', 'Type of medium used to record sound on an audio carrier, e.g., magnetic, optical'),
    ('PlayingSpeed', 'SoundCharacteristic', 'sound_characteristic', 'Playing speed', 'Speed at which an audio carrier must be operated to produce the sound intended, e.g., 78 rpm, 19 cm/s'),
    ('GrooveCharacteristic', 'SoundCharacteristic', 'sound_characteristic', 'Groove characteristic', 'Groove width of an analog disc or the groove pitch of an analog cylinder, e.g., coarse groove, microgroove'),
    ('TrackConfig', 'SoundCharacteristic', 'sound_characteristic', 'Track configuration', 'Configuration of the audio track on a sound-track film, e.g., center track, edge track'),
    ('TapeConfig', 'SoundCharacteristic', 'sound_characteristic', 'Tape configuration', 'Number of tracks on an audiotape, e.g., 12 track'),
    ('PlaybackChannels', 'SoundCharacteristic', 'sound_characteristic', 'Configuration of playback channels', 'Configuration/number of sound channels used to make a recording, such as one channel for a monophonic recording, e.g., mono, stereo, quadraphonic, surround'),
    ('PlaybackCharacteristic', 'SoundCharacteristic', 'sound_characteristic', 'Special playback characteristics', 'Equalization system, noise reduction system, etc., used in making an audio recording, e.g., CCIR standard, CX encoded, Dolby'),
    ('ProjectionCharacteristic', NULL, 'projection_characteristic', 'Projection characteristic', 'Technical specification relating to the projection of a motion picture film'),
    ('PresentationFormat', 'ProjectionCharacteristic', 'projection_characteristic', 'Presentation format', 'Format used in the production of a projected image, e.g., Cinerama, IMAX'),
    ('ProjectionSpeed', 'ProjectionCharacteristic', 'projection_characteristic', 'Projection speed', 'Speed at which a projected carrier must be operated to produce the moving image intended, e.g., 20 fps'),
    ('VideoCharacteristic', NULL, 'video_characteristic', 'Video characteristic', 'Technical specification relating to the encoding of video images in a resource'),
    ('VideoFormat', 'VideoCharacteristic', 'video_characteristic', 'Video format', 'Standard, etc., used to encode the analog video content of a resource, e.g., Beta, 8mm'),
    ('BroadcastStandard', 'VideoCharacteristic', 'video_characteristic', 'Broadcast standard', 'System used to format a video resource for television broadcast, e.g., HDTV, PAL'),
    ('DigitalCharacteristic', NULL, 'digital_characteristic', 'Digital characteristic', 'Technical specification relating to the digital encoding of text, image, audio, video, and other types of data in a resource'),
    ('FileType', 'DigitalCharacteristic', 'digital_characteristic', 'File type', 'General type of data content encoded in a computer file, e.g., text file, audio file'),
    ('EncodingFormat', 'DigitalCharacteristic', 'digital_characteristic', 'Encoding format', 'Schema, standard, etc., used to encode the digital content of a resource, e.g., MP3, XML, JPEG'),
    ('FileSize', 'DigitalCharacteristic', 'digital_characteristic', 'File size', 'Number of bytes in a digital file, e.g., 162 KB'),
    ('Resolution', 'DigitalCharacteristic', 'digital_characteristic', 'Resolution', 'Clarity or fineness of detail in a digital image, expressed by the measurement of the image in pixels, etc., e.g., 3.1 megapixels'),
    ('RegionalEncoding', 'DigitalCharacteristic', 'digital_characteristic', 'Regional encoding', 'Identification of the region of the world for which a videodisc has been encoded, e.g., region 4'),
    ('EncodedBitrate', 'DigitalCharacteristic', 'digital_characteristic', 'Encoded bitrate', 'Speed at which streaming audio, video, etc., is designed to play, e.g., 32 kbps'),
    ('CartographicDataType', 'DigitalCharacteristic', 'digital_characteristic', 'Digital cartographic data type', 'Data type for encoding of geospatial information in a cartographic resource, e.g., raster, vector, point'),
    ('CartographicObjectType', 'DigitalCharacteristic', 'digital_characteristic', 'Digital cartographic object type', 'Object type for encoding of geospatial information in a cartographic resource, e.g., point, line, polygon'),
    ('ObjectCount', 'DigitalCharacteristic', 'digital_characteristic', 'Digital cartographic object count', 'Number of objects in encoded geospatial information in a cartographic resource'),
    ('SystemRequirement', NULL, 'system_requirement', 'System Requirement', 'Equipment or system requirements beyond what is normal and obvious for the type of carrier or type of file, such as make and model of equipment or hardware, operating system, amount of memory, programming language, other necessary software, any plug-ins or peripherals required to play, view, or run the resource'),
    ('EnumerationAndChronology', NULL, 'enumeration_and_chronology', 'Enumeration and chronology', 'Numbering or other enumeration and dates associated with issues or items held'),
    ('Enumeration', 'EnumerationAndChronology', 'enumeration_and_chronology', 'Enumeration', 'Numbering or other enumeration associated with issues or items held'),
    ('Chronology', 'EnumerationAndChronology', 'enumeration_and_chronology', 'Chronology', 'Dates associated with issues or items held'),
    ('Sublocation', NULL, 'sublocation', 'Sublocation', 'Specific place within the holding entity where the item is located or made available'),
    ('ShelfMark', 'Identifier', 'identifier', 'Shelf location', 'Piece/item identifier, such as a call or other type of number'),
    ('ShelfMarkDdc', 'ShelfMark', 'identifier', 'DDC call number', 'Shelf mark based on Dewey Decimal Classification'),
    ('ShelfMarkLcc', 'ShelfMark', 'identifier', 'LCC call number', 'Shelf mark based on Library of Congress Classification'),
    ('ShelfMarkUdc', 'ShelfMark', 'identifier', 'UDC call number', 'Shelf mark based on Universal Decimal Classification'),
    ('ShelfMarkNlm', 'ShelfMark', 'identifier', 'NLM call number', 'Shelf mark based on National Library of Medicine Classification'),
    ('UsageAndAccessPolicy', NULL, 'usage_and_access_policy', 'Use and access conditions', 'General statement of allowances and restrictions on access to a resource, including retention, reproduction, access, and lending'),
    ('AccessPolicy', 'UsageAndAccessPolicy', 'usage_and_access_policy', 'Access policy', 'Access restrictions and allowances regarding access to a resource, e.g., lending policy, access restrictions, embargos'),
    ('UsePolicy', 'UsageAndAccessPolicy', 'usage_and_access_policy', 'Use policy', 'Usage limitations placed on a resource with respect to reproduction, publication, exhibition, etc.'),
    ('RetentionPolicy', 'UsageAndAccessPolicy', 'usage_and_access_policy', 'Retention policy', 'Policy of holding institution for retaining resource'),
    ('ImmediateAcquisition', NULL, 'immediate_acquisition', 'Immediate acquisition', 'Information about the circumstances, e.g., source, date, method, under which the resource was directly acquired'),
    ('AccessionNumber', 'Identifier', 'identifier', 'Accession number', 'Accession Number'),
    ('Ansi', 'Identifier', 'identifier', 'ANSI number', 'American National Standards Institute identifier'),
    ('AudioIssueNumber', 'Identifier', 'identifier', 'Audio issue number', 'Number assigned by publishers of sound recordings to identify the issue designation, or serial identification, of the resource'),
    ('AudioTake', 'Identifier', 'identifier', 'Audio recording take', 'Identifier assigned to the smallest identifiable unit of a recording session, e.g., a specific recording of an individual song'),
    ('Barcode', 'Identifier', 'identifier', 'Barcode', 'Optical machine-readable representation of data relating to the item to which it is attached'),
    ('Coden', 'Identifier', 'identifier', 'CODEN', 'Identifier for scientific and technical periodical titles assigned by the International CODEN Section of Chemical Abstracts Service'),
    ('CopyrightNumber', 'Identifier', 'identifier', 'Copyright-legal deposit number', 'Identifier assigned to a copyright registration or legal deposit'),
    ('DissertationIdentifier', 'Identifier', 'identifier', 'Dissertation Identifier', 'Identifier assigned to a thesis or dissertation for identification purposes'),
    ('Doi', 'Identifier', 'identifier', 'DOI', 'Digital Object Identifier'),
    ('Ean', 'Identifier', 'identifier', 'EAN', 'International Article Identifier'),
    ('Eidr', 'Identifier', 'identifier', 'EIDR', 'Entertainment Identifier Registry'),
    ('Fingerprint', 'Identifier', 'identifier', 'Fingerprint identifier', 'Identifier that is used to assist in the identification of antiquarian books by recording information comprising groups of characters taken from specified positions on specified pages of the book'),
    ('Gtin14Number', 'Identifier', 'identifier', 'Global Trade Item Number 14', '14-digit number assigned to identify trade items as various packaging levels that encompasses EAN/UCC-128 and ITF-14'),
    ('Hdl', 'Identifier', 'identifier', 'Handle', 'Unique and persistent identifier for digital objects developed by the Corporation for National Research Initiatives'),
    ('Isan', 'Identifier', 'identifier', 'ISAN', 'International Standard Audiovisual Number'),
    ('Isbn', 'Identifier', 'identifier', 'ISBN', 'International Standard Book Number'),
    ('Ismn', 'Identifier', 'identifier', 'ISMN', 'International Standard Music Number'),
    ('Isni', 'Identifier', 'identifier', 'ISNI', 'International Standard Name Identifier, a unique, persistent reference number for the identities of contributors to creative works'),
    ('Iso', 'Identifier', 'identifier', 'ISO number', 'International Organization for Standardization standard number'),
    ('Isrc', 'Identifier', 'identifier', 'ISRC', 'International Standard Recording Code'),
    ('Issn', 'Identifier', 'identifier', 'ISSN', 'International Standard Serial Number'),
    ('IssnL', 'Identifier', 'identifier', 'ISSN-L', 'International Standard Serial Number that links together various media versions of a continuing resource'),
    ('Istc', 'Identifier', 'identifier', 'ISTC', 'International Standard Text Code, a numbering system developed to enable the unique identification of textual works'),
    ('Iswc', 'Identifier', 'identifier', 'ISWC', 'International Standard Musical Work Code, a unique, persistent reference number for the identification of musical works'),
    ('LcOverseasAcq', 'Identifier', 'identifier', 'LC acquisition program', 'Identification number assigned by the Library of Congress to works acquired through one of its collaborative overseas acquisition programs'),
    ('Lccn', 'Identifier', 'identifier', 'LCCN', 'Library of Congress Control Number that identifies a resource description'),
    ('Local', 'Identifier', 'identifier', 'Local identifier', 'Identifier established locally and not a standard number'),
    ('MatrixNumber', 'Identifier', 'identifier', 'Audio matrix number', 'Matrix identifier assigned to the master from which a specific sound recording was pressed'),
    ('MusicDistributorNumber', 'Identifier', 'identifier', 'Music distributor number', 'Identifier appearing on a resource assigned by a distributor to a specific audio recording, notated music publication, music-related publication, or videorecording'),
    ('MusicPlate', 'Identifier', 'identifier', 'Music plate number', 'Identifiers assigned by a music publisher or printer to the printing plates for the notated portion of a notated music publication, or an identifier that emulates the printing plate tradition in contemporary publications'),
    ('MusicPublisherNumber', 'Identifier', 'identifier', 'Music publisher number', 'Identifier assigned to a notated music publication other than an issue, matrix, or plate number'),
    ('Nbn', 'Identifier', 'identifier', 'NBN', 'National Bibliography Number that identifies a resource description'),
    ('OclcNumber', 'Identifier', 'identifier', 'OCLC number', 'Identifier assigned by OCLC'),
    ('PostalRegistration', 'Identifier', 'identifier', 'Postal registration number', 'Number assigned to a publication for which the specified postal service permits the use of a special mailing class privilege'),
    ('PublisherNumber', 'Identifier', 'identifier', 'Publisher number', 'Number assigned by a publisher that is not one of the specific defined types'),
    ('ReportNumber', 'Identifier', 'identifier', 'Technical report number', 'Identification number of a technical report that is not a Standard Technical Report Number'),
    ('Sici', 'Identifier', 'identifier', 'SICI', 'Serial Item and Contribution Identifier'),
    ('StockNumber', 'Identifier', 'identifier', 'Stock number', 'Identification number used for stock purposes and assigned by agencies such as distributors, publishers, or vendors'),
    ('Strn', 'Identifier', 'identifier', 'STRN', 'Standard Technical Report Number'),
    ('StudyNumber', 'Identifier', 'identifier', 'Study number', 'Identification number for a computer data file'),
    ('Upc', 'Identifier', 'identifier', 'UPC', 'Universal Product Code'),
    ('Urn', 'Identifier', 'identifier', 'URN', 'Uniform Resource Name'),
    ('VideoRecordingNumber', 'Identifier', 'identifier', 'Video recording number', 'Number assigned by a publisher to a video recording'),
    ('AdminMetadata', NULL, 'admin_metadata', 'Administrative metadata', 'Metadata about the metadata, especially provenance information'),
    ('DescriptionConventions', NULL, 'description_conventions', 'Description conventions', 'Rules used for the descriptive content of the resource description'),
    ('GenerationProcess', NULL, 'generation_process', 'Generation process', 'Indication of the program or process used to generate the description by application of a particular transformation'),
    ('DescriptionAuthentication', NULL, 'description_authentication', 'Metadata authentication', 'Indication of specific types of reviews that have been carried out on the description information');

-- One table per top-level class.

CREATE TABLE "description_level" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER description_level_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "description_level"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER description_level_keep_on_truncate
    AFTER TRUNCATE ON "description_level"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "description_level" IS 'bf:DescriptionLevel. Designation of the descriptive content of the metadata';

CREATE TABLE "relationship" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER relationship_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "relationship"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER relationship_keep_on_truncate
    AFTER TRUNCATE ON "relationship"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "relationship" IS 'bf:Relationship. Type of relationship between resources';

CREATE TABLE "work" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER work_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "work"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER work_keep_on_truncate
    AFTER TRUNCATE ON "work"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "work" IS 'bf:Work. Resource reflecting a conceptual essence of a cataloging resource';

CREATE TABLE "instance" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER instance_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "instance"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER instance_keep_on_truncate
    AFTER TRUNCATE ON "instance"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "instance" IS 'bf:Instance. Resource reflecting an individual, material embodiment of a Work';

CREATE TABLE "item" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER item_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "item"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER item_keep_on_truncate
    AFTER TRUNCATE ON "item"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "item" IS 'bf:Item. Single example of an Instance';

CREATE TABLE "hub" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER hub_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "hub"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER hub_keep_on_truncate
    AFTER TRUNCATE ON "hub"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "hub" IS 'bf:Hub. An abstract resource that functions as a bridge between two Works';

CREATE TABLE "note" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER note_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "note"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER note_keep_on_truncate
    AFTER TRUNCATE ON "note"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "note" IS 'bf:Note. Information, usually in textual form, on attributes of a resource or some aspect of a resource';

CREATE TABLE "identifier" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER identifier_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "identifier"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER identifier_keep_on_truncate
    AFTER TRUNCATE ON "identifier"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "identifier" IS 'bf:Identifier. Token or name that is associated with a resource, such as a URI or an ISBN';

CREATE TABLE "unit" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER unit_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "unit"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER unit_keep_on_truncate
    AFTER TRUNCATE ON "unit"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "unit" IS 'bf:Unit. Units in which a value is expressed';

CREATE TABLE "role" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER role_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "role"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER role_keep_on_truncate
    AFTER TRUNCATE ON "role"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "role" IS 'bf:Role. Function played or provided by a contributor, e.g., author or illustrator';

CREATE TABLE "source" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER source_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "source"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER source_keep_on_truncate
    AFTER TRUNCATE ON "source"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "source" IS 'bf:Source. Resource from which value or label came or was derived';

CREATE TABLE "status" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER status_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "status"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER status_keep_on_truncate
    AFTER TRUNCATE ON "status"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "status" IS 'bf:Status. Designation of the validity or position of something, e.g., whether something is incorrect or available';

CREATE TABLE "relation" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER relation_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "relation"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER relation_keep_on_truncate
    AFTER TRUNCATE ON "relation"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "relation" IS 'bf:Relation. Associated resource and its relationship to the resource being described';

CREATE TABLE "agent" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER agent_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "agent"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER agent_keep_on_truncate
    AFTER TRUNCATE ON "agent"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "agent" IS 'bf:Agent. Entity having a role in a resource, such as a person or organization';

CREATE TABLE "topic" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER topic_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "topic"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER topic_keep_on_truncate
    AFTER TRUNCATE ON "topic"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "topic" IS 'bf:Topic. Concept or area of knowledge';

CREATE TABLE "temporal" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER temporal_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "temporal"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER temporal_keep_on_truncate
    AFTER TRUNCATE ON "temporal"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "temporal" IS 'bf:Temporal. Chronological period';

CREATE TABLE "place" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER place_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "place"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER place_keep_on_truncate
    AFTER TRUNCATE ON "place"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "place" IS 'bf:Place. Geographic location';

CREATE TABLE "event" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER event_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "event"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER event_keep_on_truncate
    AFTER TRUNCATE ON "event"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "event" IS 'bf:Event. Something that happens at a certain time and location, such as a performance, speech, or athletic event';

CREATE TABLE "contribution" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER contribution_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "contribution"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER contribution_keep_on_truncate
    AFTER TRUNCATE ON "contribution"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "contribution" IS 'bf:Contribution. Agent and role with respect to the resource being described';

CREATE TABLE "content" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER content_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "content"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER content_keep_on_truncate
    AFTER TRUNCATE ON "content"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "content" IS 'bf:Content. Categorization reflecting the fundamental form of communication in which the content is expressed and the human sense through which it is intended to be perceived';

CREATE TABLE "media" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER media_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "media"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER media_keep_on_truncate
    AFTER TRUNCATE ON "media"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "media" IS 'bf:Media. Categorization reflecting the general type of intermediation device required to view, play, run, etc., the content of a resource';

CREATE TABLE "carrier" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER carrier_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "carrier"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER carrier_keep_on_truncate
    AFTER TRUNCATE ON "carrier"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "carrier" IS 'bf:Carrier. Categorization reflecting the format of the storage medium and housing of a carrier';

CREATE TABLE "genre_form" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER genre_form_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "genre_form"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER genre_form_keep_on_truncate
    AFTER TRUNCATE ON "genre_form"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "genre_form" IS 'bf:GenreForm. Form category or genre to which a resource belongs';

CREATE TABLE "title" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER title_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "title"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER title_keep_on_truncate
    AFTER TRUNCATE ON "title"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "title" IS 'bf:Title. Title information relating to a resource: work title, preferred title, instance title, transcribed title, translated title, variant form of title, etc.';

CREATE TABLE "language" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER language_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "language"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER language_keep_on_truncate
    AFTER TRUNCATE ON "language"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "language" IS 'bf:Language. Language entity';

CREATE TABLE "music_medium" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER music_medium_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "music_medium"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER music_medium_keep_on_truncate
    AFTER TRUNCATE ON "music_medium"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "music_medium" IS 'bf:MusicMedium. Summary statement of the medium for a musical work';

CREATE TABLE "music_instrument" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER music_instrument_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "music_instrument"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER music_instrument_keep_on_truncate
    AFTER TRUNCATE ON "music_instrument"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "music_instrument" IS 'bf:MusicInstrument. Instrument for which a musical work is appropriate';

CREATE TABLE "ensemble" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER ensemble_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "ensemble"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER ensemble_keep_on_truncate
    AFTER TRUNCATE ON "ensemble"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "ensemble" IS 'bf:Ensemble. Composition of the ensemble, including the size of the ensemble and the medium of performance components';

CREATE TABLE "music_voice" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER music_voice_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "music_voice"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER music_voice_keep_on_truncate
    AFTER TRUNCATE ON "music_voice"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "music_voice" IS 'bf:MusicVoice. Voice for which a musical work is appropriate';

CREATE TABLE "geographic_coverage" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER geographic_coverage_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "geographic_coverage"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER geographic_coverage_keep_on_truncate
    AFTER TRUNCATE ON "geographic_coverage"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "geographic_coverage" IS 'bf:GeographicCoverage. Geographic coverage of the content of the resource';

CREATE TABLE "intended_audience" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER intended_audience_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "intended_audience"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER intended_audience_keep_on_truncate
    AFTER TRUNCATE ON "intended_audience"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "intended_audience" IS 'bf:IntendedAudience. Information that identifies the specific intended or target audience or intellectual level for which the content described is considered appropriate; also used to record interest and motivation levels and special learner characteristics';

CREATE TABLE "collection_arrangement" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER collection_arrangement_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "collection_arrangement"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER collection_arrangement_keep_on_truncate
    AFTER TRUNCATE ON "collection_arrangement"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "collection_arrangement" IS 'bf:CollectionArrangement. Information about the organization and arrangement of a collection of items';

CREATE TABLE "dissertation" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER dissertation_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "dissertation"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER dissertation_keep_on_truncate
    AFTER TRUNCATE ON "dissertation"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "dissertation" IS 'bf:Dissertation. Information about a work presented as part of the formal requirements for an academic degree';

CREATE TABLE "summary" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER summary_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "summary"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER summary_keep_on_truncate
    AFTER TRUNCATE ON "summary"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "summary" IS 'bf:Summary. Description of the content of a resource, such as an abstract, summary, etc.';

CREATE TABLE "capture" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER capture_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "capture"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER capture_keep_on_truncate
    AFTER TRUNCATE ON "capture"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "capture" IS 'bf:Capture. Information about place and date associated with the capture (i.e., recording, filming, etc.) of the content of a resource';

CREATE TABLE "notation" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER notation_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "notation"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER notation_keep_on_truncate
    AFTER TRUNCATE ON "notation"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "notation" IS 'bf:Notation. Information on the alphabet, script, or symbol system used to convey the content of the resource, including specialized scripts, typefaces, tactile notation, movement notation, and musical notation';

CREATE TABLE "content_accessibility" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER content_accessibility_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "content_accessibility"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER content_accessibility_keep_on_truncate
    AFTER TRUNCATE ON "content_accessibility"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "content_accessibility" IS 'bf:ContentAccessibility. Information that assists those with a sensory impairment for greater understanding of content, e.g., captions';

CREATE TABLE "illustration" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER illustration_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "illustration"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER illustration_keep_on_truncate
    AFTER TRUNCATE ON "illustration"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "illustration" IS 'bf:Illustration. Information about content intended to illustrate a resource';

CREATE TABLE "supplementary_content" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER supplementary_content_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "supplementary_content"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER supplementary_content_keep_on_truncate
    AFTER TRUNCATE ON "supplementary_content"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "supplementary_content" IS 'bf:SupplementaryContent. Index, bibliography, appendix, etc. intended to supplement the primary content of a resource';

CREATE TABLE "color_content" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER color_content_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "color_content"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER color_content_keep_on_truncate
    AFTER TRUNCATE ON "color_content"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "color_content" IS 'bf:ColorContent. Color characteristics of a resource, e.g., black and white, multicolored, etc.';

CREATE TABLE "sound_content" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER sound_content_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "sound_content"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER sound_content_keep_on_truncate
    AFTER TRUNCATE ON "sound_content"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "sound_content" IS 'bf:SoundContent. Indication of whether the production of sound is an integral part of the resource';

CREATE TABLE "aspect_ratio" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER aspect_ratio_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "aspect_ratio"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER aspect_ratio_keep_on_truncate
    AFTER TRUNCATE ON "aspect_ratio"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "aspect_ratio" IS 'bf:AspectRatio. Proportional relationship between an image''s width and its height';

CREATE TABLE "music_format" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER music_format_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "music_format"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER music_format_keep_on_truncate
    AFTER TRUNCATE ON "music_format"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "music_format" IS 'bf:MusicFormat. Layout for content of a resource that is presented in the form of musical notation';

CREATE TABLE "scale" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER scale_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "scale"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER scale_keep_on_truncate
    AFTER TRUNCATE ON "scale"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "scale" IS 'bf:Scale. Ratio of the dimensions of a form contained or embodied in a resource to the dimensions of the entity it represents, e.g., for images or cartographic resources';

CREATE TABLE "cartographic" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER cartographic_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "cartographic"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER cartographic_keep_on_truncate
    AFTER TRUNCATE ON "cartographic"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "cartographic" IS 'bf:Cartographic. Content that represents the whole or part of the earth, any celestial body, or imaginary place at any scale';

CREATE TABLE "projection" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER projection_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "projection"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER projection_keep_on_truncate
    AFTER TRUNCATE ON "projection"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "projection" IS 'bf:Projection. Method or system used to represent the surface of the earth or of a celestial sphere on a plane';

CREATE TABLE "classification" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER classification_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "classification"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER classification_keep_on_truncate
    AFTER TRUNCATE ON "classification"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "classification" IS 'bf:Classification. System of coding and organizing materials according to their subject';

CREATE TABLE "dramatic_role" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER dramatic_role_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "dramatic_role"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER dramatic_role_keep_on_truncate
    AFTER TRUNCATE ON "dramatic_role"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "dramatic_role" IS 'bf:DramaticRole. The dramatic role performed by a contributing agent';

CREATE TABLE "ensemble_size" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER ensemble_size_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "ensemble_size"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER ensemble_size_keep_on_truncate
    AFTER TRUNCATE ON "ensemble_size"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "ensemble_size" IS 'bf:EnsembleSize. A designation of the size of the individual musical ensemble';

CREATE TABLE "key_mode" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER key_mode_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "key_mode"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER key_mode_keep_on_truncate
    AFTER TRUNCATE ON "key_mode"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "key_mode" IS 'bf:KeyMode. Key and mode, or key only if no mode is present, of a music work';

CREATE TABLE "medium_component" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER medium_component_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "medium_component"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER medium_component_keep_on_truncate
    AFTER TRUNCATE ON "medium_component"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "medium_component" IS 'bf:MediumComponent. An individual component of a medium of performance, gathering together the medium of performance, medium count, number of hands, and component qualifier';

CREATE TABLE "medium_component_qualifier" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER medium_component_qualifier_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "medium_component_qualifier"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER medium_component_qualifier_keep_on_truncate
    AFTER TRUNCATE ON "medium_component_qualifier"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "medium_component_qualifier" IS 'bf:MediumComponentQualifier. Relates a medium component to a qualifier (solo, optional, etc.) that affects the medium component';

CREATE TABLE "medium_of_performance" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER medium_of_performance_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "medium_of_performance"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER medium_of_performance_keep_on_truncate
    AFTER TRUNCATE ON "medium_of_performance"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "medium_of_performance" IS 'bf:MediumOfPerformance. An individual instrument, voice, ensemble, or instrumental group';

CREATE TABLE "mode" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER mode_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "mode"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER mode_keep_on_truncate
    AFTER TRUNCATE ON "mode"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "mode" IS 'bf:Mode. Mode (not associated with a key) of a musical work';

CREATE TABLE "tempo" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER tempo_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "tempo"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER tempo_keep_on_truncate
    AFTER TRUNCATE ON "tempo"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "tempo" IS 'bf:Tempo. The speed of pace of a music work, whether declared in a score or performed';

CREATE TABLE "frequency" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER frequency_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "frequency"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER frequency_keep_on_truncate
    AFTER TRUNCATE ON "frequency"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "frequency" IS 'bf:Frequency. Information about intervals at which the parts of a serially produced resource or the updates to an integrating resource are issued';

CREATE TABLE "pub_frequency" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER pub_frequency_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "pub_frequency"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER pub_frequency_keep_on_truncate
    AFTER TRUNCATE ON "pub_frequency"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "pub_frequency" IS 'bf:PubFrequency. Information about the publication frequency of a resource';

CREATE TABLE "issuance" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER issuance_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "issuance"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER issuance_keep_on_truncate
    AFTER TRUNCATE ON "issuance"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "issuance" IS 'bf:Issuance. Information about whether a resource is issued in one or more parts, the way it is updated, and its intended termination';

CREATE TABLE "provision_activity" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER provision_activity_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "provision_activity"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER provision_activity_keep_on_truncate
    AFTER TRUNCATE ON "provision_activity"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "provision_activity" IS 'bf:ProvisionActivity. Information about the agent or place relating to the publication, printing, distribution, issue, release, or production of a resource';

CREATE TABLE "acquisition_source" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER acquisition_source_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "acquisition_source"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER acquisition_source_keep_on_truncate
    AFTER TRUNCATE ON "acquisition_source"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "acquisition_source" IS 'bf:AcquisitionSource. Information about an organization, person, etc., from which a resource may be obtained';

CREATE TABLE "copyright_registration" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER copyright_registration_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "copyright_registration"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER copyright_registration_keep_on_truncate
    AFTER TRUNCATE ON "copyright_registration"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "copyright_registration" IS 'bf:CopyrightRegistration. Copyright or Legal Deposit registration information';

CREATE TABLE "cover_art" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER cover_art_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "cover_art"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER cover_art_keep_on_truncate
    AFTER TRUNCATE ON "cover_art"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "cover_art" IS 'bf:CoverArt. Cover illustration of a resource';

CREATE TABLE "review" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER review_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "review"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER review_keep_on_truncate
    AFTER TRUNCATE ON "review"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "review" IS 'bf:Review. Review of a resource';

CREATE TABLE "table_of_contents" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER table_of_contents_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "table_of_contents"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER table_of_contents_keep_on_truncate
    AFTER TRUNCATE ON "table_of_contents"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "table_of_contents" IS 'bf:TableOfContents. Table of contents of a resource';

CREATE TABLE "relief" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER relief_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "relief"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER relief_keep_on_truncate
    AFTER TRUNCATE ON "relief"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "relief" IS 'bf:Relief. Relief term specified on a cartographic resource';

CREATE TABLE "extent" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER extent_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "extent"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER extent_keep_on_truncate
    AFTER TRUNCATE ON "extent"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "extent" IS 'bf:Extent. Number and type of units and/or subunits making up a resource';

CREATE TABLE "material" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER material_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "material"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER material_keep_on_truncate
    AFTER TRUNCATE ON "material"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "material" IS 'bf:Material. Substance or composition of the resource';

CREATE TABLE "emulsion" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER emulsion_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "emulsion"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER emulsion_keep_on_truncate
    AFTER TRUNCATE ON "emulsion"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "emulsion" IS 'bf:Emulsion. Suspension of light-sensitive chemicals used as a coating on a microfilm or microfiche, e.g., silver halide';

CREATE TABLE "mount" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER mount_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "mount"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER mount_keep_on_truncate
    AFTER TRUNCATE ON "mount"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "mount" IS 'bf:Mount. Physical material or object used for the support or backing to which the base material of a resource has been attached';

CREATE TABLE "production_method" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER production_method_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "production_method"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER production_method_keep_on_truncate
    AFTER TRUNCATE ON "production_method"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "production_method" IS 'bf:ProductionMethod. Process used to produce a resource';

CREATE TABLE "generation" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER generation_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "generation"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER generation_keep_on_truncate
    AFTER TRUNCATE ON "generation"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "generation" IS 'bf:Generation. Relationship between an original carrier and the carrier of a reproduction made from the original';

CREATE TABLE "layout" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER layout_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "layout"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER layout_keep_on_truncate
    AFTER TRUNCATE ON "layout"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "layout" IS 'bf:Layout. Arrangement of text, images, tactile notation, etc., in a resource';

CREATE TABLE "book_format" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER book_format_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "book_format"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER book_format_keep_on_truncate
    AFTER TRUNCATE ON "book_format"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "book_format" IS 'bf:BookFormat. Result of folding a printed sheet to form a gathering of leaves';

CREATE TABLE "font_size" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER font_size_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "font_size"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER font_size_keep_on_truncate
    AFTER TRUNCATE ON "font_size"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "font_size" IS 'bf:FontSize. Size of the type used to represent the characters and symbols in a resource';

CREATE TABLE "polarity" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER polarity_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "polarity"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER polarity_keep_on_truncate
    AFTER TRUNCATE ON "polarity"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "polarity" IS 'bf:Polarity. Relationship of the colors and tones in an image to the colors and tones of the object reproduced';

CREATE TABLE "reduction_ratio" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER reduction_ratio_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "reduction_ratio"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER reduction_ratio_keep_on_truncate
    AFTER TRUNCATE ON "reduction_ratio"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "reduction_ratio" IS 'bf:ReductionRatio. Size of a micro-image in relation to the original from which it was produced';

CREATE TABLE "binding" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER binding_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "binding"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER binding_keep_on_truncate
    AFTER TRUNCATE ON "binding"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "binding" IS 'bf:Binding. Information about methods used to bind a published or unpublished resource, or other binding information';

CREATE TABLE "sound_characteristic" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER sound_characteristic_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "sound_characteristic"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER sound_characteristic_keep_on_truncate
    AFTER TRUNCATE ON "sound_characteristic"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "sound_characteristic" IS 'bf:SoundCharacteristic. Technical specification relating to the encoding of sound in a resource';

CREATE TABLE "projection_characteristic" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER projection_characteristic_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "projection_characteristic"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER projection_characteristic_keep_on_truncate
    AFTER TRUNCATE ON "projection_characteristic"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "projection_characteristic" IS 'bf:ProjectionCharacteristic. Technical specification relating to the projection of a motion picture film';

CREATE TABLE "video_characteristic" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER video_characteristic_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "video_characteristic"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER video_characteristic_keep_on_truncate
    AFTER TRUNCATE ON "video_characteristic"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "video_characteristic" IS 'bf:VideoCharacteristic. Technical specification relating to the encoding of video images in a resource';

CREATE TABLE "digital_characteristic" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER digital_characteristic_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "digital_characteristic"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER digital_characteristic_keep_on_truncate
    AFTER TRUNCATE ON "digital_characteristic"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "digital_characteristic" IS 'bf:DigitalCharacteristic. Technical specification relating to the digital encoding of text, image, audio, video, and other types of data in a resource';

CREATE TABLE "system_requirement" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER system_requirement_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "system_requirement"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER system_requirement_keep_on_truncate
    AFTER TRUNCATE ON "system_requirement"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "system_requirement" IS 'bf:SystemRequirement. Equipment or system requirements beyond what is normal and obvious for the type of carrier or type of file, such as make and model of equipment or hardware, operating system, amount of memory, programming language, other necessary software, any plug-ins or peripherals required to play, view, or run the resource';

CREATE TABLE "enumeration_and_chronology" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER enumeration_and_chronology_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "enumeration_and_chronology"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER enumeration_and_chronology_keep_on_truncate
    AFTER TRUNCATE ON "enumeration_and_chronology"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "enumeration_and_chronology" IS 'bf:EnumerationAndChronology. Numbering or other enumeration and dates associated with issues or items held';

CREATE TABLE "sublocation" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER sublocation_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "sublocation"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER sublocation_keep_on_truncate
    AFTER TRUNCATE ON "sublocation"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "sublocation" IS 'bf:Sublocation. Specific place within the holding entity where the item is located or made available';

CREATE TABLE "usage_and_access_policy" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER usage_and_access_policy_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "usage_and_access_policy"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER usage_and_access_policy_keep_on_truncate
    AFTER TRUNCATE ON "usage_and_access_policy"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "usage_and_access_policy" IS 'bf:UsageAndAccessPolicy. General statement of allowances and restrictions on access to a resource, including retention, reproduction, access, and lending';

CREATE TABLE "immediate_acquisition" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER immediate_acquisition_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "immediate_acquisition"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER immediate_acquisition_keep_on_truncate
    AFTER TRUNCATE ON "immediate_acquisition"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "immediate_acquisition" IS 'bf:ImmediateAcquisition. Information about the circumstances, e.g., source, date, method, under which the resource was directly acquired';

CREATE TABLE "admin_metadata" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER admin_metadata_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "admin_metadata"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER admin_metadata_keep_on_truncate
    AFTER TRUNCATE ON "admin_metadata"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "admin_metadata" IS 'bf:AdminMetadata. Metadata about the metadata, especially provenance information';

CREATE TABLE "description_conventions" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER description_conventions_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "description_conventions"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER description_conventions_keep_on_truncate
    AFTER TRUNCATE ON "description_conventions"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "description_conventions" IS 'bf:DescriptionConventions. Rules used for the descriptive content of the resource description';

CREATE TABLE "generation_process" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER generation_process_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "generation_process"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER generation_process_keep_on_truncate
    AFTER TRUNCATE ON "generation_process"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "generation_process" IS 'bf:GenerationProcess. Indication of the program or process used to generate the description by application of a particular transformation';

CREATE TABLE "description_authentication" (
    id bigint PRIMARY KEY REFERENCES resource (id) ON DELETE CASCADE
);
CREATE TRIGGER description_authentication_keep_while_class_is_stated
    BEFORE DELETE OR UPDATE OF id ON "description_authentication"
    FOR EACH ROW EXECUTE FUNCTION keep_while_class_is_stated();
CREATE TRIGGER description_authentication_keep_on_truncate
    AFTER TRUNCATE ON "description_authentication"
    FOR EACH STATEMENT EXECUTE FUNCTION keep_stated_classes_on_truncate();
COMMENT ON TABLE "description_authentication" IS 'bf:DescriptionAuthentication. Indication of specific types of reviews that have been carried out on the description information';

-- One table per object property outside the relatedTo hierarchy, then one for each
-- property in it that has a domain or range, which also serves its inverse.

CREATE TABLE "admin_metadata_description_level" (
    subject_id bigint NOT NULL REFERENCES "admin_metadata" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "description_level" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX admin_metadata_description_level_object_id_idx ON "admin_metadata_description_level" (object_id);
COMMENT ON TABLE "admin_metadata_description_level" IS 'bf:descriptionLevel. Designation of the descriptive content of the metadata';

CREATE TABLE "resource_identified_by" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "identifier" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_identified_by_object_id_idx ON "resource_identified_by" (object_id);
COMMENT ON TABLE "resource_identified_by" IS 'bf:identifiedBy. Character string associated with a resource that serves to differentiate that resource from other resources, i.e., that uniquely identifies an entity.';

CREATE TABLE "resource_admin_metadata" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "admin_metadata" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_admin_metadata_object_id_idx ON "resource_admin_metadata" (object_id);
COMMENT ON TABLE "resource_admin_metadata" IS 'bf:adminMetadata. Metadata about the metadata, especially provenance information.';

CREATE TABLE "resource_place" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_place_object_id_idx ON "resource_place" (object_id);
COMMENT ON TABLE "resource_place" IS 'bf:place. Geographic location or place entity associated with a resource or element of description, such as the place associated with the publication, printing, distribution, issue, release or production of a resource, place of an event.';

CREATE TABLE "resource_agent" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_agent_object_id_idx ON "resource_agent" (object_id);
COMMENT ON TABLE "resource_agent" IS 'bf:agent. Entity associated with a resource or element of description, such as the name of the entity responsible for the content or of the publication, printing, distribution, issue, release or production of a resource.';

CREATE TABLE "resource_unit" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "unit" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_unit_object_id_idx ON "resource_unit" (object_id);
COMMENT ON TABLE "resource_unit" IS 'bf:unit. Units in which a value is expressed, such as the physical or logical constituent of a resource (e.g., a volume, audiocassette, film reel, a map, a digital file).';

CREATE TABLE "resource_assigner" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "agent" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_assigner_object_id_idx ON "resource_assigner" (object_id);
COMMENT ON TABLE "resource_assigner" IS 'bf:assigner. Entity that assigned the metadata, such as the entity that assigned a classification number, entity that assigned a name, entity that assigned an identifier.';

CREATE TABLE "resource_source" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "source" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_source_object_id_idx ON "resource_source" (object_id);
COMMENT ON TABLE "resource_source" IS 'bf:source. Resource from which value or label came or was derived, such as the formal source/scheme from which a classification number is taken or derived, list from which an agent name is taken or derived, source within which an identifier is unique.';

CREATE TABLE "resource_note" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "note" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_note_object_id_idx ON "resource_note" (object_id);
COMMENT ON TABLE "resource_note" IS 'bf:note. General textual information relating to a resource, such as Information about a specific copy of a resource or information about a particular attribute of a resource.';

CREATE TABLE "resource_status" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "status" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_status_object_id_idx ON "resource_status" (object_id);
COMMENT ON TABLE "resource_status" IS 'bf:status. Designation of the validity or position of something, such as indication that the classification number is canceled or invalid, circulation availability of an item, indication of whether the identifier is canceled or invalid.';

CREATE TABLE "resource_language" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_language_object_id_idx ON "resource_language" (object_id);
COMMENT ON TABLE "resource_language" IS 'bf:language. Language associated with a resource or its parts.';

CREATE TABLE "work_content" (
    subject_id bigint NOT NULL REFERENCES "work" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX work_content_object_id_idx ON "work_content" (object_id);
COMMENT ON TABLE "work_content" IS 'bf:content. Categorization reflecting the fundamental form of communication in which the content is expressed and the human sense through which it is intended to be perceived.';

CREATE TABLE "resource_media" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_media_object_id_idx ON "resource_media" (object_id);
COMMENT ON TABLE "resource_media" IS 'bf:media. Categorization reflecting the general type of intermediation device required to view, play, run, etc., the content of a resource.';

CREATE TABLE "instance_carrier" (
    subject_id bigint NOT NULL REFERENCES "instance" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX instance_carrier_object_id_idx ON "instance_carrier" (object_id);
COMMENT ON TABLE "instance_carrier" IS 'bf:carrier. Categorization reflecting the format of the storage medium and housing of a carrier.';

CREATE TABLE "resource_genre_form" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_genre_form_object_id_idx ON "resource_genre_form" (object_id);
COMMENT ON TABLE "resource_genre_form" IS 'bf:genreForm. Form category or genre to which a resource belongs';

CREATE TABLE "resource_title" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "title" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_title_object_id_idx ON "resource_title" (object_id);
COMMENT ON TABLE "resource_title" IS 'bf:title. Name given to a resource.';

CREATE TABLE "resource_origin_place" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_origin_place_object_id_idx ON "resource_origin_place" (object_id);
COMMENT ON TABLE "resource_origin_place" IS 'bf:originPlace. Place from which the creation of the resource originated.';

CREATE TABLE "work_music_medium" (
    subject_id bigint NOT NULL REFERENCES "work" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "music_medium" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX work_music_medium_object_id_idx ON "work_music_medium" (object_id);
COMMENT ON TABLE "work_music_medium" IS 'bf:musicMedium. Instrumental, vocal, and/or other medium of performance for which a musical resource was originally conceived, written or performed.';

CREATE TABLE "work_instrument" (
    subject_id bigint NOT NULL REFERENCES "work" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "music_instrument" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX work_instrument_object_id_idx ON "work_instrument" (object_id);
COMMENT ON TABLE "work_instrument" IS 'bf:instrument. Instrument for which a musical Work is appropriate.';

CREATE TABLE "work_ensemble" (
    subject_id bigint NOT NULL REFERENCES "work" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "ensemble" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX work_ensemble_object_id_idx ON "work_ensemble" (object_id);
COMMENT ON TABLE "work_ensemble" IS 'bf:ensemble. Composition of the ensemble applicable to the Work.';

CREATE TABLE "work_voice" (
    subject_id bigint NOT NULL REFERENCES "work" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "music_voice" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX work_voice_object_id_idx ON "work_voice" (object_id);
COMMENT ON TABLE "work_voice" IS 'bf:voice. Voice for which a musical work is appropriate, such as soprano, tenor, mixed.';

CREATE TABLE "resource_geographic_coverage" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_geographic_coverage_object_id_idx ON "resource_geographic_coverage" (object_id);
COMMENT ON TABLE "resource_geographic_coverage" IS 'bf:geographicCoverage. Geographic coverage of the content of the resource.';

CREATE TABLE "resource_intended_audience" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_intended_audience_object_id_idx ON "resource_intended_audience" (object_id);
COMMENT ON TABLE "resource_intended_audience" IS 'bf:intendedAudience. Information that identifies the specific audience or intellectual level for which the content of the resource is considered appropriate.';

CREATE TABLE "resource_collection_arrangement" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "collection_arrangement" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_collection_arrangement_object_id_idx ON "resource_collection_arrangement" (object_id);
COMMENT ON TABLE "resource_collection_arrangement" IS 'bf:collectionArrangement. Information about the organization and arrangement of a collection of resources.';

CREATE TABLE "resource_dissertation" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "dissertation" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_dissertation_object_id_idx ON "resource_dissertation" (object_id);
COMMENT ON TABLE "resource_dissertation" IS 'bf:dissertation. Work presented as part of the formal requirements for an academic degree.';

CREATE TABLE "dissertation_granting_institution" (
    subject_id bigint NOT NULL REFERENCES "dissertation" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX dissertation_granting_institution_object_id_idx ON "dissertation_granting_institution" (object_id);
COMMENT ON TABLE "dissertation_granting_institution" IS 'bf:grantingInstitution. Name of degree granting institution.';

CREATE TABLE "resource_summary" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "summary" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_summary_object_id_idx ON "resource_summary" (object_id);
COMMENT ON TABLE "resource_summary" IS 'bf:summary. Summary or abstract of the resource described.';

CREATE TABLE "resource_capture" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "capture" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_capture_object_id_idx ON "resource_capture" (object_id);
COMMENT ON TABLE "resource_capture" IS 'bf:capture. Information about place and date associated with the capture (e.g., recording, filming) of the content of a resource.';

CREATE TABLE "resource_notation" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "notation" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_notation_object_id_idx ON "resource_notation" (object_id);
COMMENT ON TABLE "resource_notation" IS 'bf:notation. Alphabet, script, or symbol system used to convey the content of the resource, including specialized scripts, typefaces, tactile notation, movement notation, and musical notation.';

CREATE TABLE "resource_content_accessibility" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "content_accessibility" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_content_accessibility_object_id_idx ON "resource_content_accessibility" (object_id);
COMMENT ON TABLE "resource_content_accessibility" IS 'bf:contentAccessibility. Information that assists those with a sensory impairment for greater understanding of content, e.g., captions.';

CREATE TABLE "resource_illustrative_content" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "illustration" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_illustrative_content_object_id_idx ON "resource_illustrative_content" (object_id);
COMMENT ON TABLE "resource_illustrative_content" IS 'bf:illustrativeContent. Information about content intended to illustrate a resource.';

CREATE TABLE "resource_supplementary_content" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "supplementary_content" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_supplementary_content_object_id_idx ON "resource_supplementary_content" (object_id);
COMMENT ON TABLE "resource_supplementary_content" IS 'bf:supplementaryContent. Material such as an index, bibliography, appendix intended to supplement the primary content of a resource.';

CREATE TABLE "resource_color_content" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "color_content" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_color_content_object_id_idx ON "resource_color_content" (object_id);
COMMENT ON TABLE "resource_color_content" IS 'bf:colorContent. Color characteristics, e.g., black and white, multicolored.';

CREATE TABLE "resource_sound_content" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "sound_content" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_sound_content_object_id_idx ON "resource_sound_content" (object_id);
COMMENT ON TABLE "resource_sound_content" IS 'bf:soundContent. Indication of whether the production of sound is an integral part of the resource.';

CREATE TABLE "resource_aspect_ratio" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "aspect_ratio" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_aspect_ratio_object_id_idx ON "resource_aspect_ratio" (object_id);
COMMENT ON TABLE "resource_aspect_ratio" IS 'bf:aspectRatio. Proportional relationship between an image''s width and its height.';

CREATE TABLE "resource_music_format" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "music_format" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_music_format_object_id_idx ON "resource_music_format" (object_id);
COMMENT ON TABLE "resource_music_format" IS 'bf:musicFormat. Layout for content of a resource that is presented in the form of musical notation, such as full score, condensed score, vocal score, etc.';

CREATE TABLE "resource_scale" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "scale" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_scale_object_id_idx ON "resource_scale" (object_id);
COMMENT ON TABLE "resource_scale" IS 'bf:scale. Ratio of the dimensions of a form contained or embodied in a resource to the dimensions of the entity it represents, e.g., for images or cartographic resources.';

CREATE TABLE "resource_cartographic_attributes" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "cartographic" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_cartographic_attributes_object_id_idx ON "resource_cartographic_attributes" (object_id);
COMMENT ON TABLE "resource_cartographic_attributes" IS 'bf:cartographicAttributes. Cartographic data that identifies characteristics of the resource, such as coordinates, projection, etc.';

CREATE TABLE "cartographic_projection" (
    subject_id bigint NOT NULL REFERENCES "cartographic" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "projection" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX cartographic_projection_object_id_idx ON "cartographic_projection" (object_id);
COMMENT ON TABLE "cartographic_projection" IS 'bf:projection. Method or system used to represent the surface of the earth or of a celestial sphere on a plane.';

CREATE TABLE "work_ensemble_size" (
    subject_id bigint NOT NULL REFERENCES "work" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "ensemble_size" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX work_ensemble_size_object_id_idx ON "work_ensemble_size" (object_id);
COMMENT ON TABLE "work_ensemble_size" IS 'bf:ensembleSize. Relates a work to the musical ensemble size';

CREATE TABLE "resource_key_mode" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "key_mode" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_key_mode_object_id_idx ON "resource_key_mode" (object_id);
COMMENT ON TABLE "resource_key_mode" IS 'bf:keyMode. Relates a work to a musical key and mode';

CREATE TABLE "work_medium_component" (
    subject_id bigint NOT NULL REFERENCES "work" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "medium_component" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX work_medium_component_object_id_idx ON "work_medium_component" (object_id);
COMMENT ON TABLE "work_medium_component" IS 'bf:mediumComponent. Relates a work to a medium component';

CREATE TABLE "medium_component_medium_component_qualifier" (
    subject_id bigint NOT NULL REFERENCES "medium_component" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "medium_component_qualifier" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX medium_component_medium_component_qualifier_object_id_idx ON "medium_component_medium_component_qualifier" (object_id);
COMMENT ON TABLE "medium_component_medium_component_qualifier" IS 'bf:mediumComponentQualifier. Relates a medium component to a qualifier that affects the medium of component';

CREATE TABLE "resource_medium_of_performance" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "medium_of_performance" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_medium_of_performance_object_id_idx ON "resource_medium_of_performance" (object_id);
COMMENT ON TABLE "resource_medium_of_performance" IS 'bf:mediumOfPerformance. Relates a work to a musical medium of performance';

CREATE TABLE "resource_mode" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "mode" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_mode_object_id_idx ON "resource_mode" (object_id);
COMMENT ON TABLE "resource_mode" IS 'bf:mode. Relates a work to a music mode';

CREATE TABLE "resource_tempo" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "tempo" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_tempo_object_id_idx ON "resource_tempo" (object_id);
COMMENT ON TABLE "resource_tempo" IS 'bf:tempo. Relates a work to a music tempo';

CREATE TABLE "work_uses_medium_of_performance" (
    subject_id bigint NOT NULL REFERENCES "work" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "medium_of_performance" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX work_uses_medium_of_performance_object_id_idx ON "work_uses_medium_of_performance" (object_id);
COMMENT ON TABLE "work_uses_medium_of_performance" IS 'bf:usesMediumOfPerformance. The medium of performance used by a contributing agent';

CREATE TABLE "resource_subject" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_subject_object_id_idx ON "resource_subject" (object_id);
COMMENT ON TABLE "resource_subject" IS 'bf:subject. Subject term(s) describing a resource.';

CREATE TABLE "resource_classification" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "classification" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_classification_object_id_idx ON "resource_classification" (object_id);
COMMENT ON TABLE "resource_classification" IS 'bf:classification. Classification number in any scheme.';

CREATE TABLE "resource_pub_frequency" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "pub_frequency" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_pub_frequency_object_id_idx ON "resource_pub_frequency" (object_id);
COMMENT ON TABLE "resource_pub_frequency" IS 'bf:pubFrequency. Relates a resource to a publication frequency resource to capture such details as first issue, last issue, status, etc.';

CREATE TABLE "resource_frequency" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "frequency" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_frequency_object_id_idx ON "resource_frequency" (object_id);
COMMENT ON TABLE "resource_frequency" IS 'bf:frequency. Intervals at which the parts of a serially produced resource or the updates to an integrating resource are issued.';

CREATE TABLE "resource_issuance" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "issuance" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_issuance_object_id_idx ON "resource_issuance" (object_id);
COMMENT ON TABLE "resource_issuance" IS 'bf:issuance. Categorization reflecting whether a resource is issued in one or more parts, the way it is updated, and its intended termination.';

CREATE TABLE "instance_provision_activity" (
    subject_id bigint NOT NULL REFERENCES "instance" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "provision_activity" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX instance_provision_activity_object_id_idx ON "instance_provision_activity" (object_id);
COMMENT ON TABLE "instance_provision_activity" IS 'bf:provisionActivity. Place, name, and/or date information relating to the publication, printing, distribution, issue, release, production, etc. of a resource.';

CREATE TABLE "resource_acquisition_source" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_acquisition_source_object_id_idx ON "resource_acquisition_source" (object_id);
COMMENT ON TABLE "resource_acquisition_source" IS 'bf:acquisitionSource. Information about an organization, person, etc., from which a resource may be obtained.';

CREATE TABLE "resource_copyright_registration" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "copyright_registration" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_copyright_registration_object_id_idx ON "resource_copyright_registration" (object_id);
COMMENT ON TABLE "resource_copyright_registration" IS 'bf:copyrightRegistration. Copyright and Legal Deposit registration information';

CREATE TABLE "resource_cover_art" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "cover_art" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_cover_art_object_id_idx ON "resource_cover_art" (object_id);
COMMENT ON TABLE "resource_cover_art" IS 'bf:coverArt. Cover art image of a resource.';

CREATE TABLE "resource_review" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "review" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_review_object_id_idx ON "resource_review" (object_id);
COMMENT ON TABLE "resource_review" IS 'bf:review. Review of a resource.';

CREATE TABLE "resource_table_of_contents" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "table_of_contents" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_table_of_contents_object_id_idx ON "resource_table_of_contents" (object_id);
COMMENT ON TABLE "resource_table_of_contents" IS 'bf:tableOfContents. Table of contents of the described resource.';

CREATE TABLE "instance_relief" (
    subject_id bigint NOT NULL REFERENCES "instance" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "relief" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX instance_relief_object_id_idx ON "instance_relief" (object_id);
COMMENT ON TABLE "instance_relief" IS 'bf:relief. Relief term specified on a cartographic resource';

CREATE TABLE "resource_extent" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "extent" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_extent_object_id_idx ON "resource_extent" (object_id);
COMMENT ON TABLE "resource_extent" IS 'bf:extent. Number and type of units and/or subunits making up a resource.';

CREATE TABLE "resource_material" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_material_object_id_idx ON "resource_material" (object_id);
COMMENT ON TABLE "resource_material" IS 'bf:material. Resource uses, is composed of, integrates, etc. the related material.';

CREATE TABLE "resource_base_material" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_base_material_object_id_idx ON "resource_base_material" (object_id);
COMMENT ON TABLE "resource_base_material" IS 'bf:baseMaterial. Underlying physical material of a resource.';

CREATE TABLE "resource_applied_material" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_applied_material_object_id_idx ON "resource_applied_material" (object_id);
COMMENT ON TABLE "resource_applied_material" IS 'bf:appliedMaterial. Physical or chemical substance applied to a base material of a resource.';

CREATE TABLE "instance_emulsion" (
    subject_id bigint NOT NULL REFERENCES "instance" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "emulsion" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX instance_emulsion_object_id_idx ON "instance_emulsion" (object_id);
COMMENT ON TABLE "instance_emulsion" IS 'bf:emulsion. Suspension of light-sensitive chemicals used as a coating on a microfilm or microfiche, e.g., silver halide.';

CREATE TABLE "instance_mount" (
    subject_id bigint NOT NULL REFERENCES "instance" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX instance_mount_object_id_idx ON "instance_mount" (object_id);
COMMENT ON TABLE "instance_mount" IS 'bf:mount. Physical material or object used for the support or backing to which the base material of a resource has been attached.';

CREATE TABLE "instance_production_method" (
    subject_id bigint NOT NULL REFERENCES "instance" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "production_method" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX instance_production_method_object_id_idx ON "instance_production_method" (object_id);
COMMENT ON TABLE "instance_production_method" IS 'bf:productionMethod. Process used to produce a resource.';

CREATE TABLE "instance_generation" (
    subject_id bigint NOT NULL REFERENCES "instance" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "generation" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX instance_generation_object_id_idx ON "instance_generation" (object_id);
COMMENT ON TABLE "instance_generation" IS 'bf:generation. Relationship between an original carrier and the carrier of a reproduction made from the original.';

CREATE TABLE "instance_layout" (
    subject_id bigint NOT NULL REFERENCES "instance" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "layout" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX instance_layout_object_id_idx ON "instance_layout" (object_id);
COMMENT ON TABLE "instance_layout" IS 'bf:layout. Arrangement of text, images, tactile notation, etc., in a resource.';

CREATE TABLE "instance_book_format" (
    subject_id bigint NOT NULL REFERENCES "instance" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "book_format" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX instance_book_format_object_id_idx ON "instance_book_format" (object_id);
COMMENT ON TABLE "instance_book_format" IS 'bf:bookFormat. Result of folding a printed sheet to form a gathering of leaves.';

CREATE TABLE "instance_font_size" (
    subject_id bigint NOT NULL REFERENCES "instance" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "font_size" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX instance_font_size_object_id_idx ON "instance_font_size" (object_id);
COMMENT ON TABLE "instance_font_size" IS 'bf:fontSize. Size of the type used to represent the characters and symbols in a resource.';

CREATE TABLE "instance_polarity" (
    subject_id bigint NOT NULL REFERENCES "instance" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "polarity" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX instance_polarity_object_id_idx ON "instance_polarity" (object_id);
COMMENT ON TABLE "instance_polarity" IS 'bf:polarity. Relationship of the colors and tones in an image to the colors and tones of the object reproduced.';

CREATE TABLE "instance_reduction_ratio" (
    subject_id bigint NOT NULL REFERENCES "instance" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "reduction_ratio" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX instance_reduction_ratio_object_id_idx ON "instance_reduction_ratio" (object_id);
COMMENT ON TABLE "instance_reduction_ratio" IS 'bf:reductionRatio. Size of a micro-image in relation to the original from which it was produced.';

CREATE TABLE "instance_sound_characteristic" (
    subject_id bigint NOT NULL REFERENCES "instance" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "sound_characteristic" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX instance_sound_characteristic_object_id_idx ON "instance_sound_characteristic" (object_id);
COMMENT ON TABLE "instance_sound_characteristic" IS 'bf:soundCharacteristic. Technical specification relating to the encoding of sound in a resource.';

CREATE TABLE "instance_projection_characteristic" (
    subject_id bigint NOT NULL REFERENCES "instance" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "projection_characteristic" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX instance_projection_characteristic_object_id_idx ON "instance_projection_characteristic" (object_id);
COMMENT ON TABLE "instance_projection_characteristic" IS 'bf:projectionCharacteristic. Technical specification relating to the projection of a motion picture film.';

CREATE TABLE "instance_video_characteristic" (
    subject_id bigint NOT NULL REFERENCES "instance" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "video_characteristic" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX instance_video_characteristic_object_id_idx ON "instance_video_characteristic" (object_id);
COMMENT ON TABLE "instance_video_characteristic" IS 'bf:videoCharacteristic. Technical specification relating to the encoding of video images in a resource';

CREATE TABLE "instance_digital_characteristic" (
    subject_id bigint NOT NULL REFERENCES "instance" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "digital_characteristic" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX instance_digital_characteristic_object_id_idx ON "instance_digital_characteristic" (object_id);
COMMENT ON TABLE "instance_digital_characteristic" IS 'bf:digitalCharacteristic. Technical specification relating to the digital encoding of text, image, audio, video, and other types of data in a resource.';

CREATE TABLE "instance_system_requirement" (
    subject_id bigint NOT NULL REFERENCES "instance" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "system_requirement" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX instance_system_requirement_object_id_idx ON "instance_system_requirement" (object_id);
COMMENT ON TABLE "instance_system_requirement" IS 'bf:systemRequirement. Equipment or system requirement beyond what is normal and obvious for the type of carrier or type of file, such as make and model of equipment or hardware, operating system, amount of memory, programming language, other necessary software, any plug-ins or peripherals required to play, view, or run the resource, etc.';

CREATE TABLE "instance_binding" (
    subject_id bigint NOT NULL REFERENCES "instance" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX instance_binding_object_id_idx ON "instance_binding" (object_id);
COMMENT ON TABLE "instance_binding" IS 'bf:binding. A method used to bind a published or unpublished resource,or other binding information.';

CREATE TABLE "resource_enumeration_and_chronology" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "enumeration_and_chronology" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_enumeration_and_chronology_object_id_idx ON "resource_enumeration_and_chronology" (object_id);
COMMENT ON TABLE "resource_enumeration_and_chronology" IS 'bf:enumerationAndChronology. Numbering and dates of issues or items held.';

CREATE TABLE "item_held_by" (
    subject_id bigint NOT NULL REFERENCES "item" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX item_held_by_object_id_idx ON "item_held_by" (object_id);
COMMENT ON TABLE "item_held_by" IS 'bf:heldBy. Entity holding the item or from which it is available.';

CREATE TABLE "item_sublocation" (
    subject_id bigint NOT NULL REFERENCES "item" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "sublocation" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX item_sublocation_object_id_idx ON "item_sublocation" (object_id);
COMMENT ON TABLE "item_sublocation" IS 'bf:sublocation. Specific place within the holding entity where the item is located or made available.';

CREATE TABLE "item_shelf_mark" (
    subject_id bigint NOT NULL REFERENCES "item" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "identifier" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX item_shelf_mark_object_id_idx ON "item_shelf_mark" (object_id);
COMMENT ON TABLE "item_shelf_mark" IS 'bf:shelfMark. Piece identifier, such as a call or other type of number.';

CREATE TABLE "resource_electronic_locator" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_electronic_locator_object_id_idx ON "resource_electronic_locator" (object_id);
COMMENT ON TABLE "resource_electronic_locator" IS 'bf:electronicLocator. Electronic location from which the resource is available.';

CREATE TABLE "resource_usage_and_access_policy" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "usage_and_access_policy" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_usage_and_access_policy_object_id_idx ON "resource_usage_and_access_policy" (object_id);
COMMENT ON TABLE "resource_usage_and_access_policy" IS 'bf:usageAndAccessPolicy. General statement of allowances and restrictions on access to a resource, including retention, reproduction, access, and lending.';

CREATE TABLE "resource_immediate_acquisition" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "immediate_acquisition" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_immediate_acquisition_object_id_idx ON "resource_immediate_acquisition" (object_id);
COMMENT ON TABLE "resource_immediate_acquisition" IS 'bf:immediateAcquisition. Information about the circumstances, e.g., source, date, method, under which the resource was directly acquired.';

CREATE TABLE "relation_associated_resource" (
    subject_id bigint NOT NULL REFERENCES "relation" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX relation_associated_resource_object_id_idx ON "relation_associated_resource" (object_id);
COMMENT ON TABLE "relation_associated_resource" IS 'bf:associatedResource. Associated resource';

CREATE TABLE "resource_relation" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "relation" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_relation_object_id_idx ON "resource_relation" (object_id);
COMMENT ON TABLE "resource_relation" IS 'bf:relation. Associated resource and its relationship to the resource being described';

CREATE TABLE "relation_relationship" (
    subject_id bigint NOT NULL REFERENCES "relation" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "relationship" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX relation_relationship_object_id_idx ON "relation_relationship" (object_id);
COMMENT ON TABLE "relation_relationship" IS 'bf:relationship. Type of relationship between resources';

CREATE TABLE "resource_contribution" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "contribution" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_contribution_object_id_idx ON "resource_contribution" (object_id);
COMMENT ON TABLE "resource_contribution" IS 'bf:contribution. Agent and its role in relation to the resource';

CREATE TABLE "contribution_role" (
    subject_id bigint NOT NULL REFERENCES "contribution" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "role" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX contribution_role_object_id_idx ON "contribution_role" (object_id);
COMMENT ON TABLE "contribution_role" IS 'bf:role. Function provided by a contributor, e.g., author, illustrator, etc.';

CREATE TABLE "contribution_dramatic_role" (
    subject_id bigint NOT NULL REFERENCES "contribution" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "dramatic_role" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX contribution_dramatic_role_object_id_idx ON "contribution_dramatic_role" (object_id);
COMMENT ON TABLE "contribution_dramatic_role" IS 'bf:dramaticRole. Relates a contribution to a dramatic role';

CREATE TABLE "admin_metadata_derived_from" (
    subject_id bigint NOT NULL REFERENCES "admin_metadata" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX admin_metadata_derived_from_object_id_idx ON "admin_metadata_derived_from" (object_id);
COMMENT ON TABLE "admin_metadata_derived_from" IS 'bf:derivedFrom. Meant to establish a link from a description that was derived from, perhaps via copy, another description; example: X description/metadata was derived from Y description/metadata';

CREATE TABLE "admin_metadata_description_conventions" (
    subject_id bigint NOT NULL REFERENCES "admin_metadata" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "description_conventions" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX admin_metadata_description_conventions_object_id_idx ON "admin_metadata_description_conventions" (object_id);
COMMENT ON TABLE "admin_metadata_description_conventions" IS 'bf:descriptionConventions. Rules used for the descriptive content of the resource description';

CREATE TABLE "admin_metadata_description_language" (
    subject_id bigint NOT NULL REFERENCES "admin_metadata" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "language" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX admin_metadata_description_language_object_id_idx ON "admin_metadata_description_language" (object_id);
COMMENT ON TABLE "admin_metadata_description_language" IS 'bf:descriptionLanguage. Language used for the metadata';

CREATE TABLE "admin_metadata_generation_process" (
    subject_id bigint NOT NULL REFERENCES "admin_metadata" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "generation_process" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX admin_metadata_generation_process_object_id_idx ON "admin_metadata_generation_process" (object_id);
COMMENT ON TABLE "admin_metadata_generation_process" IS 'bf:generationProcess. Indication of the program or process used to generate the description by application of a particular transformation';

CREATE TABLE "admin_metadata_description_modifier" (
    subject_id bigint NOT NULL REFERENCES "admin_metadata" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX admin_metadata_description_modifier_object_id_idx ON "admin_metadata_description_modifier" (object_id);
COMMENT ON TABLE "admin_metadata_description_modifier" IS 'bf:descriptionModifier. Agency that modified a description';

CREATE TABLE "admin_metadata_description_authentication" (
    subject_id bigint NOT NULL REFERENCES "admin_metadata" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "description_authentication" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX admin_metadata_description_authentication_object_id_idx ON "admin_metadata_description_authentication" (object_id);
COMMENT ON TABLE "admin_metadata_description_authentication" IS 'bf:descriptionAuthentication. Indication of specific types of reviews that have been carried out on the description information';

CREATE TABLE "work_has_instance" (
    subject_id bigint NOT NULL REFERENCES "work" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "instance" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX work_has_instance_object_id_idx ON "work_has_instance" (object_id);
COMMENT ON TABLE "work_has_instance" IS 'bf:hasInstance. Instance is related to described Work ; used to connect Works to Instances in the BIBFRAME structure';

CREATE TABLE "item_item_of" (
    subject_id bigint NOT NULL REFERENCES "item" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "instance" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX item_item_of_object_id_idx ON "item_item_of" (object_id);
COMMENT ON TABLE "item_item_of" IS 'bf:itemOf. Instance for which the described Item is an example';

CREATE TABLE "event_event_content" (
    subject_id bigint NOT NULL REFERENCES "event" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "work" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX event_event_content_object_id_idx ON "event_event_content" (object_id);
COMMENT ON TABLE "event_event_content" IS 'bf:eventContent. Work whose content is the described event';

CREATE TABLE "resource_other_physical_format" (
    subject_id bigint NOT NULL REFERENCES "resource" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "instance" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX resource_other_physical_format_object_id_idx ON "resource_other_physical_format" (object_id);
COMMENT ON TABLE "resource_other_physical_format" IS 'bf:otherPhysicalFormat. Resource that is manifested in another physical carrier';

CREATE TABLE "instance_has_reproduction" (
    subject_id bigint NOT NULL REFERENCES "instance" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "instance" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX instance_has_reproduction_object_id_idx ON "instance_has_reproduction" (object_id);
COMMENT ON TABLE "instance_has_reproduction" IS 'bf:hasReproduction. Resource that reproduces another Resource';

CREATE TABLE "work_arrangement" (
    subject_id bigint NOT NULL REFERENCES "work" (id) ON DELETE CASCADE,
    object_id bigint NOT NULL REFERENCES "work" (id) ON DELETE CASCADE,
    PRIMARY KEY (subject_id, object_id)
);
CREATE INDEX work_arrangement_object_id_idx ON "work_arrangement" (object_id);
COMMENT ON TABLE "work_arrangement" IS 'bf:arrangement. Relates one resource to another of which it is an arrangement of the first';

-- The foreign key admits any "identifier", which is wider than bf:ShelfMark.
CREATE TRIGGER item_shelf_mark_require_class
    BEFORE INSERT OR UPDATE ON "item_shelf_mark"
    FOR EACH ROW EXECUTE FUNCTION require_object_class('ShelfMark');

-- Saying bf:otherPhysicalFormat from either end is one statement.
CREATE UNIQUE INDEX resource_other_physical_format_ends_key
    ON "resource_other_physical_format" (LEAST(subject_id, object_id), GREATEST(subject_id, object_id));
CREATE TRIGGER resource_other_physical_format_orient
    BEFORE INSERT OR UPDATE ON "resource_other_physical_format"
    FOR EACH ROW EXECUTE FUNCTION orient_symmetric_link('instance');

-- Every link table outside the relatedTo hierarchy, for reading a whole description.
CREATE VIEW resource_link AS
SELECT 'descriptionLevel'::text AS property, subject_id, object_id FROM "admin_metadata_description_level"
UNION ALL
SELECT 'identifiedBy'::text AS property, subject_id, object_id FROM "resource_identified_by"
UNION ALL
SELECT 'adminMetadata'::text AS property, subject_id, object_id FROM "resource_admin_metadata"
UNION ALL
SELECT 'place'::text AS property, subject_id, object_id FROM "resource_place"
UNION ALL
SELECT 'agent'::text AS property, subject_id, object_id FROM "resource_agent"
UNION ALL
SELECT 'unit'::text AS property, subject_id, object_id FROM "resource_unit"
UNION ALL
SELECT 'assigner'::text AS property, subject_id, object_id FROM "resource_assigner"
UNION ALL
SELECT 'source'::text AS property, subject_id, object_id FROM "resource_source"
UNION ALL
SELECT 'note'::text AS property, subject_id, object_id FROM "resource_note"
UNION ALL
SELECT 'status'::text AS property, subject_id, object_id FROM "resource_status"
UNION ALL
SELECT 'language'::text AS property, subject_id, object_id FROM "resource_language"
UNION ALL
SELECT 'content'::text AS property, subject_id, object_id FROM "work_content"
UNION ALL
SELECT 'media'::text AS property, subject_id, object_id FROM "resource_media"
UNION ALL
SELECT 'carrier'::text AS property, subject_id, object_id FROM "instance_carrier"
UNION ALL
SELECT 'genreForm'::text AS property, subject_id, object_id FROM "resource_genre_form"
UNION ALL
SELECT 'title'::text AS property, subject_id, object_id FROM "resource_title"
UNION ALL
SELECT 'originPlace'::text AS property, subject_id, object_id FROM "resource_origin_place"
UNION ALL
SELECT 'musicMedium'::text AS property, subject_id, object_id FROM "work_music_medium"
UNION ALL
SELECT 'instrument'::text AS property, subject_id, object_id FROM "work_instrument"
UNION ALL
SELECT 'ensemble'::text AS property, subject_id, object_id FROM "work_ensemble"
UNION ALL
SELECT 'voice'::text AS property, subject_id, object_id FROM "work_voice"
UNION ALL
SELECT 'geographicCoverage'::text AS property, subject_id, object_id FROM "resource_geographic_coverage"
UNION ALL
SELECT 'intendedAudience'::text AS property, subject_id, object_id FROM "resource_intended_audience"
UNION ALL
SELECT 'collectionArrangement'::text AS property, subject_id, object_id FROM "resource_collection_arrangement"
UNION ALL
SELECT 'dissertation'::text AS property, subject_id, object_id FROM "resource_dissertation"
UNION ALL
SELECT 'grantingInstitution'::text AS property, subject_id, object_id FROM "dissertation_granting_institution"
UNION ALL
SELECT 'summary'::text AS property, subject_id, object_id FROM "resource_summary"
UNION ALL
SELECT 'capture'::text AS property, subject_id, object_id FROM "resource_capture"
UNION ALL
SELECT 'notation'::text AS property, subject_id, object_id FROM "resource_notation"
UNION ALL
SELECT 'contentAccessibility'::text AS property, subject_id, object_id FROM "resource_content_accessibility"
UNION ALL
SELECT 'illustrativeContent'::text AS property, subject_id, object_id FROM "resource_illustrative_content"
UNION ALL
SELECT 'supplementaryContent'::text AS property, subject_id, object_id FROM "resource_supplementary_content"
UNION ALL
SELECT 'colorContent'::text AS property, subject_id, object_id FROM "resource_color_content"
UNION ALL
SELECT 'soundContent'::text AS property, subject_id, object_id FROM "resource_sound_content"
UNION ALL
SELECT 'aspectRatio'::text AS property, subject_id, object_id FROM "resource_aspect_ratio"
UNION ALL
SELECT 'musicFormat'::text AS property, subject_id, object_id FROM "resource_music_format"
UNION ALL
SELECT 'scale'::text AS property, subject_id, object_id FROM "resource_scale"
UNION ALL
SELECT 'cartographicAttributes'::text AS property, subject_id, object_id FROM "resource_cartographic_attributes"
UNION ALL
SELECT 'projection'::text AS property, subject_id, object_id FROM "cartographic_projection"
UNION ALL
SELECT 'ensembleSize'::text AS property, subject_id, object_id FROM "work_ensemble_size"
UNION ALL
SELECT 'keyMode'::text AS property, subject_id, object_id FROM "resource_key_mode"
UNION ALL
SELECT 'mediumComponent'::text AS property, subject_id, object_id FROM "work_medium_component"
UNION ALL
SELECT 'mediumComponentQualifier'::text AS property, subject_id, object_id FROM "medium_component_medium_component_qualifier"
UNION ALL
SELECT 'mediumOfPerformance'::text AS property, subject_id, object_id FROM "resource_medium_of_performance"
UNION ALL
SELECT 'mode'::text AS property, subject_id, object_id FROM "resource_mode"
UNION ALL
SELECT 'tempo'::text AS property, subject_id, object_id FROM "resource_tempo"
UNION ALL
SELECT 'usesMediumOfPerformance'::text AS property, subject_id, object_id FROM "work_uses_medium_of_performance"
UNION ALL
SELECT 'subject'::text AS property, subject_id, object_id FROM "resource_subject"
UNION ALL
SELECT 'classification'::text AS property, subject_id, object_id FROM "resource_classification"
UNION ALL
SELECT 'pubFrequency'::text AS property, subject_id, object_id FROM "resource_pub_frequency"
UNION ALL
SELECT 'frequency'::text AS property, subject_id, object_id FROM "resource_frequency"
UNION ALL
SELECT 'issuance'::text AS property, subject_id, object_id FROM "resource_issuance"
UNION ALL
SELECT 'provisionActivity'::text AS property, subject_id, object_id FROM "instance_provision_activity"
UNION ALL
SELECT 'acquisitionSource'::text AS property, subject_id, object_id FROM "resource_acquisition_source"
UNION ALL
SELECT 'copyrightRegistration'::text AS property, subject_id, object_id FROM "resource_copyright_registration"
UNION ALL
SELECT 'coverArt'::text AS property, subject_id, object_id FROM "resource_cover_art"
UNION ALL
SELECT 'review'::text AS property, subject_id, object_id FROM "resource_review"
UNION ALL
SELECT 'tableOfContents'::text AS property, subject_id, object_id FROM "resource_table_of_contents"
UNION ALL
SELECT 'relief'::text AS property, subject_id, object_id FROM "instance_relief"
UNION ALL
SELECT 'extent'::text AS property, subject_id, object_id FROM "resource_extent"
UNION ALL
SELECT 'material'::text AS property, subject_id, object_id FROM "resource_material"
UNION ALL
SELECT 'baseMaterial'::text AS property, subject_id, object_id FROM "resource_base_material"
UNION ALL
SELECT 'appliedMaterial'::text AS property, subject_id, object_id FROM "resource_applied_material"
UNION ALL
SELECT 'emulsion'::text AS property, subject_id, object_id FROM "instance_emulsion"
UNION ALL
SELECT 'mount'::text AS property, subject_id, object_id FROM "instance_mount"
UNION ALL
SELECT 'productionMethod'::text AS property, subject_id, object_id FROM "instance_production_method"
UNION ALL
SELECT 'generation'::text AS property, subject_id, object_id FROM "instance_generation"
UNION ALL
SELECT 'layout'::text AS property, subject_id, object_id FROM "instance_layout"
UNION ALL
SELECT 'bookFormat'::text AS property, subject_id, object_id FROM "instance_book_format"
UNION ALL
SELECT 'fontSize'::text AS property, subject_id, object_id FROM "instance_font_size"
UNION ALL
SELECT 'polarity'::text AS property, subject_id, object_id FROM "instance_polarity"
UNION ALL
SELECT 'reductionRatio'::text AS property, subject_id, object_id FROM "instance_reduction_ratio"
UNION ALL
SELECT 'soundCharacteristic'::text AS property, subject_id, object_id FROM "instance_sound_characteristic"
UNION ALL
SELECT 'projectionCharacteristic'::text AS property, subject_id, object_id FROM "instance_projection_characteristic"
UNION ALL
SELECT 'videoCharacteristic'::text AS property, subject_id, object_id FROM "instance_video_characteristic"
UNION ALL
SELECT 'digitalCharacteristic'::text AS property, subject_id, object_id FROM "instance_digital_characteristic"
UNION ALL
SELECT 'systemRequirement'::text AS property, subject_id, object_id FROM "instance_system_requirement"
UNION ALL
SELECT 'binding'::text AS property, subject_id, object_id FROM "instance_binding"
UNION ALL
SELECT 'enumerationAndChronology'::text AS property, subject_id, object_id FROM "resource_enumeration_and_chronology"
UNION ALL
SELECT 'heldBy'::text AS property, subject_id, object_id FROM "item_held_by"
UNION ALL
SELECT 'sublocation'::text AS property, subject_id, object_id FROM "item_sublocation"
UNION ALL
SELECT 'shelfMark'::text AS property, subject_id, object_id FROM "item_shelf_mark"
UNION ALL
SELECT 'electronicLocator'::text AS property, subject_id, object_id FROM "resource_electronic_locator"
UNION ALL
SELECT 'usageAndAccessPolicy'::text AS property, subject_id, object_id FROM "resource_usage_and_access_policy"
UNION ALL
SELECT 'immediateAcquisition'::text AS property, subject_id, object_id FROM "resource_immediate_acquisition"
UNION ALL
SELECT 'associatedResource'::text AS property, subject_id, object_id FROM "relation_associated_resource"
UNION ALL
SELECT 'relation'::text AS property, subject_id, object_id FROM "resource_relation"
UNION ALL
SELECT 'relationship'::text AS property, subject_id, object_id FROM "relation_relationship"
UNION ALL
SELECT 'contribution'::text AS property, subject_id, object_id FROM "resource_contribution"
UNION ALL
SELECT 'role'::text AS property, subject_id, object_id FROM "contribution_role"
UNION ALL
SELECT 'dramaticRole'::text AS property, subject_id, object_id FROM "contribution_dramatic_role"
UNION ALL
SELECT 'derivedFrom'::text AS property, subject_id, object_id FROM "admin_metadata_derived_from"
UNION ALL
SELECT 'descriptionConventions'::text AS property, subject_id, object_id FROM "admin_metadata_description_conventions"
UNION ALL
SELECT 'descriptionLanguage'::text AS property, subject_id, object_id FROM "admin_metadata_description_language"
UNION ALL
SELECT 'generationProcess'::text AS property, subject_id, object_id FROM "admin_metadata_generation_process"
UNION ALL
SELECT 'descriptionModifier'::text AS property, subject_id, object_id FROM "admin_metadata_description_modifier"
UNION ALL
SELECT 'descriptionAuthentication'::text AS property, subject_id, object_id FROM "admin_metadata_description_authentication";

-- The link tables within it, each read in the direction it is saved.
CREATE VIEW typed_relationship AS
SELECT 'hasInstance'::resource_property AS property, subject_id, object_id FROM "work_has_instance"
UNION ALL
SELECT 'itemOf'::resource_property AS property, subject_id, object_id FROM "item_item_of"
UNION ALL
SELECT 'eventContent'::resource_property AS property, subject_id, object_id FROM "event_event_content"
UNION ALL
SELECT 'otherPhysicalFormat'::resource_property AS property, subject_id, object_id FROM "resource_other_physical_format"
UNION ALL
SELECT 'hasReproduction'::resource_property AS property, subject_id, object_id FROM "instance_has_reproduction"
UNION ALL
SELECT 'arrangement'::resource_property AS property, subject_id, object_id FROM "work_arrangement";
