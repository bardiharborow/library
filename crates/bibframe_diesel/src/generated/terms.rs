// @generated from ontology/bibframe-3.0.1.rdf by `cargo run -p bibframe_diesel_codegen`.

use crate::schema::sql_types;
use diesel::sql_types::Text;

term_enum! {
    /// A BIBFRAME class.
    pub enum Class: Text {
        /// Designation of the descriptive content of the metadata
        DescriptionLevel = "DescriptionLevel",
        /// Type of relationship between resources
        Relationship = "Relationship",
        /// Resource reflecting a conceptual essence of a cataloging resource
        Work = "Work",
        /// Resource reflecting an individual, material embodiment of a Work
        Instance = "Instance",
        /// Single example of an Instance
        Item = "Item",
        /// An abstract resource that functions as a bridge between two Works
        Hub = "Hub",
        /// Resource intended to be perceived visually and understood through the use of language in written or spoken form
        Text = "Text",
        /// Resource that shows spatial information, including maps, atlases, globes, digital, and other cartographic resources
        Cartography = "Cartography",
        /// Resources expressed in an audible form, including music or other sounds
        Audio = "Audio",
        /// Graphic, non-realized representations of musical works intended to be perceived visually
        NotatedMusic = "NotatedMusic",
        /// Graphic, non-realized representations of movement intended to be perceived visually, e.g. dance
        NotatedMovement = "NotatedMovement",
        /// Data encoded in a defined structure, including numeric data, environmental data, etc., used by applications software
        Dataset = "Dataset",
        /// Resource expressed through line, shape, shading, etc., intended to be perceived visually as a still image or images in two dimensions, including two-dimensional images and slides and transparencies
        StillImage = "StillImage",
        /// Images intended to be perceived as moving, including motion pictures (using live action and/or animation) or video recordings of performances or events
        MovingImage = "MovingImage",
        /// Resource in a form intended to be perceived visually in three-dimensions, including man-made objects such as models, sculptures, clothing, and toys, as well as naturally occurring objects such as specimens mounted for viewing
        Object = "Object",
        /// Electronic resource which is a computer program or consists of multiple media types that are software driven, such as videogames
        Multimedia = "Multimedia",
        /// Resource comprised of multiple types which is not driven by software, e.g. an archival collection of text, photographs and sound recordings
        MixedMaterial = "MixedMaterial",
        /// Resource that is printed
        Print = "Print",
        /// Resource which is written in handwriting or typescript
        Manuscript = "Manuscript",
        /// Resources organically created, accumulated, and/or used by a person, family, or organization in the course of conduct of affairs and preserved because of their continuing value
        Archival = "Archival",
        /// Resource that is intended to be perceived by touch
        Tactile = "Tactile",
        /// Aggregation of resources, generally gathered together artificially
        Collection = "Collection",
        /// Resource that is intended for manipulation by a computer, accessed either directly or remotely
        Electronic = "Electronic",
        /// Resource that represents an arrangement of another resource
        Arrangement = "Arrangement",
        /// Music resource expressed in an audible form
        MusicAudio = "MusicAudio",
        /// Resource expressed in an audible form, including spoken word and other non-musical sounds
        NonMusicAudio = "NonMusicAudio",
        /// Resource that is added to or changed by updates that do not remain discrete but are integrated into the whole
        Integrating = "Integrating",
        /// Resource that contains a mixture of various components issued as a unit and intended primarily for instructional purposes
        Kit = "Kit",
        /// Resource that is issued as a single physical unit or intangible single logical unit
        Monograph = "Monograph",
        /// Resource that is issued in successive parts, usually numbered, that has no predetermined conclusion
        Serial = "Serial",
        /// Resource with a collective title that applies to a group of separate resources, each of which also has its own title
        Series = "Series",
        /// Resource that contains microimages, either transparent or opaque, that may be reproductions of existing textual or graphic materials or may be original publications
        Microform = "Microform",
        /// Information, usually in textual form, on attributes of a resource or some aspect of a resource
        Note = "Note",
        /// Token or name that is associated with a resource, such as a URI or an ISBN
        Identifier = "Identifier",
        /// Units in which a value is expressed
        Unit = "Unit",
        /// Function played or provided by a contributor, e.g., author or illustrator
        Role = "Role",
        /// Resource from which value or label came or was derived
        Source = "Source",
        /// Designation of the validity or position of something, e.g., whether something is incorrect or available
        Status = "Status",
        /// Associated resource and its relationship to the resource being described
        Relation = "Relation",
        /// Entity having a role in a resource, such as a person or organization
        Agent = "Agent",
        /// Individual or identity established by an individual (either alone or in collaboration with one or more other individuals)
        Person = "Person",
        /// Two or more persons related by birth, marriage, adoption, civil union, or similar legal status, or who otherwise present themselves as a family
        Family = "Family",
        /// Corporation or group of persons and/or organizations that acts, or may act, as a unit
        Organization = "Organization",
        /// Legal or political unit administering a geographic area
        Jurisdiction = "Jurisdiction",
        /// Gathering of individuals or representatives of various bodies for the purpose of discussing and/or acting on topics of common interest
        Meeting = "Meeting",
        /// Concept or area of knowledge
        Topic = "Topic",
        /// Chronological period
        Temporal = "Temporal",
        /// Geographic location
        Place = "Place",
        /// Something that happens at a certain time and location, such as a performance, speech, or athletic event
        Event = "Event",
        /// Agent and role with respect to the resource being described
        Contribution = "Contribution",
        /// Contribution for which the agent is the name chosen as the name part of the name and title access point
        PrimaryContribution = "PrimaryContribution",
        /// Categorization reflecting the fundamental form of communication in which the content is expressed and the human sense through which it is intended to be perceived
        Content = "Content",
        /// Categorization reflecting the general type of intermediation device required to view, play, run, etc., the content of a resource
        Media = "Media",
        /// Categorization reflecting the format of the storage medium and housing of a carrier
        Carrier = "Carrier",
        /// Form category or genre to which a resource belongs
        GenreForm = "GenreForm",
        /// Title information relating to a resource: work title, preferred title, instance title, transcribed title, translated title, variant form of title, etc.
        Title = "Title",
        /// Title associated with the resource that is different from the Work or Instance title
        VariantTitle = "VariantTitle",
        /// Unique title for a continuing resource that is assigned by the ISSN International Center in conjunction with an ISSN
        KeyTitle = "KeyTitle",
        /// Title as abbreviated for citation, indexing, and/or identification
        AbbreviatedTitle = "AbbreviatedTitle",
        /// Title in another language and/or script
        ParallelTitle = "ParallelTitle",
        /// Title for a compilation of resources
        CollectiveTitle = "CollectiveTitle",
        /// Title transliterated from one script to another
        TransliteratedTitle = "TransliteratedTitle",
        /// Language entity
        Language = "Language",
        /// Summary statement of the medium for a musical work
        MusicMedium = "MusicMedium",
        /// Instrument for which a musical work is appropriate
        MusicInstrument = "MusicInstrument",
        /// Composition of the ensemble, including the size of the ensemble and the medium of performance components
        Ensemble = "Ensemble",
        /// Ensemble for which a musical work is appropriate
        MusicEnsemble = "MusicEnsemble",
        /// Voice for which a musical work is appropriate
        MusicVoice = "MusicVoice",
        /// An opus number assigned to a musical work
        OpusNumber = "OpusNumber",
        /// A serial number assigned to a work
        SerialNumber = "SerialNumber",
        /// A numeric or alphanumeric designation of a musical work as found in a thematic index or catalog
        ThematicCatalogNumber = "ThematicCatalogNumber",
        /// An identifier assigned to a videogame platform
        VideogamePlatformId = "VideogamePlatformId",
        /// Geographic coverage of the content of the resource
        GeographicCoverage = "GeographicCoverage",
        /// Information that identifies the specific intended or target audience or intellectual level for which the content described is considered appropriate; also used to record interest and motivation levels and special learner characteristics
        IntendedAudience = "IntendedAudience",
        /// Information about the organization and arrangement of a collection of items
        CollectionArrangement = "CollectionArrangement",
        /// Information about a work presented as part of the formal requirements for an academic degree
        Dissertation = "Dissertation",
        /// Description of the content of a resource, such as an abstract, summary, etc.
        Summary = "Summary",
        /// Information about place and date associated with the capture (i.e., recording, filming, etc.) of the content of a resource
        Capture = "Capture",
        /// Information on the alphabet, script, or symbol system used to convey the content of the resource, including specialized scripts, typefaces, tactile notation, movement notation, and musical notation
        Notation = "Notation",
        /// Information that assists those with a sensory impairment for greater understanding of content, e.g., captions
        ContentAccessibility = "ContentAccessibility",
        /// Information on the script, or symbol system used to convey the content of a text resource
        Script = "Script",
        /// Information on the symbol system used to convey the content of a music resource
        MusicNotation = "MusicNotation",
        /// Information on the symbol system used to convey the content of a tactile resource
        TactileNotation = "TactileNotation",
        /// Information on the symbol system used to convey the content of a movement resource
        MovementNotation = "MovementNotation",
        /// Information about content intended to illustrate a resource
        Illustration = "Illustration",
        /// Index, bibliography, appendix, etc. intended to supplement the primary content of a resource
        SupplementaryContent = "SupplementaryContent",
        /// Color characteristics of a resource, e.g., black and white, multicolored, etc.
        ColorContent = "ColorContent",
        /// Indication of whether the production of sound is an integral part of the resource
        SoundContent = "SoundContent",
        /// Proportional relationship between an image's width and its height
        AspectRatio = "AspectRatio",
        /// Layout for content of a resource that is presented in the form of musical notation
        MusicFormat = "MusicFormat",
        /// Ratio of the dimensions of a form contained or embodied in a resource to the dimensions of the entity it represents, e.g., for images or cartographic resources
        Scale = "Scale",
        /// Content that represents the whole or part of the earth, any celestial body, or imaginary place at any scale
        Cartographic = "Cartographic",
        /// Method or system used to represent the surface of the earth or of a celestial sphere on a plane
        Projection = "Projection",
        /// System of coding and organizing materials according to their subject
        Classification = "Classification",
        /// Dewey Decimal Classification number used for subject access
        ClassificationDdc = "ClassificationDdc",
        /// Library of Congress Classification number used for subject access
        ClassificationLcc = "ClassificationLcc",
        /// Universal Decimal Classification number used for subject access
        ClassificationUdc = "ClassificationUdc",
        /// National Library of Medicine Classification number used for subject access
        ClassificationNlm = "ClassificationNlm",
        /// National Library of Agriculture number used for subject access
        ClassificationNal = "ClassificationNal",
        /// The dramatic role performed by a contributing agent
        DramaticRole = "DramaticRole",
        /// A designation of the size of the individual musical ensemble
        EnsembleSize = "EnsembleSize",
        /// Key and mode, or key only if no mode is present, of a music work
        KeyMode = "KeyMode",
        /// An individual component of a medium of performance, gathering together the medium of performance, medium count, number of hands, and component qualifier
        MediumComponent = "MediumComponent",
        /// Relates a medium component to a qualifier (solo, optional, etc.) that affects the medium component
        MediumComponentQualifier = "MediumComponentQualifier",
        /// An individual instrument, voice, ensemble, or instrumental group
        MediumOfPerformance = "MediumOfPerformance",
        /// Mode (not associated with a key) of a musical work
        Mode = "Mode",
        /// The speed of pace of a music work, whether declared in a score or performed
        Tempo = "Tempo",
        /// Information about intervals at which the parts of a serially produced resource or the updates to an integrating resource are issued
        Frequency = "Frequency",
        /// Information about the publication frequency of a resource
        PubFrequency = "PubFrequency",
        /// Information about whether a resource is issued in one or more parts, the way it is updated, and its intended termination
        Issuance = "Issuance",
        /// Information about the agent or place relating to the publication, printing, distribution, issue, release, or production of a resource
        ProvisionActivity = "ProvisionActivity",
        /// Information relating to distribution of a resource
        Distribution = "Distribution",
        /// Information relating to manufacture of a resource
        Manufacture = "Manufacture",
        /// Information relating to publication of a resource
        Publication = "Publication",
        /// Information relating to production of a resource
        Production = "Production",
        /// Information relating to modification of a resource
        Modification = "Modification",
        /// Information about an organization, person, etc., from which a resource may be obtained
        AcquisitionSource = "AcquisitionSource",
        /// Copyright or Legal Deposit registration information
        CopyrightRegistration = "CopyrightRegistration",
        /// Cover illustration of a resource
        CoverArt = "CoverArt",
        /// Review of a resource
        Review = "Review",
        /// Table of contents of a resource
        TableOfContents = "TableOfContents",
        /// Relief term specified on a cartographic resource
        Relief = "Relief",
        /// Specifies the sound capture and storage technique used on a sound recording resource
        CaptureStorage = "CaptureStorage",
        /// Number and type of units and/or subunits making up a resource
        Extent = "Extent",
        /// Substance or composition of the resource
        Material = "Material",
        /// Underlying physical material of a resource
        BaseMaterial = "BaseMaterial",
        /// Physical or chemical substance applied to a base material of a resource
        AppliedMaterial = "AppliedMaterial",
        /// Suspension of light-sensitive chemicals used as a coating on a microfilm or microfiche, e.g., silver halide
        Emulsion = "Emulsion",
        /// Physical material or object used for the support or backing to which the base material of a resource has been attached
        Mount = "Mount",
        /// Process used to produce a resource
        ProductionMethod = "ProductionMethod",
        /// Relationship between an original carrier and the carrier of a reproduction made from the original
        Generation = "Generation",
        /// Arrangement of text, images, tactile notation, etc., in a resource
        Layout = "Layout",
        /// Result of folding a printed sheet to form a gathering of leaves
        BookFormat = "BookFormat",
        /// Size of the type used to represent the characters and symbols in a resource
        FontSize = "FontSize",
        /// Relationship of the colors and tones in an image to the colors and tones of the object reproduced
        Polarity = "Polarity",
        /// Size of a micro-image in relation to the original from which it was produced
        ReductionRatio = "ReductionRatio",
        /// Information about methods used to bind a published or unpublished resource, or other binding information
        Binding = "Binding",
        /// Technical specification relating to the encoding of sound in a resource
        SoundCharacteristic = "SoundCharacteristic",
        /// Method used to encode audio content for playback, e.g., analog, digital
        RecordingMethod = "RecordingMethod",
        /// Type of medium used to record sound on an audio carrier, e.g., magnetic, optical
        RecordingMedium = "RecordingMedium",
        /// Speed at which an audio carrier must be operated to produce the sound intended, e.g., 78 rpm, 19 cm/s
        PlayingSpeed = "PlayingSpeed",
        /// Groove width of an analog disc or the groove pitch of an analog cylinder, e.g., coarse groove, microgroove
        GrooveCharacteristic = "GrooveCharacteristic",
        /// Configuration of the audio track on a sound-track film, e.g., center track, edge track
        TrackConfig = "TrackConfig",
        /// Number of tracks on an audiotape, e.g., 12 track
        TapeConfig = "TapeConfig",
        /// Configuration/number of sound channels used to make a recording, such as one channel for a monophonic recording, e.g., mono, stereo, quadraphonic, surround
        PlaybackChannels = "PlaybackChannels",
        /// Equalization system, noise reduction system, etc., used in making an audio recording, e.g., CCIR standard, CX encoded, Dolby
        PlaybackCharacteristic = "PlaybackCharacteristic",
        /// Technical specification relating to the projection of a motion picture film
        ProjectionCharacteristic = "ProjectionCharacteristic",
        /// Format used in the production of a projected image, e.g., Cinerama, IMAX
        PresentationFormat = "PresentationFormat",
        /// Speed at which a projected carrier must be operated to produce the moving image intended, e.g., 20 fps
        ProjectionSpeed = "ProjectionSpeed",
        /// Technical specification relating to the encoding of video images in a resource
        VideoCharacteristic = "VideoCharacteristic",
        /// Standard, etc., used to encode the analog video content of a resource, e.g., Beta, 8mm
        VideoFormat = "VideoFormat",
        /// System used to format a video resource for television broadcast, e.g., HDTV, PAL
        BroadcastStandard = "BroadcastStandard",
        /// Technical specification relating to the digital encoding of text, image, audio, video, and other types of data in a resource
        DigitalCharacteristic = "DigitalCharacteristic",
        /// General type of data content encoded in a computer file, e.g., text file, audio file
        FileType = "FileType",
        /// Schema, standard, etc., used to encode the digital content of a resource, e.g., MP3, XML, JPEG
        EncodingFormat = "EncodingFormat",
        /// Number of bytes in a digital file, e.g., 162 KB
        FileSize = "FileSize",
        /// Clarity or fineness of detail in a digital image, expressed by the measurement of the image in pixels, etc., e.g., 3.1 megapixels
        Resolution = "Resolution",
        /// Identification of the region of the world for which a videodisc has been encoded, e.g., region 4
        RegionalEncoding = "RegionalEncoding",
        /// Speed at which streaming audio, video, etc., is designed to play, e.g., 32 kbps
        EncodedBitrate = "EncodedBitrate",
        /// Data type for encoding of geospatial information in a cartographic resource, e.g., raster, vector, point
        CartographicDataType = "CartographicDataType",
        /// Object type for encoding of geospatial information in a cartographic resource, e.g., point, line, polygon
        CartographicObjectType = "CartographicObjectType",
        /// Number of objects in encoded geospatial information in a cartographic resource
        ObjectCount = "ObjectCount",
        /// Equipment or system requirements beyond what is normal and obvious for the type of carrier or type of file, such as make and model of equipment or hardware, operating system, amount of memory, programming language, other necessary software, any plug-ins or peripherals required to play, view, or run the resource
        SystemRequirement = "SystemRequirement",
        /// Numbering or other enumeration and dates associated with issues or items held
        EnumerationAndChronology = "EnumerationAndChronology",
        /// Numbering or other enumeration associated with issues or items held
        Enumeration = "Enumeration",
        /// Dates associated with issues or items held
        Chronology = "Chronology",
        /// Specific place within the holding entity where the item is located or made available
        Sublocation = "Sublocation",
        /// Piece/item identifier, such as a call or other type of number
        ShelfMark = "ShelfMark",
        /// Shelf mark based on Dewey Decimal Classification
        ShelfMarkDdc = "ShelfMarkDdc",
        /// Shelf mark based on Library of Congress Classification
        ShelfMarkLcc = "ShelfMarkLcc",
        /// Shelf mark based on Universal Decimal Classification
        ShelfMarkUdc = "ShelfMarkUdc",
        /// Shelf mark based on National Library of Medicine Classification
        ShelfMarkNlm = "ShelfMarkNlm",
        /// General statement of allowances and restrictions on access to a resource, including retention, reproduction, access, and lending
        UsageAndAccessPolicy = "UsageAndAccessPolicy",
        /// Access restrictions and allowances regarding access to a resource, e.g., lending policy, access restrictions, embargos
        AccessPolicy = "AccessPolicy",
        /// Usage limitations placed on a resource with respect to reproduction, publication, exhibition, etc.
        UsePolicy = "UsePolicy",
        /// Policy of holding institution for retaining resource
        RetentionPolicy = "RetentionPolicy",
        /// Information about the circumstances, e.g., source, date, method, under which the resource was directly acquired
        ImmediateAcquisition = "ImmediateAcquisition",
        /// Accession Number
        AccessionNumber = "AccessionNumber",
        /// American National Standards Institute identifier
        Ansi = "Ansi",
        /// Number assigned by publishers of sound recordings to identify the issue designation, or serial identification, of the resource
        AudioIssueNumber = "AudioIssueNumber",
        /// Identifier assigned to the smallest identifiable unit of a recording session, e.g., a specific recording of an individual song
        AudioTake = "AudioTake",
        /// Optical machine-readable representation of data relating to the item to which it is attached
        Barcode = "Barcode",
        /// Identifier for scientific and technical periodical titles assigned by the International CODEN Section of Chemical Abstracts Service
        Coden = "Coden",
        /// Identifier assigned to a copyright registration or legal deposit
        CopyrightNumber = "CopyrightNumber",
        /// Identifier assigned to a thesis or dissertation for identification purposes
        DissertationIdentifier = "DissertationIdentifier",
        /// Digital Object Identifier
        Doi = "Doi",
        /// International Article Identifier
        Ean = "Ean",
        /// Entertainment Identifier Registry
        Eidr = "Eidr",
        /// Identifier that is used to assist in the identification of antiquarian books by recording information comprising groups of characters taken from specified positions on specified pages of the book
        Fingerprint = "Fingerprint",
        /// 14-digit number assigned to identify trade items as various packaging levels that encompasses EAN/UCC-128 and ITF-14
        Gtin14Number = "Gtin14Number",
        /// Unique and persistent identifier for digital objects developed by the Corporation for National Research Initiatives
        Hdl = "Hdl",
        /// International Standard Audiovisual Number
        Isan = "Isan",
        /// International Standard Book Number
        Isbn = "Isbn",
        /// International Standard Music Number
        Ismn = "Ismn",
        /// International Standard Name Identifier, a unique, persistent reference number for the identities of contributors to creative works
        Isni = "Isni",
        /// International Organization for Standardization standard number
        Iso = "Iso",
        /// International Standard Recording Code
        Isrc = "Isrc",
        /// International Standard Serial Number
        Issn = "Issn",
        /// International Standard Serial Number that links together various media versions of a continuing resource
        IssnL = "IssnL",
        /// International Standard Text Code, a numbering system developed to enable the unique identification of textual works
        Istc = "Istc",
        /// International Standard Musical Work Code, a unique, persistent reference number for the identification of musical works
        Iswc = "Iswc",
        /// Identification number assigned by the Library of Congress to works acquired through one of its collaborative overseas acquisition programs
        LcOverseasAcq = "LcOverseasAcq",
        /// Library of Congress Control Number that identifies a resource description
        Lccn = "Lccn",
        /// Identifier established locally and not a standard number
        Local = "Local",
        /// Matrix identifier assigned to the master from which a specific sound recording was pressed
        MatrixNumber = "MatrixNumber",
        /// Identifier appearing on a resource assigned by a distributor to a specific audio recording, notated music publication, music-related publication, or videorecording
        MusicDistributorNumber = "MusicDistributorNumber",
        /// Identifiers assigned by a music publisher or printer to the printing plates for the notated portion of a notated music publication, or an identifier that emulates the printing plate tradition in contemporary publications
        MusicPlate = "MusicPlate",
        /// Identifier assigned to a notated music publication other than an issue, matrix, or plate number
        MusicPublisherNumber = "MusicPublisherNumber",
        /// National Bibliography Number that identifies a resource description
        Nbn = "Nbn",
        /// Identifier assigned by OCLC
        OclcNumber = "OclcNumber",
        /// Number assigned to a publication for which the specified postal service permits the use of a special mailing class privilege
        PostalRegistration = "PostalRegistration",
        /// Number assigned by a publisher that is not one of the specific defined types
        PublisherNumber = "PublisherNumber",
        /// Identification number of a technical report that is not a Standard Technical Report Number
        ReportNumber = "ReportNumber",
        /// Serial Item and Contribution Identifier
        Sici = "Sici",
        /// Identification number used for stock purposes and assigned by agencies such as distributors, publishers, or vendors
        StockNumber = "StockNumber",
        /// Standard Technical Report Number
        Strn = "Strn",
        /// Identification number for a computer data file
        StudyNumber = "StudyNumber",
        /// Universal Product Code
        Upc = "Upc",
        /// Uniform Resource Name
        Urn = "Urn",
        /// Number assigned by a publisher to a video recording
        VideoRecordingNumber = "VideoRecordingNumber",
        /// Metadata about the metadata, especially provenance information
        AdminMetadata = "AdminMetadata",
        /// Rules used for the descriptive content of the resource description
        DescriptionConventions = "DescriptionConventions",
        /// Indication of the program or process used to generate the description by application of a particular transformation
        GenerationProcess = "GenerationProcess",
        /// Indication of specific types of reviews that have been carried out on the description information
        DescriptionAuthentication = "DescriptionAuthentication",
    }
}

term_enum! {
    /// An object property with a link table of its own.
    pub enum LinkProperty: Text {
        /// Designation of the descriptive content of the metadata
        DescriptionLevel = "descriptionLevel",
        /// Character string associated with a resource that serves to differentiate that resource from other resources, i.e., that uniquely identifies an entity.
        IdentifiedBy = "identifiedBy",
        /// Metadata about the metadata, especially provenance information.
        AdminMetadata = "adminMetadata",
        /// Geographic location or place entity associated with a resource or element of description, such as the place associated with the publication, printing, distribution, issue, release or production of a resource, place of an event.
        Place = "place",
        /// Entity associated with a resource or element of description, such as the name of the entity responsible for the content or of the publication, printing, distribution, issue, release or production of a resource.
        Agent = "agent",
        /// Units in which a value is expressed, such as the physical or logical constituent of a resource (e.g., a volume, audiocassette, film reel, a map, a digital file).
        Unit = "unit",
        /// Entity that assigned the metadata, such as the entity that assigned a classification number, entity that assigned a name, entity that assigned an identifier.
        Assigner = "assigner",
        /// Resource from which value or label came or was derived, such as the formal source/scheme from which a classification number is taken or derived, list from which an agent name is taken or derived, source within which an identifier is unique.
        Source = "source",
        /// General textual information relating to a resource, such as Information about a specific copy of a resource or information about a particular attribute of a resource.
        Note = "note",
        /// Designation of the validity or position of something, such as indication that the classification number is canceled or invalid, circulation availability of an item, indication of whether the identifier is canceled or invalid.
        Status = "status",
        /// Language associated with a resource or its parts.
        Language = "language",
        /// Categorization reflecting the fundamental form of communication in which the content is expressed and the human sense through which it is intended to be perceived.
        Content = "content",
        /// Categorization reflecting the general type of intermediation device required to view, play, run, etc., the content of a resource.
        Media = "media",
        /// Categorization reflecting the format of the storage medium and housing of a carrier.
        Carrier = "carrier",
        /// Form category or genre to which a resource belongs
        GenreForm = "genreForm",
        /// Name given to a resource.
        Title = "title",
        /// Place from which the creation of the resource originated.
        OriginPlace = "originPlace",
        /// Instrumental, vocal, and/or other medium of performance for which a musical resource was originally conceived, written or performed.
        MusicMedium = "musicMedium",
        /// Instrument for which a musical Work is appropriate.
        Instrument = "instrument",
        /// Composition of the ensemble applicable to the Work.
        Ensemble = "ensemble",
        /// Voice for which a musical work is appropriate, such as soprano, tenor, mixed.
        Voice = "voice",
        /// Geographic coverage of the content of the resource.
        GeographicCoverage = "geographicCoverage",
        /// Information that identifies the specific audience or intellectual level for which the content of the resource is considered appropriate.
        IntendedAudience = "intendedAudience",
        /// Information about the organization and arrangement of a collection of resources.
        CollectionArrangement = "collectionArrangement",
        /// Work presented as part of the formal requirements for an academic degree.
        Dissertation = "dissertation",
        /// Name of degree granting institution.
        GrantingInstitution = "grantingInstitution",
        /// Summary or abstract of the resource described.
        Summary = "summary",
        /// Information about place and date associated with the capture (e.g., recording, filming) of the content of a resource.
        Capture = "capture",
        /// Alphabet, script, or symbol system used to convey the content of the resource, including specialized scripts, typefaces, tactile notation, movement notation, and musical notation.
        Notation = "notation",
        /// Information that assists those with a sensory impairment for greater understanding of content, e.g., captions.
        ContentAccessibility = "contentAccessibility",
        /// Information about content intended to illustrate a resource.
        IllustrativeContent = "illustrativeContent",
        /// Material such as an index, bibliography, appendix intended to supplement the primary content of a resource.
        SupplementaryContent = "supplementaryContent",
        /// Color characteristics, e.g., black and white, multicolored.
        ColorContent = "colorContent",
        /// Indication of whether the production of sound is an integral part of the resource.
        SoundContent = "soundContent",
        /// Proportional relationship between an image's width and its height.
        AspectRatio = "aspectRatio",
        /// Layout for content of a resource that is presented in the form of musical notation, such as full score, condensed score, vocal score, etc.
        MusicFormat = "musicFormat",
        /// Ratio of the dimensions of a form contained or embodied in a resource to the dimensions of the entity it represents, e.g., for images or cartographic resources.
        Scale = "scale",
        /// Cartographic data that identifies characteristics of the resource, such as coordinates, projection, etc.
        CartographicAttributes = "cartographicAttributes",
        /// Method or system used to represent the surface of the earth or of a celestial sphere on a plane.
        Projection = "projection",
        /// Relates a work to the musical ensemble size
        EnsembleSize = "ensembleSize",
        /// Relates a work to a musical key and mode
        KeyMode = "keyMode",
        /// Relates a work to a medium component
        MediumComponent = "mediumComponent",
        /// Relates a medium component to a qualifier that affects the medium of component
        MediumComponentQualifier = "mediumComponentQualifier",
        /// Relates a work to a musical medium of performance
        MediumOfPerformance = "mediumOfPerformance",
        /// Relates a work to a music mode
        Mode = "mode",
        /// Relates a work to a music tempo
        Tempo = "tempo",
        /// The medium of performance used by a contributing agent
        UsesMediumOfPerformance = "usesMediumOfPerformance",
        /// Subject term(s) describing a resource.
        Subject = "subject",
        /// Classification number in any scheme.
        Classification = "classification",
        /// Relates a resource to a publication frequency resource to capture such details as first issue, last issue, status, etc.
        PubFrequency = "pubFrequency",
        /// Intervals at which the parts of a serially produced resource or the updates to an integrating resource are issued.
        Frequency = "frequency",
        /// Categorization reflecting whether a resource is issued in one or more parts, the way it is updated, and its intended termination.
        Issuance = "issuance",
        /// Place, name, and/or date information relating to the publication, printing, distribution, issue, release, production, etc. of a resource.
        ProvisionActivity = "provisionActivity",
        /// Information about an organization, person, etc., from which a resource may be obtained.
        AcquisitionSource = "acquisitionSource",
        /// Copyright and Legal Deposit registration information
        CopyrightRegistration = "copyrightRegistration",
        /// Cover art image of a resource.
        CoverArt = "coverArt",
        /// Review of a resource.
        Review = "review",
        /// Table of contents of the described resource.
        TableOfContents = "tableOfContents",
        /// Relief term specified on a cartographic resource
        Relief = "relief",
        /// Number and type of units and/or subunits making up a resource.
        Extent = "extent",
        /// Resource uses, is composed of, integrates, etc. the related material.
        Material = "material",
        /// Underlying physical material of a resource.
        BaseMaterial = "baseMaterial",
        /// Physical or chemical substance applied to a base material of a resource.
        AppliedMaterial = "appliedMaterial",
        /// Suspension of light-sensitive chemicals used as a coating on a microfilm or microfiche, e.g., silver halide.
        Emulsion = "emulsion",
        /// Physical material or object used for the support or backing to which the base material of a resource has been attached.
        Mount = "mount",
        /// Process used to produce a resource.
        ProductionMethod = "productionMethod",
        /// Relationship between an original carrier and the carrier of a reproduction made from the original.
        Generation = "generation",
        /// Arrangement of text, images, tactile notation, etc., in a resource.
        Layout = "layout",
        /// Result of folding a printed sheet to form a gathering of leaves.
        BookFormat = "bookFormat",
        /// Size of the type used to represent the characters and symbols in a resource.
        FontSize = "fontSize",
        /// Relationship of the colors and tones in an image to the colors and tones of the object reproduced.
        Polarity = "polarity",
        /// Size of a micro-image in relation to the original from which it was produced.
        ReductionRatio = "reductionRatio",
        /// Technical specification relating to the encoding of sound in a resource.
        SoundCharacteristic = "soundCharacteristic",
        /// Technical specification relating to the projection of a motion picture film.
        ProjectionCharacteristic = "projectionCharacteristic",
        /// Technical specification relating to the encoding of video images in a resource
        VideoCharacteristic = "videoCharacteristic",
        /// Technical specification relating to the digital encoding of text, image, audio, video, and other types of data in a resource.
        DigitalCharacteristic = "digitalCharacteristic",
        /// Equipment or system requirement beyond what is normal and obvious for the type of carrier or type of file, such as make and model of equipment or hardware, operating system, amount of memory, programming language, other necessary software, any plug-ins or peripherals required to play, view, or run the resource, etc.
        SystemRequirement = "systemRequirement",
        /// A method used to bind a published or unpublished resource,or other binding information.
        Binding = "binding",
        /// Numbering and dates of issues or items held.
        EnumerationAndChronology = "enumerationAndChronology",
        /// Entity holding the item or from which it is available.
        HeldBy = "heldBy",
        /// Specific place within the holding entity where the item is located or made available.
        Sublocation = "sublocation",
        /// Piece identifier, such as a call or other type of number.
        ShelfMark = "shelfMark",
        /// Electronic location from which the resource is available.
        ElectronicLocator = "electronicLocator",
        /// General statement of allowances and restrictions on access to a resource, including retention, reproduction, access, and lending.
        UsageAndAccessPolicy = "usageAndAccessPolicy",
        /// Information about the circumstances, e.g., source, date, method, under which the resource was directly acquired.
        ImmediateAcquisition = "immediateAcquisition",
        /// Associated resource
        AssociatedResource = "associatedResource",
        /// Associated resource and its relationship to the resource being described
        Relation = "relation",
        /// Type of relationship between resources
        Relationship = "relationship",
        /// Agent and its role in relation to the resource
        Contribution = "contribution",
        /// Function provided by a contributor, e.g., author, illustrator, etc.
        Role = "role",
        /// Relates a contribution to a dramatic role
        DramaticRole = "dramaticRole",
        /// Meant to establish a link from a description that was derived from, perhaps via copy, another description; example: X description/metadata was derived from Y description/metadata
        DerivedFrom = "derivedFrom",
        /// Rules used for the descriptive content of the resource description
        DescriptionConventions = "descriptionConventions",
        /// Language used for the metadata
        DescriptionLanguage = "descriptionLanguage",
        /// Indication of the program or process used to generate the description by application of a particular transformation
        GenerationProcess = "generationProcess",
        /// Agency that modified a description
        DescriptionModifier = "descriptionModifier",
        /// Indication of specific types of reviews that have been carried out on the description information
        DescriptionAuthentication = "descriptionAuthentication",
    }
}

term_enum! {
    /// `relatedTo` or one of the properties below it.
    pub enum ResourceProperty: sql_types::ResourceProperty {
        /// Any relationship between Work, Instance, Item, and Event resources
        RelatedTo = "relatedTo",
        /// Instance is related to described Work ; used to connect Works to Instances in the BIBFRAME structure
        HasInstance = "hasInstance",
        /// Work the Instance described instantiates or manifests; used to connect Instances to Works in the BIBFRAME structure
        InstanceOf = "instanceOf",
        /// Work or Hub that is an expression of a described Work or Hub; used to relate Works and/or Hubs under LRM/RDA guidelines or similar implementations
        HasExpression = "hasExpression",
        /// Work or Hub that the described Work or Hub is an expression of; used to connect Works and/or Hubs under LRM/RDA guidelines or similar implementations
        ExpressionOf = "expressionOf",
        /// Instance for which the described Item is an example
        ItemOf = "itemOf",
        /// Item which is an example of the described Instance
        HasItem = "hasItem",
        /// Work whose content is the described event
        EventContent = "eventContent",
        /// Event that is the content of the described work
        EventContentOf = "eventContentOf",
        /// Resource embodies the same content as the described resource
        HasEquivalent = "hasEquivalent",
        /// Resource that is included either physically or logically in the described resource
        HasPart = "hasPart",
        /// Resource in which the described resource is physically or logically contained
        PartOf = "partOf",
        /// Resource that accompanies the described resource
        AccompaniedBy = "accompaniedBy",
        /// Resource that adds to or is issued with the described resource
        Accompanies = "accompanies",
        /// A relationship which records that the described resource has a derivative resource
        HasDerivative = "hasDerivative",
        /// A relationship that records the fact that one resource is a derivative of another resource
        DerivativeOf = "derivativeOf",
        /// Resource that precedes the resource being described, e.g., is earlier in time or before in narrative
        PrecededBy = "precededBy",
        /// Resource that succeeds the resource being described, e.g., later in time or after in a narrative
        SucceededBy = "succeededBy",
        /// Resource that is referenced by the described resource
        References = "references",
        /// Resource that references the described resource
        ReferencedBy = "referencedBy",
        /// Resource that is issued on the same carrier as the resource being described
        IssuedWith = "issuedWith",
        /// Resource that is manifested in another physical carrier
        OtherPhysicalFormat = "otherPhysicalFormat",
        /// Resource that reproduces another Resource
        HasReproduction = "hasReproduction",
        /// Resource that is a reproduction of another Resource
        ReproductionOf = "reproductionOf",
        /// Resource that is a data source to which the described resource is related; may contain information about other files, printed sources, or collection procedures
        DataSource = "dataSource",
        /// Relation between a resource and the larger resource in which it has been issued; the title of the encompassing larger resource features on the part
        HasSeries = "hasSeries",
        /// Relation between a larger resource and the resources it encompasses, forming a series, the title of the larger resource appears on the parts
        SeriesOf = "seriesOf",
        /// Relation between a resource and the larger Series resource in which it has been issued; the larger Series resource is part of another overarching Series resource
        HasSubseries = "hasSubseries",
        /// Relation between a Series resource and the resources it encompasses, forming a Subseries; the Series resource itself has a relation with a larger resource, of which it is a part
        SubseriesOf = "subseriesOf",
        /// Resource that updates or otherwise complements the predominant resource
        Supplement = "supplement",
        /// Resource that is updated or otherwise complemented by the augmenting resource
        SupplementTo = "supplementTo",
        /// Relates one resource to another of which it is an arrangement of the first
        Arrangement = "arrangement",
        /// Relates an arrangement to the resource of which it is an arrangement.
        ArrangementOf = "arrangementOf",
        /// Resource that translates the text of the source entity into a language different from that of the original
        Translation = "translation",
        /// Resource that has been translated, i.e., the text is expressed in a language different from that of the original resource
        TranslationOf = "translationOf",
        /// Resource is the original version of which this resource is a reproduction
        OriginalVersion = "originalVersion",
        /// Original version of a resource
        OriginalVersionOf = "originalVersionOf",
        /// Resource has an accompanying index
        Index = "index",
        /// Index that accompanies a resource
        IndexOf = "indexOf",
        /// Resource has other available editions, for example simultaneously published language editions or reprints
        OtherEdition = "otherEdition",
        /// Relationship for archival, visual, and manuscript resources to a finding aid or similar control materials
        FindingAid = "findingAid",
        /// Finding aid or similar control materials for archival, visual, and manuscript resources
        FindingAidOf = "findingAidOf",
        /// Resource that spun off a part of its content to form a new resource
        SeparatedFrom = "separatedFrom",
        /// One of two or more resources resulting from the division of an earlier resource into separate resources
        SplitInto = "splitInto",
        /// Earlier resource whose content has been replaced by a later resource, usually because the later resource contains updated or new information
        ReplacementOf = "replacementOf",
        /// Later resource used in place of an earlier resource, usually because the later resource contains updated or new information
        ReplacedBy = "replacedBy",
        /// One of two or more resources which came together to form a new resource
        MergerOf = "mergerOf",
        /// One of two or more resources that come together to form a new resource
        MergedToForm = "mergedToForm",
        /// Resource that is continued by the content of a later resource under a new title
        Continues = "continues",
        /// Resource that split into two or more separate resources with new titles
        ContinuesInPart = "continuesInPart",
        /// Resource that has been incorporated into another resource
        Absorbed = "absorbed",
        /// Resource that incorporates another resource
        AbsorbedBy = "absorbedBy",
        /// Resource whose content continues an earlier resource under a new title
        ContinuedBy = "continuedBy",
        /// Resource part of whose content separated from an earlier resource to form a new resource
        ContinuedInPartBy = "continuedInPartBy",
    }
}

term_enum! {
    /// A property with a literal value, stored in `literal`.
    pub enum LiteralProperty: sql_types::LiteralProperty {
        /// Human-readable name of the resource (RDF Schema)
        Label = "rdfs:label",
        /// Main value of the resource, such as the digits of an ISBN (RDF)
        Value = "rdf:value",
        /// Qualifier of information, such as an addition to a title to make it unique or qualifying information associated with an identifier.
        Qualifier = "qualifier",
        /// Date designation associated with a resource or element of description, such as date of title variation; year a degree was awarded; date associated with the publication, printing, distribution, issue, release or production of a resource. May be date typed.
        Date = "date",
        /// Number associated with a measure of units, such as the number of units and/or subunits making up a resource.
        Count = "count",
        /// String of characters that serves as a code representing information.
        Code = "code",
        /// Part of a resource to which information applies.
        Part = "part",
        /// Title being addressed. Possible title component.
        MainTitle = "mainTitle",
        /// Word, character, or group of words and/or characters that contains the remainder of the title after the main title. Possible title component.
        Subtitle = "subtitle",
        /// Part or section enumeration of a title. Possible title component.
        PartNumber = "partNumber",
        /// Part or section name of a title. Possible title component.
        PartName = "partName",
        /// Type of title variation, e.g., acronym, cover, spine, earlier, later, series version.
        VariantType = "variantType",
        /// Date or date range associated with the creation of a Work.
        OriginDate = "originDate",
        /// Information about the history of a Work.
        HistoryOfWork = "historyOfWork",
        /// Specific role of instrument, such as alternate, doubling, solo, ensemble.
        InstrumentalType = "instrumentalType",
        /// Specific type of ensemble, such as orchestra, band, guitar ensemble.
        EnsembleType = "ensembleType",
        /// Specific type of voice group, such as chorus, solo.
        VoiceType = "voiceType",
        /// Numeric designation for musical works consecutively numbered in music reference sources.
        MusicSerialNumber = "musicSerialNumber",
        /// Numeric designation of a musical work assigned by a composer, publisher, or a musicologist.
        MusicOpusNumber = "musicOpusNumber",
        /// Numeric designation for a musical work as found in a thematic index for the composer.
        MusicThematicNumber = "musicThematicNumber",
        /// Pitch and mode for music.
        MusicKey = "musicKey",
        /// Date of legal work, or promulgation of a law, or signing of a treaty.
        LegalDate = "legalDate",
        /// Term or terms that identify works such as arranged for music, vulgate for religious work, etc.
        Version = "version",
        /// The date or date range during which the resource is accurate.
        ValidDate = "validDate",
        /// Characterization that epitomizes the primary content of a resource, e.g., field recording of birdsong; combined time series analysis and graph plotting system.
        NatureOfContent = "natureOfContent",
        /// Time period coverage of the content of the resource.
        TemporalCoverage = "temporalCoverage",
        /// Pattern of arrangement of materials within a unit.
        Pattern = "pattern",
        /// Hierarchical position of the described materials relative to other material from the same source.
        HierarchicalLevel = "hierarchicalLevel",
        /// Manner in which the resource is divided into smaller units.
        CollectionOrganization = "collectionOrganization",
        /// Degree for which author was a candidate.
        Degree = "degree",
        /// Information about the playing time, running time, etc. of a resource.
        Duration = "duration",
        /// System for identifying the location of a celestial object in the sky covered by the cartographic content of a resource using the angles of right ascension and declination.
        AscensionAndDeclination = "ascensionAndDeclination",
        /// Mathematical system for identifying the area covered by the cartographic content of a resource, expressed either by means of longitude and latitude on the surface of planets or by the angles of right ascension and declination for celestial cartographic content.
        Coordinates = "coordinates",
        /// One of two points of intersection of the ecliptic and the celestial equator, occupied by the sun when its declination is 0 degrees.
        Equinox = "equinox",
        /// Coordinate pairs that identify the closed non-intersecting boundary of the area contained within the G-polygon outer ring that is excluded.
        ExclusionGRing = "exclusionGRing",
        /// Coordinate pairs that identify the closed non-intersecting boundary of the area covered.
        OuterGRing = "outerGRing",
        /// Information in note form of credits for persons or organizations who have participated in the creation and/or production of the resource.
        Credits = "credits",
        /// Information on awards associated with the described resource.
        Awards = "awards",
        /// Relates a medium component to the number of hands required for performance
        NumberOfHands = "numberOfHands",
        /// Relates a work or instance to a phonogram copyright date for a work that is an audio recording
        PhonogramDate = "phonogramDate",
        /// Designates whether the classification number is from the standard or optional part of a schedule or table.
        SchedulePart = "schedulePart",
        /// Edition of the classification scheme, such as full, abridged or a number, when a classification scheme designates editions.
        Edition = "edition",
        /// Number attached to a classification string that indicates a particular item.
        ItemPortion = "itemPortion",
        /// Classification number (single class number or beginning number of a span) that indicates the subject by applying a formal system of coding and organizing resources.
        ClassificationPortion = "classificationPortion",
        /// Ending number of classification number span.
        SpanEnd = "spanEnd",
        /// Number of the table from which the classification number in a subdivision entry is taken, e.g., a DDC table.
        Table = "table",
        /// Sequence number or other identifier for an internal classification sub arrangement or add in a classification scheme.
        TableSeq = "tableSeq",
        /// Statement relating to any persons, families, or corporate bodies responsible for the creation of, or contributing to the content of a resource; usually transcribed.
        ResponsibilityStatement = "responsibilityStatement",
        /// Information identifying the edition or version of the resource and associated statements of responsibility for the edition; usually transcribed.
        EditionStatement = "editionStatement",
        /// Enumeration of the edition; usually transcribed.
        EditionEnumeration = "editionEnumeration",
        /// Statement relating to providers of a resource; usually transcribed.
        ProvisionActivityStatement = "provisionActivityStatement",
        /// Statement of the series the resource is in; usually transcribed; includes the ISSN if applicable.
        SeriesStatement = "seriesStatement",
        /// Series enumeration of the resource; usually transcribed.
        SeriesEnumeration = "seriesEnumeration",
        /// Statement of the subseries the resource is in; usually transcribed; includes the ISSN if applicable.
        SubseriesStatement = "subseriesStatement",
        /// Subseries enumeration of the resource; usually transcribed.
        SubseriesEnumeration = "subseriesEnumeration",
        /// Statement related to the distribution of the resources; usually transcribed.
        DistributionStatement = "distributionStatement",
        /// Statement related to the manufacture of the resources; usually transcribed.
        ManufactureStatement = "manufactureStatement",
        /// Statement related to the production of the resources; usually transcribed.
        ProductionStatement = "productionStatement",
        /// Statement related to the publication of the resources; usually transcribed.
        PublicationStatement = "publicationStatement",
        /// Citation to the resource preferred by its custodian of the resource.
        PreferredCitation = "preferredCitation",
        /// Beginning date of a resource and/or the sequential designations.
        FirstIssue = "firstIssue",
        /// Ending date of a resource and/or the sequential designations.
        LastIssue = "lastIssue",
        /// Date associated with a claim of protection under copyright or a similar regime.
        CopyrightDate = "copyrightDate",
        /// Information about the provenance, such as origin, ownership and custodial history (chain of custody), of a resource.
        CustodialHistory = "custodialHistory",
        /// Conditions under which the publisher, distributor, etc., will normally supply a resource, e.g., price of a resource.
        AcquisitionTerms = "acquisitionTerms",
        /// Measurements of the carrier or carriers and/or the container of a resource.
        Dimensions = "dimensions",
        /// Location in the holding agency where the item is shelved or stored.
        PhysicalLocation = "physicalLocation",
        /// Type of note.
        NoteType = "noteType",
        /// Date or date and time on which the metadata was modified
        ChangeDate = "changeDate",
        /// Date or date and time on which the original metadata first created
        CreationDate = "creationDate",
        /// Date of conversion of the metadata from another format
        GenerationDate = "generationDate",
    }
}

impl Class {
    /// The class directly above this one, if any.
    pub const fn parent(self) -> Option<Self> {
        match self {
            Self::Text => Some(Self::Work),
            Self::Cartography => Some(Self::Work),
            Self::Audio => Some(Self::Work),
            Self::NotatedMusic => Some(Self::Work),
            Self::NotatedMovement => Some(Self::Work),
            Self::Dataset => Some(Self::Work),
            Self::StillImage => Some(Self::Work),
            Self::MovingImage => Some(Self::Work),
            Self::Object => Some(Self::Work),
            Self::Multimedia => Some(Self::Work),
            Self::MixedMaterial => Some(Self::Work),
            Self::Print => Some(Self::Instance),
            Self::Manuscript => Some(Self::Work),
            Self::Archival => Some(Self::Instance),
            Self::Tactile => Some(Self::Instance),
            Self::Collection => Some(Self::Work),
            Self::Electronic => Some(Self::Instance),
            Self::Arrangement => Some(Self::Work),
            Self::MusicAudio => Some(Self::Audio),
            Self::NonMusicAudio => Some(Self::Audio),
            Self::Integrating => Some(Self::Work),
            Self::Kit => Some(Self::MixedMaterial),
            Self::Monograph => Some(Self::Work),
            Self::Serial => Some(Self::Work),
            Self::Series => Some(Self::Work),
            Self::Microform => Some(Self::Instance),
            Self::Person => Some(Self::Agent),
            Self::Family => Some(Self::Agent),
            Self::Organization => Some(Self::Agent),
            Self::Jurisdiction => Some(Self::Agent),
            Self::Meeting => Some(Self::Agent),
            Self::PrimaryContribution => Some(Self::Contribution),
            Self::VariantTitle => Some(Self::Title),
            Self::KeyTitle => Some(Self::VariantTitle),
            Self::AbbreviatedTitle => Some(Self::VariantTitle),
            Self::ParallelTitle => Some(Self::VariantTitle),
            Self::CollectiveTitle => Some(Self::VariantTitle),
            Self::TransliteratedTitle => Some(Self::VariantTitle),
            Self::MusicEnsemble => Some(Self::Ensemble),
            Self::OpusNumber => Some(Self::Identifier),
            Self::SerialNumber => Some(Self::Identifier),
            Self::ThematicCatalogNumber => Some(Self::Identifier),
            Self::VideogamePlatformId => Some(Self::Identifier),
            Self::Script => Some(Self::Notation),
            Self::MusicNotation => Some(Self::Notation),
            Self::TactileNotation => Some(Self::Notation),
            Self::MovementNotation => Some(Self::Notation),
            Self::ClassificationDdc => Some(Self::Classification),
            Self::ClassificationLcc => Some(Self::Classification),
            Self::ClassificationUdc => Some(Self::Classification),
            Self::ClassificationNlm => Some(Self::Classification),
            Self::ClassificationNal => Some(Self::Classification),
            Self::Distribution => Some(Self::ProvisionActivity),
            Self::Manufacture => Some(Self::ProvisionActivity),
            Self::Publication => Some(Self::ProvisionActivity),
            Self::Production => Some(Self::ProvisionActivity),
            Self::Modification => Some(Self::ProvisionActivity),
            Self::CaptureStorage => Some(Self::SoundCharacteristic),
            Self::BaseMaterial => Some(Self::Material),
            Self::AppliedMaterial => Some(Self::Material),
            Self::RecordingMethod => Some(Self::SoundCharacteristic),
            Self::RecordingMedium => Some(Self::SoundCharacteristic),
            Self::PlayingSpeed => Some(Self::SoundCharacteristic),
            Self::GrooveCharacteristic => Some(Self::SoundCharacteristic),
            Self::TrackConfig => Some(Self::SoundCharacteristic),
            Self::TapeConfig => Some(Self::SoundCharacteristic),
            Self::PlaybackChannels => Some(Self::SoundCharacteristic),
            Self::PlaybackCharacteristic => Some(Self::SoundCharacteristic),
            Self::PresentationFormat => Some(Self::ProjectionCharacteristic),
            Self::ProjectionSpeed => Some(Self::ProjectionCharacteristic),
            Self::VideoFormat => Some(Self::VideoCharacteristic),
            Self::BroadcastStandard => Some(Self::VideoCharacteristic),
            Self::FileType => Some(Self::DigitalCharacteristic),
            Self::EncodingFormat => Some(Self::DigitalCharacteristic),
            Self::FileSize => Some(Self::DigitalCharacteristic),
            Self::Resolution => Some(Self::DigitalCharacteristic),
            Self::RegionalEncoding => Some(Self::DigitalCharacteristic),
            Self::EncodedBitrate => Some(Self::DigitalCharacteristic),
            Self::CartographicDataType => Some(Self::DigitalCharacteristic),
            Self::CartographicObjectType => Some(Self::DigitalCharacteristic),
            Self::ObjectCount => Some(Self::DigitalCharacteristic),
            Self::Enumeration => Some(Self::EnumerationAndChronology),
            Self::Chronology => Some(Self::EnumerationAndChronology),
            Self::ShelfMark => Some(Self::Identifier),
            Self::ShelfMarkDdc => Some(Self::ShelfMark),
            Self::ShelfMarkLcc => Some(Self::ShelfMark),
            Self::ShelfMarkUdc => Some(Self::ShelfMark),
            Self::ShelfMarkNlm => Some(Self::ShelfMark),
            Self::AccessPolicy => Some(Self::UsageAndAccessPolicy),
            Self::UsePolicy => Some(Self::UsageAndAccessPolicy),
            Self::RetentionPolicy => Some(Self::UsageAndAccessPolicy),
            Self::AccessionNumber => Some(Self::Identifier),
            Self::Ansi => Some(Self::Identifier),
            Self::AudioIssueNumber => Some(Self::Identifier),
            Self::AudioTake => Some(Self::Identifier),
            Self::Barcode => Some(Self::Identifier),
            Self::Coden => Some(Self::Identifier),
            Self::CopyrightNumber => Some(Self::Identifier),
            Self::DissertationIdentifier => Some(Self::Identifier),
            Self::Doi => Some(Self::Identifier),
            Self::Ean => Some(Self::Identifier),
            Self::Eidr => Some(Self::Identifier),
            Self::Fingerprint => Some(Self::Identifier),
            Self::Gtin14Number => Some(Self::Identifier),
            Self::Hdl => Some(Self::Identifier),
            Self::Isan => Some(Self::Identifier),
            Self::Isbn => Some(Self::Identifier),
            Self::Ismn => Some(Self::Identifier),
            Self::Isni => Some(Self::Identifier),
            Self::Iso => Some(Self::Identifier),
            Self::Isrc => Some(Self::Identifier),
            Self::Issn => Some(Self::Identifier),
            Self::IssnL => Some(Self::Identifier),
            Self::Istc => Some(Self::Identifier),
            Self::Iswc => Some(Self::Identifier),
            Self::LcOverseasAcq => Some(Self::Identifier),
            Self::Lccn => Some(Self::Identifier),
            Self::Local => Some(Self::Identifier),
            Self::MatrixNumber => Some(Self::Identifier),
            Self::MusicDistributorNumber => Some(Self::Identifier),
            Self::MusicPlate => Some(Self::Identifier),
            Self::MusicPublisherNumber => Some(Self::Identifier),
            Self::Nbn => Some(Self::Identifier),
            Self::OclcNumber => Some(Self::Identifier),
            Self::PostalRegistration => Some(Self::Identifier),
            Self::PublisherNumber => Some(Self::Identifier),
            Self::ReportNumber => Some(Self::Identifier),
            Self::Sici => Some(Self::Identifier),
            Self::StockNumber => Some(Self::Identifier),
            Self::Strn => Some(Self::Identifier),
            Self::StudyNumber => Some(Self::Identifier),
            Self::Upc => Some(Self::Identifier),
            Self::Urn => Some(Self::Identifier),
            Self::VideoRecordingNumber => Some(Self::Identifier),
            _ => None,
        }
    }

    /// The table holding members of this class: that of its top-level ancestor.
    pub const fn class_table(self) -> &'static str {
        match self {
            Self::DescriptionLevel => "description_level",
            Self::Relationship => "relationship",
            Self::Work => "work",
            Self::Instance => "instance",
            Self::Item => "item",
            Self::Hub => "hub",
            Self::Text => "work",
            Self::Cartography => "work",
            Self::Audio => "work",
            Self::NotatedMusic => "work",
            Self::NotatedMovement => "work",
            Self::Dataset => "work",
            Self::StillImage => "work",
            Self::MovingImage => "work",
            Self::Object => "work",
            Self::Multimedia => "work",
            Self::MixedMaterial => "work",
            Self::Print => "instance",
            Self::Manuscript => "work",
            Self::Archival => "instance",
            Self::Tactile => "instance",
            Self::Collection => "work",
            Self::Electronic => "instance",
            Self::Arrangement => "work",
            Self::MusicAudio => "work",
            Self::NonMusicAudio => "work",
            Self::Integrating => "work",
            Self::Kit => "work",
            Self::Monograph => "work",
            Self::Serial => "work",
            Self::Series => "work",
            Self::Microform => "instance",
            Self::Note => "note",
            Self::Identifier => "identifier",
            Self::Unit => "unit",
            Self::Role => "role",
            Self::Source => "source",
            Self::Status => "status",
            Self::Relation => "relation",
            Self::Agent => "agent",
            Self::Person => "agent",
            Self::Family => "agent",
            Self::Organization => "agent",
            Self::Jurisdiction => "agent",
            Self::Meeting => "agent",
            Self::Topic => "topic",
            Self::Temporal => "temporal",
            Self::Place => "place",
            Self::Event => "event",
            Self::Contribution => "contribution",
            Self::PrimaryContribution => "contribution",
            Self::Content => "content",
            Self::Media => "media",
            Self::Carrier => "carrier",
            Self::GenreForm => "genre_form",
            Self::Title => "title",
            Self::VariantTitle => "title",
            Self::KeyTitle => "title",
            Self::AbbreviatedTitle => "title",
            Self::ParallelTitle => "title",
            Self::CollectiveTitle => "title",
            Self::TransliteratedTitle => "title",
            Self::Language => "language",
            Self::MusicMedium => "music_medium",
            Self::MusicInstrument => "music_instrument",
            Self::Ensemble => "ensemble",
            Self::MusicEnsemble => "ensemble",
            Self::MusicVoice => "music_voice",
            Self::OpusNumber => "identifier",
            Self::SerialNumber => "identifier",
            Self::ThematicCatalogNumber => "identifier",
            Self::VideogamePlatformId => "identifier",
            Self::GeographicCoverage => "geographic_coverage",
            Self::IntendedAudience => "intended_audience",
            Self::CollectionArrangement => "collection_arrangement",
            Self::Dissertation => "dissertation",
            Self::Summary => "summary",
            Self::Capture => "capture",
            Self::Notation => "notation",
            Self::ContentAccessibility => "content_accessibility",
            Self::Script => "notation",
            Self::MusicNotation => "notation",
            Self::TactileNotation => "notation",
            Self::MovementNotation => "notation",
            Self::Illustration => "illustration",
            Self::SupplementaryContent => "supplementary_content",
            Self::ColorContent => "color_content",
            Self::SoundContent => "sound_content",
            Self::AspectRatio => "aspect_ratio",
            Self::MusicFormat => "music_format",
            Self::Scale => "scale",
            Self::Cartographic => "cartographic",
            Self::Projection => "projection",
            Self::Classification => "classification",
            Self::ClassificationDdc => "classification",
            Self::ClassificationLcc => "classification",
            Self::ClassificationUdc => "classification",
            Self::ClassificationNlm => "classification",
            Self::ClassificationNal => "classification",
            Self::DramaticRole => "dramatic_role",
            Self::EnsembleSize => "ensemble_size",
            Self::KeyMode => "key_mode",
            Self::MediumComponent => "medium_component",
            Self::MediumComponentQualifier => "medium_component_qualifier",
            Self::MediumOfPerformance => "medium_of_performance",
            Self::Mode => "mode",
            Self::Tempo => "tempo",
            Self::Frequency => "frequency",
            Self::PubFrequency => "pub_frequency",
            Self::Issuance => "issuance",
            Self::ProvisionActivity => "provision_activity",
            Self::Distribution => "provision_activity",
            Self::Manufacture => "provision_activity",
            Self::Publication => "provision_activity",
            Self::Production => "provision_activity",
            Self::Modification => "provision_activity",
            Self::AcquisitionSource => "acquisition_source",
            Self::CopyrightRegistration => "copyright_registration",
            Self::CoverArt => "cover_art",
            Self::Review => "review",
            Self::TableOfContents => "table_of_contents",
            Self::Relief => "relief",
            Self::CaptureStorage => "sound_characteristic",
            Self::Extent => "extent",
            Self::Material => "material",
            Self::BaseMaterial => "material",
            Self::AppliedMaterial => "material",
            Self::Emulsion => "emulsion",
            Self::Mount => "mount",
            Self::ProductionMethod => "production_method",
            Self::Generation => "generation",
            Self::Layout => "layout",
            Self::BookFormat => "book_format",
            Self::FontSize => "font_size",
            Self::Polarity => "polarity",
            Self::ReductionRatio => "reduction_ratio",
            Self::Binding => "binding",
            Self::SoundCharacteristic => "sound_characteristic",
            Self::RecordingMethod => "sound_characteristic",
            Self::RecordingMedium => "sound_characteristic",
            Self::PlayingSpeed => "sound_characteristic",
            Self::GrooveCharacteristic => "sound_characteristic",
            Self::TrackConfig => "sound_characteristic",
            Self::TapeConfig => "sound_characteristic",
            Self::PlaybackChannels => "sound_characteristic",
            Self::PlaybackCharacteristic => "sound_characteristic",
            Self::ProjectionCharacteristic => "projection_characteristic",
            Self::PresentationFormat => "projection_characteristic",
            Self::ProjectionSpeed => "projection_characteristic",
            Self::VideoCharacteristic => "video_characteristic",
            Self::VideoFormat => "video_characteristic",
            Self::BroadcastStandard => "video_characteristic",
            Self::DigitalCharacteristic => "digital_characteristic",
            Self::FileType => "digital_characteristic",
            Self::EncodingFormat => "digital_characteristic",
            Self::FileSize => "digital_characteristic",
            Self::Resolution => "digital_characteristic",
            Self::RegionalEncoding => "digital_characteristic",
            Self::EncodedBitrate => "digital_characteristic",
            Self::CartographicDataType => "digital_characteristic",
            Self::CartographicObjectType => "digital_characteristic",
            Self::ObjectCount => "digital_characteristic",
            Self::SystemRequirement => "system_requirement",
            Self::EnumerationAndChronology => "enumeration_and_chronology",
            Self::Enumeration => "enumeration_and_chronology",
            Self::Chronology => "enumeration_and_chronology",
            Self::Sublocation => "sublocation",
            Self::ShelfMark => "identifier",
            Self::ShelfMarkDdc => "identifier",
            Self::ShelfMarkLcc => "identifier",
            Self::ShelfMarkUdc => "identifier",
            Self::ShelfMarkNlm => "identifier",
            Self::UsageAndAccessPolicy => "usage_and_access_policy",
            Self::AccessPolicy => "usage_and_access_policy",
            Self::UsePolicy => "usage_and_access_policy",
            Self::RetentionPolicy => "usage_and_access_policy",
            Self::ImmediateAcquisition => "immediate_acquisition",
            Self::AccessionNumber => "identifier",
            Self::Ansi => "identifier",
            Self::AudioIssueNumber => "identifier",
            Self::AudioTake => "identifier",
            Self::Barcode => "identifier",
            Self::Coden => "identifier",
            Self::CopyrightNumber => "identifier",
            Self::DissertationIdentifier => "identifier",
            Self::Doi => "identifier",
            Self::Ean => "identifier",
            Self::Eidr => "identifier",
            Self::Fingerprint => "identifier",
            Self::Gtin14Number => "identifier",
            Self::Hdl => "identifier",
            Self::Isan => "identifier",
            Self::Isbn => "identifier",
            Self::Ismn => "identifier",
            Self::Isni => "identifier",
            Self::Iso => "identifier",
            Self::Isrc => "identifier",
            Self::Issn => "identifier",
            Self::IssnL => "identifier",
            Self::Istc => "identifier",
            Self::Iswc => "identifier",
            Self::LcOverseasAcq => "identifier",
            Self::Lccn => "identifier",
            Self::Local => "identifier",
            Self::MatrixNumber => "identifier",
            Self::MusicDistributorNumber => "identifier",
            Self::MusicPlate => "identifier",
            Self::MusicPublisherNumber => "identifier",
            Self::Nbn => "identifier",
            Self::OclcNumber => "identifier",
            Self::PostalRegistration => "identifier",
            Self::PublisherNumber => "identifier",
            Self::ReportNumber => "identifier",
            Self::Sici => "identifier",
            Self::StockNumber => "identifier",
            Self::Strn => "identifier",
            Self::StudyNumber => "identifier",
            Self::Upc => "identifier",
            Self::Urn => "identifier",
            Self::VideoRecordingNumber => "identifier",
            Self::AdminMetadata => "admin_metadata",
            Self::DescriptionConventions => "description_conventions",
            Self::GenerationProcess => "generation_process",
            Self::DescriptionAuthentication => "description_authentication",
        }
    }
}

impl LinkProperty {
    /// The property's link table.
    pub const fn table(self) -> &'static str {
        match self {
            Self::DescriptionLevel => "admin_metadata_description_level",
            Self::IdentifiedBy => "resource_identified_by",
            Self::AdminMetadata => "resource_admin_metadata",
            Self::Place => "resource_place",
            Self::Agent => "resource_agent",
            Self::Unit => "resource_unit",
            Self::Assigner => "resource_assigner",
            Self::Source => "resource_source",
            Self::Note => "resource_note",
            Self::Status => "resource_status",
            Self::Language => "resource_language",
            Self::Content => "work_content",
            Self::Media => "resource_media",
            Self::Carrier => "instance_carrier",
            Self::GenreForm => "resource_genre_form",
            Self::Title => "resource_title",
            Self::OriginPlace => "resource_origin_place",
            Self::MusicMedium => "work_music_medium",
            Self::Instrument => "work_instrument",
            Self::Ensemble => "work_ensemble",
            Self::Voice => "work_voice",
            Self::GeographicCoverage => "resource_geographic_coverage",
            Self::IntendedAudience => "resource_intended_audience",
            Self::CollectionArrangement => "resource_collection_arrangement",
            Self::Dissertation => "resource_dissertation",
            Self::GrantingInstitution => "dissertation_granting_institution",
            Self::Summary => "resource_summary",
            Self::Capture => "resource_capture",
            Self::Notation => "resource_notation",
            Self::ContentAccessibility => "resource_content_accessibility",
            Self::IllustrativeContent => "resource_illustrative_content",
            Self::SupplementaryContent => "resource_supplementary_content",
            Self::ColorContent => "resource_color_content",
            Self::SoundContent => "resource_sound_content",
            Self::AspectRatio => "resource_aspect_ratio",
            Self::MusicFormat => "resource_music_format",
            Self::Scale => "resource_scale",
            Self::CartographicAttributes => "resource_cartographic_attributes",
            Self::Projection => "cartographic_projection",
            Self::EnsembleSize => "work_ensemble_size",
            Self::KeyMode => "resource_key_mode",
            Self::MediumComponent => "work_medium_component",
            Self::MediumComponentQualifier => "medium_component_medium_component_qualifier",
            Self::MediumOfPerformance => "resource_medium_of_performance",
            Self::Mode => "resource_mode",
            Self::Tempo => "resource_tempo",
            Self::UsesMediumOfPerformance => "work_uses_medium_of_performance",
            Self::Subject => "resource_subject",
            Self::Classification => "resource_classification",
            Self::PubFrequency => "resource_pub_frequency",
            Self::Frequency => "resource_frequency",
            Self::Issuance => "resource_issuance",
            Self::ProvisionActivity => "instance_provision_activity",
            Self::AcquisitionSource => "resource_acquisition_source",
            Self::CopyrightRegistration => "resource_copyright_registration",
            Self::CoverArt => "resource_cover_art",
            Self::Review => "resource_review",
            Self::TableOfContents => "resource_table_of_contents",
            Self::Relief => "instance_relief",
            Self::Extent => "resource_extent",
            Self::Material => "resource_material",
            Self::BaseMaterial => "resource_base_material",
            Self::AppliedMaterial => "resource_applied_material",
            Self::Emulsion => "instance_emulsion",
            Self::Mount => "instance_mount",
            Self::ProductionMethod => "instance_production_method",
            Self::Generation => "instance_generation",
            Self::Layout => "instance_layout",
            Self::BookFormat => "instance_book_format",
            Self::FontSize => "instance_font_size",
            Self::Polarity => "instance_polarity",
            Self::ReductionRatio => "instance_reduction_ratio",
            Self::SoundCharacteristic => "instance_sound_characteristic",
            Self::ProjectionCharacteristic => "instance_projection_characteristic",
            Self::VideoCharacteristic => "instance_video_characteristic",
            Self::DigitalCharacteristic => "instance_digital_characteristic",
            Self::SystemRequirement => "instance_system_requirement",
            Self::Binding => "instance_binding",
            Self::EnumerationAndChronology => "resource_enumeration_and_chronology",
            Self::HeldBy => "item_held_by",
            Self::Sublocation => "item_sublocation",
            Self::ShelfMark => "item_shelf_mark",
            Self::ElectronicLocator => "resource_electronic_locator",
            Self::UsageAndAccessPolicy => "resource_usage_and_access_policy",
            Self::ImmediateAcquisition => "resource_immediate_acquisition",
            Self::AssociatedResource => "relation_associated_resource",
            Self::Relation => "resource_relation",
            Self::Relationship => "relation_relationship",
            Self::Contribution => "resource_contribution",
            Self::Role => "contribution_role",
            Self::DramaticRole => "contribution_dramatic_role",
            Self::DerivedFrom => "admin_metadata_derived_from",
            Self::DescriptionConventions => "admin_metadata_description_conventions",
            Self::DescriptionLanguage => "admin_metadata_description_language",
            Self::GenerationProcess => "admin_metadata_generation_process",
            Self::DescriptionModifier => "admin_metadata_description_modifier",
            Self::DescriptionAuthentication => "admin_metadata_description_authentication",
        }
    }

    /// The class that subjects must belong to, if the ontology declares one.
    pub const fn domain(self) -> Option<Class> {
        match self {
            Self::DescriptionLevel => Some(Class::AdminMetadata),
            Self::Content => Some(Class::Work),
            Self::Carrier => Some(Class::Instance),
            Self::MusicMedium => Some(Class::Work),
            Self::Instrument => Some(Class::Work),
            Self::Ensemble => Some(Class::Work),
            Self::Voice => Some(Class::Work),
            Self::GrantingInstitution => Some(Class::Dissertation),
            Self::Projection => Some(Class::Cartographic),
            Self::EnsembleSize => Some(Class::Work),
            Self::MediumComponent => Some(Class::Work),
            Self::MediumComponentQualifier => Some(Class::MediumComponent),
            Self::UsesMediumOfPerformance => Some(Class::Work),
            Self::ProvisionActivity => Some(Class::Instance),
            Self::Relief => Some(Class::Instance),
            Self::Emulsion => Some(Class::Instance),
            Self::Mount => Some(Class::Instance),
            Self::ProductionMethod => Some(Class::Instance),
            Self::Generation => Some(Class::Instance),
            Self::Layout => Some(Class::Instance),
            Self::BookFormat => Some(Class::Instance),
            Self::FontSize => Some(Class::Instance),
            Self::Polarity => Some(Class::Instance),
            Self::ReductionRatio => Some(Class::Instance),
            Self::SoundCharacteristic => Some(Class::Instance),
            Self::ProjectionCharacteristic => Some(Class::Instance),
            Self::VideoCharacteristic => Some(Class::Instance),
            Self::DigitalCharacteristic => Some(Class::Instance),
            Self::SystemRequirement => Some(Class::Instance),
            Self::Binding => Some(Class::Instance),
            Self::HeldBy => Some(Class::Item),
            Self::Sublocation => Some(Class::Item),
            Self::ShelfMark => Some(Class::Item),
            Self::AssociatedResource => Some(Class::Relation),
            Self::Relationship => Some(Class::Relation),
            Self::Role => Some(Class::Contribution),
            Self::DramaticRole => Some(Class::Contribution),
            Self::DerivedFrom => Some(Class::AdminMetadata),
            Self::DescriptionConventions => Some(Class::AdminMetadata),
            Self::DescriptionLanguage => Some(Class::AdminMetadata),
            Self::GenerationProcess => Some(Class::AdminMetadata),
            Self::DescriptionModifier => Some(Class::AdminMetadata),
            Self::DescriptionAuthentication => Some(Class::AdminMetadata),
            _ => None,
        }
    }

    /// The class that objects must belong to, if the ontology declares one.
    pub const fn range(self) -> Option<Class> {
        match self {
            Self::DescriptionLevel => Some(Class::DescriptionLevel),
            Self::IdentifiedBy => Some(Class::Identifier),
            Self::AdminMetadata => Some(Class::AdminMetadata),
            Self::Unit => Some(Class::Unit),
            Self::Assigner => Some(Class::Agent),
            Self::Source => Some(Class::Source),
            Self::Note => Some(Class::Note),
            Self::Status => Some(Class::Status),
            Self::Title => Some(Class::Title),
            Self::MusicMedium => Some(Class::MusicMedium),
            Self::Instrument => Some(Class::MusicInstrument),
            Self::Ensemble => Some(Class::Ensemble),
            Self::Voice => Some(Class::MusicVoice),
            Self::CollectionArrangement => Some(Class::CollectionArrangement),
            Self::Dissertation => Some(Class::Dissertation),
            Self::Summary => Some(Class::Summary),
            Self::Capture => Some(Class::Capture),
            Self::Notation => Some(Class::Notation),
            Self::ContentAccessibility => Some(Class::ContentAccessibility),
            Self::IllustrativeContent => Some(Class::Illustration),
            Self::SupplementaryContent => Some(Class::SupplementaryContent),
            Self::ColorContent => Some(Class::ColorContent),
            Self::SoundContent => Some(Class::SoundContent),
            Self::AspectRatio => Some(Class::AspectRatio),
            Self::MusicFormat => Some(Class::MusicFormat),
            Self::Scale => Some(Class::Scale),
            Self::CartographicAttributes => Some(Class::Cartographic),
            Self::Projection => Some(Class::Projection),
            Self::EnsembleSize => Some(Class::EnsembleSize),
            Self::KeyMode => Some(Class::KeyMode),
            Self::MediumComponent => Some(Class::MediumComponent),
            Self::MediumComponentQualifier => Some(Class::MediumComponentQualifier),
            Self::MediumOfPerformance => Some(Class::MediumOfPerformance),
            Self::Mode => Some(Class::Mode),
            Self::Tempo => Some(Class::Tempo),
            Self::UsesMediumOfPerformance => Some(Class::MediumOfPerformance),
            Self::Classification => Some(Class::Classification),
            Self::PubFrequency => Some(Class::PubFrequency),
            Self::Frequency => Some(Class::Frequency),
            Self::Issuance => Some(Class::Issuance),
            Self::ProvisionActivity => Some(Class::ProvisionActivity),
            Self::CopyrightRegistration => Some(Class::CopyrightRegistration),
            Self::CoverArt => Some(Class::CoverArt),
            Self::Review => Some(Class::Review),
            Self::TableOfContents => Some(Class::TableOfContents),
            Self::Relief => Some(Class::Relief),
            Self::Extent => Some(Class::Extent),
            Self::Emulsion => Some(Class::Emulsion),
            Self::ProductionMethod => Some(Class::ProductionMethod),
            Self::Generation => Some(Class::Generation),
            Self::Layout => Some(Class::Layout),
            Self::BookFormat => Some(Class::BookFormat),
            Self::FontSize => Some(Class::FontSize),
            Self::Polarity => Some(Class::Polarity),
            Self::ReductionRatio => Some(Class::ReductionRatio),
            Self::SoundCharacteristic => Some(Class::SoundCharacteristic),
            Self::ProjectionCharacteristic => Some(Class::ProjectionCharacteristic),
            Self::VideoCharacteristic => Some(Class::VideoCharacteristic),
            Self::DigitalCharacteristic => Some(Class::DigitalCharacteristic),
            Self::SystemRequirement => Some(Class::SystemRequirement),
            Self::EnumerationAndChronology => Some(Class::EnumerationAndChronology),
            Self::Sublocation => Some(Class::Sublocation),
            Self::ShelfMark => Some(Class::ShelfMark),
            Self::UsageAndAccessPolicy => Some(Class::UsageAndAccessPolicy),
            Self::ImmediateAcquisition => Some(Class::ImmediateAcquisition),
            Self::Relation => Some(Class::Relation),
            Self::Relationship => Some(Class::Relationship),
            Self::Contribution => Some(Class::Contribution),
            Self::Role => Some(Class::Role),
            Self::DramaticRole => Some(Class::DramaticRole),
            Self::DescriptionConventions => Some(Class::DescriptionConventions),
            Self::DescriptionLanguage => Some(Class::Language),
            Self::GenerationProcess => Some(Class::GenerationProcess),
            Self::DescriptionAuthentication => Some(Class::DescriptionAuthentication),
            _ => None,
        }
    }

    /// The property directly above this one, if any. Each has its own table.
    pub const fn parent(self) -> Option<Self> {
        match self {
            Self::OriginPlace => Some(Self::Place),
            Self::BaseMaterial => Some(Self::Material),
            Self::AppliedMaterial => Some(Self::Material),
            _ => None,
        }
    }

    /// Name of the BIBFRAME property that reads this link backwards. It has no
    /// table: query this property's table by `object_id` instead.
    pub const fn inverse_name(self) -> Option<&'static str> {
        match self {
            Self::IdentifiedBy => Some("identifies"),
            Self::AdminMetadata => Some("adminMetadataFor"),
            Self::Agent => Some("agentOf"),
            Self::Note => Some("noteFor"),
            Self::Title => Some("titleOf"),
            Self::CollectionArrangement => Some("collectionArrangementOf"),
            Self::Subject => Some("subjectOf"),
            Self::Material => Some("materialOf"),
            Self::BaseMaterial => Some("baseMaterialOf"),
            Self::AppliedMaterial => Some("appliedMaterialOf"),
            Self::Contribution => Some("contributionOf"),
            _ => None,
        }
    }
}

impl LiteralProperty {
    /// The property directly above this one, if any.
    pub const fn parent(self) -> Option<Self> {
        match self {
            Self::OriginDate => Some(Self::Date),
            Self::LegalDate => Some(Self::Date),
            Self::ValidDate => Some(Self::Date),
            Self::PhonogramDate => Some(Self::Date),
            Self::CopyrightDate => Some(Self::Date),
            Self::ChangeDate => Some(Self::Date),
            Self::CreationDate => Some(Self::Date),
            Self::GenerationDate => Some(Self::Date),
            _ => None,
        }
    }

    /// The class that subjects must belong to, if the ontology declares one.
    pub const fn domain(self) -> Option<Class> {
        match self {
            Self::MainTitle => Some(Class::Title),
            Self::Subtitle => Some(Class::Title),
            Self::PartNumber => Some(Class::Title),
            Self::PartName => Some(Class::Title),
            Self::VariantType => Some(Class::VariantTitle),
            Self::OriginDate => Some(Class::Work),
            Self::HistoryOfWork => Some(Class::Work),
            Self::InstrumentalType => Some(Class::MusicInstrument),
            Self::EnsembleType => Some(Class::Ensemble),
            Self::VoiceType => Some(Class::MusicVoice),
            Self::MusicSerialNumber => Some(Class::Work),
            Self::MusicOpusNumber => Some(Class::Work),
            Self::MusicThematicNumber => Some(Class::Work),
            Self::MusicKey => Some(Class::Work),
            Self::LegalDate => Some(Class::Work),
            Self::Version => Some(Class::Work),
            Self::ValidDate => Some(Class::Work),
            Self::TemporalCoverage => Some(Class::Work),
            Self::Pattern => Some(Class::CollectionArrangement),
            Self::HierarchicalLevel => Some(Class::CollectionArrangement),
            Self::CollectionOrganization => Some(Class::CollectionArrangement),
            Self::Degree => Some(Class::Dissertation),
            Self::AscensionAndDeclination => Some(Class::Cartographic),
            Self::Coordinates => Some(Class::Cartographic),
            Self::Equinox => Some(Class::Cartographic),
            Self::ExclusionGRing => Some(Class::Cartographic),
            Self::OuterGRing => Some(Class::Cartographic),
            Self::NumberOfHands => Some(Class::MediumComponent),
            Self::SchedulePart => Some(Class::Classification),
            Self::Edition => Some(Class::Classification),
            Self::ItemPortion => Some(Class::Classification),
            Self::ClassificationPortion => Some(Class::Classification),
            Self::SpanEnd => Some(Class::Classification),
            Self::Table => Some(Class::Classification),
            Self::TableSeq => Some(Class::Classification),
            Self::ResponsibilityStatement => Some(Class::Instance),
            Self::EditionStatement => Some(Class::Instance),
            Self::EditionEnumeration => Some(Class::Instance),
            Self::ProvisionActivityStatement => Some(Class::Instance),
            Self::SeriesStatement => Some(Class::Instance),
            Self::SubseriesStatement => Some(Class::Instance),
            Self::SubseriesEnumeration => Some(Class::Instance),
            Self::DistributionStatement => Some(Class::Instance),
            Self::ManufactureStatement => Some(Class::Instance),
            Self::ProductionStatement => Some(Class::Instance),
            Self::PublicationStatement => Some(Class::Instance),
            Self::Dimensions => Some(Class::Instance),
            Self::PhysicalLocation => Some(Class::Item),
            Self::NoteType => Some(Class::Note),
            Self::ChangeDate => Some(Class::AdminMetadata),
            Self::CreationDate => Some(Class::AdminMetadata),
            Self::GenerationDate => Some(Class::AdminMetadata),
            _ => None,
        }
    }
}

impl ResourceProperty {
    /// The property directly above this one. Only `relatedTo` has none.
    pub const fn parent(self) -> Option<Self> {
        match self {
            Self::HasInstance => Some(Self::RelatedTo),
            Self::InstanceOf => Some(Self::RelatedTo),
            Self::HasExpression => Some(Self::RelatedTo),
            Self::ExpressionOf => Some(Self::RelatedTo),
            Self::ItemOf => Some(Self::RelatedTo),
            Self::HasItem => Some(Self::RelatedTo),
            Self::EventContent => Some(Self::RelatedTo),
            Self::EventContentOf => Some(Self::RelatedTo),
            Self::HasEquivalent => Some(Self::RelatedTo),
            Self::HasPart => Some(Self::RelatedTo),
            Self::PartOf => Some(Self::RelatedTo),
            Self::AccompaniedBy => Some(Self::RelatedTo),
            Self::Accompanies => Some(Self::RelatedTo),
            Self::HasDerivative => Some(Self::RelatedTo),
            Self::DerivativeOf => Some(Self::RelatedTo),
            Self::PrecededBy => Some(Self::RelatedTo),
            Self::SucceededBy => Some(Self::RelatedTo),
            Self::References => Some(Self::RelatedTo),
            Self::ReferencedBy => Some(Self::RelatedTo),
            Self::IssuedWith => Some(Self::Accompanies),
            Self::OtherPhysicalFormat => Some(Self::HasEquivalent),
            Self::HasReproduction => Some(Self::HasEquivalent),
            Self::ReproductionOf => Some(Self::HasEquivalent),
            Self::DataSource => Some(Self::RelatedTo),
            Self::HasSeries => Some(Self::PartOf),
            Self::SeriesOf => Some(Self::HasPart),
            Self::HasSubseries => Some(Self::PartOf),
            Self::SubseriesOf => Some(Self::HasPart),
            Self::Supplement => Some(Self::AccompaniedBy),
            Self::SupplementTo => Some(Self::Accompanies),
            Self::Arrangement => Some(Self::RelatedTo),
            Self::ArrangementOf => Some(Self::RelatedTo),
            Self::Translation => Some(Self::HasDerivative),
            Self::TranslationOf => Some(Self::DerivativeOf),
            Self::OriginalVersion => Some(Self::DerivativeOf),
            Self::OriginalVersionOf => Some(Self::HasDerivative),
            Self::Index => Some(Self::AccompaniedBy),
            Self::IndexOf => Some(Self::Accompanies),
            Self::OtherEdition => Some(Self::RelatedTo),
            Self::FindingAid => Some(Self::AccompaniedBy),
            Self::FindingAidOf => Some(Self::Accompanies),
            Self::SeparatedFrom => Some(Self::PrecededBy),
            Self::SplitInto => Some(Self::SucceededBy),
            Self::ReplacementOf => Some(Self::PrecededBy),
            Self::ReplacedBy => Some(Self::SucceededBy),
            Self::MergerOf => Some(Self::PrecededBy),
            Self::MergedToForm => Some(Self::SucceededBy),
            Self::Continues => Some(Self::PrecededBy),
            Self::ContinuesInPart => Some(Self::PrecededBy),
            Self::Absorbed => Some(Self::PrecededBy),
            Self::AbsorbedBy => Some(Self::SucceededBy),
            Self::ContinuedBy => Some(Self::SucceededBy),
            Self::ContinuedInPartBy => Some(Self::SucceededBy),
            _ => None,
        }
    }

    /// The property that reads the same statement backwards. A symmetric
    /// property is its own inverse.
    pub const fn inverse(self) -> Option<Self> {
        match self {
            Self::RelatedTo => Some(Self::RelatedTo),
            Self::HasInstance => Some(Self::InstanceOf),
            Self::InstanceOf => Some(Self::HasInstance),
            Self::HasExpression => Some(Self::ExpressionOf),
            Self::ExpressionOf => Some(Self::HasExpression),
            Self::ItemOf => Some(Self::HasItem),
            Self::HasItem => Some(Self::ItemOf),
            Self::EventContent => Some(Self::EventContentOf),
            Self::EventContentOf => Some(Self::EventContent),
            Self::HasEquivalent => Some(Self::HasEquivalent),
            Self::HasPart => Some(Self::PartOf),
            Self::PartOf => Some(Self::HasPart),
            Self::AccompaniedBy => Some(Self::Accompanies),
            Self::Accompanies => Some(Self::AccompaniedBy),
            Self::HasDerivative => Some(Self::DerivativeOf),
            Self::DerivativeOf => Some(Self::HasDerivative),
            Self::PrecededBy => Some(Self::SucceededBy),
            Self::SucceededBy => Some(Self::PrecededBy),
            Self::References => Some(Self::ReferencedBy),
            Self::ReferencedBy => Some(Self::References),
            Self::IssuedWith => Some(Self::IssuedWith),
            Self::OtherPhysicalFormat => Some(Self::OtherPhysicalFormat),
            Self::HasReproduction => Some(Self::ReproductionOf),
            Self::ReproductionOf => Some(Self::HasReproduction),
            Self::HasSeries => Some(Self::SeriesOf),
            Self::SeriesOf => Some(Self::HasSeries),
            Self::HasSubseries => Some(Self::SubseriesOf),
            Self::SubseriesOf => Some(Self::HasSubseries),
            Self::Supplement => Some(Self::SupplementTo),
            Self::SupplementTo => Some(Self::Supplement),
            Self::Arrangement => Some(Self::ArrangementOf),
            Self::ArrangementOf => Some(Self::Arrangement),
            Self::Translation => Some(Self::TranslationOf),
            Self::TranslationOf => Some(Self::Translation),
            Self::OriginalVersion => Some(Self::OriginalVersionOf),
            Self::OriginalVersionOf => Some(Self::OriginalVersion),
            Self::Index => Some(Self::IndexOf),
            Self::IndexOf => Some(Self::Index),
            Self::OtherEdition => Some(Self::OtherEdition),
            Self::FindingAid => Some(Self::FindingAidOf),
            Self::FindingAidOf => Some(Self::FindingAid),
            Self::SeparatedFrom => Some(Self::ContinuedInPartBy),
            Self::SplitInto => Some(Self::ContinuesInPart),
            Self::ReplacementOf => Some(Self::ReplacedBy),
            Self::ReplacedBy => Some(Self::ReplacementOf),
            Self::MergerOf => Some(Self::MergedToForm),
            Self::MergedToForm => Some(Self::MergerOf),
            Self::Continues => Some(Self::ContinuedBy),
            Self::ContinuesInPart => Some(Self::SplitInto),
            Self::Absorbed => Some(Self::AbsorbedBy),
            Self::AbsorbedBy => Some(Self::Absorbed),
            Self::ContinuedBy => Some(Self::Continues),
            Self::ContinuedInPartBy => Some(Self::SeparatedFrom),
            _ => None,
        }
    }

    /// The link table, for a property with a domain or range. A property and its
    /// inverse share one, whose rows read in the direction of whichever comes
    /// first in this enum. The rest are stored in `resource_relationship`.
    pub const fn link_table(self) -> Option<&'static str> {
        match self {
            Self::HasInstance => Some("work_has_instance"),
            Self::InstanceOf => Some("work_has_instance"),
            Self::ItemOf => Some("item_item_of"),
            Self::HasItem => Some("item_item_of"),
            Self::EventContent => Some("event_event_content"),
            Self::EventContentOf => Some("event_event_content"),
            Self::OtherPhysicalFormat => Some("resource_other_physical_format"),
            Self::HasReproduction => Some("instance_has_reproduction"),
            Self::ReproductionOf => Some("instance_has_reproduction"),
            Self::Arrangement => Some("work_arrangement"),
            Self::ArrangementOf => Some("work_arrangement"),
            _ => None,
        }
    }

    /// The class that subjects must belong to, if the ontology declares one.
    pub const fn domain(self) -> Option<Class> {
        match self {
            Self::HasInstance => Some(Class::Work),
            Self::InstanceOf => Some(Class::Instance),
            Self::ItemOf => Some(Class::Item),
            Self::HasItem => Some(Class::Instance),
            Self::EventContent => Some(Class::Event),
            Self::EventContentOf => Some(Class::Work),
            Self::HasReproduction => Some(Class::Instance),
            Self::ReproductionOf => Some(Class::Instance),
            Self::Arrangement => Some(Class::Work),
            Self::ArrangementOf => Some(Class::Work),
            _ => None,
        }
    }

    /// The class that objects must belong to, if the ontology declares one. For a
    /// symmetric property, either end may be the one that does.
    pub const fn range(self) -> Option<Class> {
        match self {
            Self::HasInstance => Some(Class::Instance),
            Self::InstanceOf => Some(Class::Work),
            Self::ItemOf => Some(Class::Instance),
            Self::HasItem => Some(Class::Item),
            Self::EventContent => Some(Class::Work),
            Self::EventContentOf => Some(Class::Event),
            Self::OtherPhysicalFormat => Some(Class::Instance),
            Self::HasReproduction => Some(Class::Instance),
            Self::ReproductionOf => Some(Class::Instance),
            Self::Arrangement => Some(Class::Work),
            Self::ArrangementOf => Some(Class::Work),
            _ => None,
        }
    }
}
