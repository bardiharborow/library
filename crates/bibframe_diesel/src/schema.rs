// @generated from ontology/bibframe-3.0.1.rdf by `cargo run -p bibframe_diesel_codegen`.

pub mod sql_types {
    #[derive(diesel::query_builder::QueryId, diesel::sql_types::SqlType)]
    #[diesel(postgres_type(name = "literal_property"))]
    pub struct LiteralProperty;

    #[derive(diesel::query_builder::QueryId, diesel::sql_types::SqlType)]
    #[diesel(postgres_type(name = "resource_property"))]
    pub struct ResourceProperty;
}

diesel::table! {
    resource (id) {
        id -> Int8,
        iri -> Nullable<Text>,
    }
}

diesel::table! {
    class (name) {
        name -> Text,
        parent -> Nullable<Text>,
        class_table -> Text,
        label -> Text,
        definition -> Text,
    }
}

diesel::table! {
    resource_class (resource_id, class) {
        resource_id -> Int8,
        class -> Text,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use super::sql_types::LiteralProperty;

    literal (id) {
        id -> Int8,
        resource_id -> Int8,
        property -> LiteralProperty,
        position -> Int4,
        value -> Text,
        language -> Nullable<Text>,
        datatype -> Nullable<Text>,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use super::sql_types::ResourceProperty;

    resource_relationship (subject_id, property, object_id) {
        subject_id -> Int8,
        property -> ResourceProperty,
        object_id -> Int8,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use super::sql_types::ResourceProperty;

    /// View of `resource_relationship` and `typed_relationship` together, showing
    /// each statement from both ends.
    resource_relationship_both (subject_id, property, object_id) {
        subject_id -> Int8,
        property -> ResourceProperty,
        object_id -> Int8,
    }
}

diesel::table! {
    use diesel::sql_types::*;
    use super::sql_types::ResourceProperty;

    /// View of the link tables for properties below `relatedTo`, as stored.
    typed_relationship (subject_id, property, object_id) {
        property -> ResourceProperty,
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// View of resources that `store::delete_orphans` would delete first.
    orphaned_resource (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// View of titles as columns.
    title_detail (resource_id, title_id) {
        resource_id -> Int8,
        title_id -> Int8,
        classes -> Array<Text>,
        main_title -> Nullable<Text>,
        subtitle -> Nullable<Text>,
        part_number -> Nullable<Text>,
        part_name -> Nullable<Text>,
        label -> Nullable<Text>,
    }
}

diesel::table! {
    /// View of identifiers as columns.
    identifier_detail (resource_id, identifier_id) {
        resource_id -> Int8,
        identifier_id -> Int8,
        classes -> Array<Text>,
        value -> Nullable<Text>,
        qualifier -> Nullable<Text>,
        sources -> Array<Text>,
        statuses -> Array<Text>,
    }
}

diesel::table! {
    /// View of contributions as columns, with a row for each agent.
    contribution_detail (resource_id, contribution_id) {
        resource_id -> Int8,
        contribution_id -> Int8,
        classes -> Array<Text>,
        agent_id -> Nullable<Int8>,
        agent_name -> Nullable<Text>,
        roles -> Array<Text>,
    }
}

diesel::table! {
    /// View of publication, printing, distribution and so on as columns.
    provision_activity_detail (resource_id, provision_activity_id) {
        resource_id -> Int8,
        provision_activity_id -> Int8,
        classes -> Array<Text>,
        date -> Nullable<Text>,
        places -> Array<Text>,
        agents -> Array<Text>,
    }
}

diesel::table! {
    /// View of every link table outside the `relatedTo` hierarchy together.
    resource_link (subject_id, property, object_id) {
        property -> Text,
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:DescriptionLevel`
    description_level (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Relationship`
    relationship (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Work`
    work (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Instance`
    instance (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Item`
    item (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Hub`
    hub (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Note`
    note (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Identifier`
    identifier (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Unit`
    unit (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Role`
    role (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Source`
    source (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Status`
    status (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Relation`
    relation (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Agent`
    agent (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Topic`
    topic (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Temporal`
    temporal (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Place`
    place (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Event`
    event (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Contribution`
    contribution (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Content`
    content (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Media`
    media (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Carrier`
    carrier (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:GenreForm`
    genre_form (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Title`
    title (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Language`
    language (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:MusicMedium`
    music_medium (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:MusicInstrument`
    music_instrument (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Ensemble`
    ensemble (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:MusicVoice`
    music_voice (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:GeographicCoverage`
    geographic_coverage (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:IntendedAudience`
    intended_audience (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:CollectionArrangement`
    collection_arrangement (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Dissertation`
    dissertation (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Summary`
    summary (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Capture`
    capture (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Notation`
    notation (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:ContentAccessibility`
    content_accessibility (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Illustration`
    illustration (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:SupplementaryContent`
    supplementary_content (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:ColorContent`
    color_content (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:SoundContent`
    sound_content (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:AspectRatio`
    aspect_ratio (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:MusicFormat`
    music_format (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Scale`
    scale (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Cartographic`
    cartographic (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Projection`
    projection (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Classification`
    classification (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:DramaticRole`
    dramatic_role (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:EnsembleSize`
    ensemble_size (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:KeyMode`
    key_mode (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:MediumComponent`
    medium_component (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:MediumComponentQualifier`
    medium_component_qualifier (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:MediumOfPerformance`
    medium_of_performance (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Mode`
    mode (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Tempo`
    tempo (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Frequency`
    frequency (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:PubFrequency`
    pub_frequency (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Issuance`
    issuance (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:ProvisionActivity`
    provision_activity (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:AcquisitionSource`
    acquisition_source (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:CopyrightRegistration`
    copyright_registration (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:CoverArt`
    cover_art (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Review`
    review (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:TableOfContents`
    table_of_contents (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Relief`
    relief (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Extent`
    extent (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Material`
    material (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Emulsion`
    emulsion (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Mount`
    mount (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:ProductionMethod`
    production_method (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Generation`
    generation (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Layout`
    layout (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:BookFormat`
    book_format (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:FontSize`
    font_size (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Polarity`
    polarity (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:ReductionRatio`
    reduction_ratio (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Binding`
    binding (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:SoundCharacteristic`
    sound_characteristic (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:ProjectionCharacteristic`
    projection_characteristic (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:VideoCharacteristic`
    video_characteristic (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:DigitalCharacteristic`
    digital_characteristic (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:SystemRequirement`
    system_requirement (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:EnumerationAndChronology`
    enumeration_and_chronology (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:Sublocation`
    sublocation (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:UsageAndAccessPolicy`
    usage_and_access_policy (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:ImmediateAcquisition`
    immediate_acquisition (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:AdminMetadata`
    admin_metadata (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:DescriptionConventions`
    description_conventions (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:GenerationProcess`
    generation_process (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:DescriptionAuthentication`
    description_authentication (id) {
        id -> Int8,
    }
}

diesel::table! {
    /// `bf:descriptionLevel`
    admin_metadata_description_level (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:identifiedBy`
    resource_identified_by (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:adminMetadata`
    resource_admin_metadata (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:place`
    resource_place (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:agent`
    resource_agent (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:unit`
    resource_unit (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:assigner`
    resource_assigner (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:source`
    resource_source (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:note`
    resource_note (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:status`
    resource_status (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:language`
    resource_language (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:content`
    work_content (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:media`
    resource_media (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:carrier`
    instance_carrier (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:genreForm`
    resource_genre_form (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:title`
    resource_title (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:originPlace`
    resource_origin_place (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:musicMedium`
    work_music_medium (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:instrument`
    work_instrument (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:ensemble`
    work_ensemble (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:voice`
    work_voice (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:geographicCoverage`
    resource_geographic_coverage (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:intendedAudience`
    resource_intended_audience (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:collectionArrangement`
    resource_collection_arrangement (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:dissertation`
    resource_dissertation (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:grantingInstitution`
    dissertation_granting_institution (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:summary`
    resource_summary (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:capture`
    resource_capture (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:notation`
    resource_notation (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:contentAccessibility`
    resource_content_accessibility (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:illustrativeContent`
    resource_illustrative_content (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:supplementaryContent`
    resource_supplementary_content (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:colorContent`
    resource_color_content (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:soundContent`
    resource_sound_content (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:aspectRatio`
    resource_aspect_ratio (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:musicFormat`
    resource_music_format (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:scale`
    resource_scale (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:cartographicAttributes`
    resource_cartographic_attributes (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:projection`
    cartographic_projection (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:ensembleSize`
    work_ensemble_size (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:keyMode`
    resource_key_mode (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:mediumComponent`
    work_medium_component (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:mediumComponentQualifier`
    medium_component_medium_component_qualifier (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:mediumOfPerformance`
    resource_medium_of_performance (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:mode`
    resource_mode (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:tempo`
    resource_tempo (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:usesMediumOfPerformance`
    work_uses_medium_of_performance (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:subject`
    resource_subject (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:classification`
    resource_classification (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:pubFrequency`
    resource_pub_frequency (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:frequency`
    resource_frequency (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:issuance`
    resource_issuance (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:provisionActivity`
    instance_provision_activity (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:acquisitionSource`
    resource_acquisition_source (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:copyrightRegistration`
    resource_copyright_registration (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:coverArt`
    resource_cover_art (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:review`
    resource_review (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:tableOfContents`
    resource_table_of_contents (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:relief`
    instance_relief (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:extent`
    resource_extent (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:material`
    resource_material (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:baseMaterial`
    resource_base_material (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:appliedMaterial`
    resource_applied_material (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:emulsion`
    instance_emulsion (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:mount`
    instance_mount (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:productionMethod`
    instance_production_method (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:generation`
    instance_generation (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:layout`
    instance_layout (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:bookFormat`
    instance_book_format (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:fontSize`
    instance_font_size (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:polarity`
    instance_polarity (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:reductionRatio`
    instance_reduction_ratio (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:soundCharacteristic`
    instance_sound_characteristic (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:projectionCharacteristic`
    instance_projection_characteristic (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:videoCharacteristic`
    instance_video_characteristic (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:digitalCharacteristic`
    instance_digital_characteristic (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:systemRequirement`
    instance_system_requirement (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:binding`
    instance_binding (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:enumerationAndChronology`
    resource_enumeration_and_chronology (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:heldBy`
    item_held_by (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:sublocation`
    item_sublocation (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:shelfMark`
    item_shelf_mark (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:electronicLocator`
    resource_electronic_locator (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:usageAndAccessPolicy`
    resource_usage_and_access_policy (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:immediateAcquisition`
    resource_immediate_acquisition (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:associatedResource`
    relation_associated_resource (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:relation`
    resource_relation (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:relationship`
    relation_relationship (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:contribution`
    resource_contribution (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:role`
    contribution_role (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:dramaticRole`
    contribution_dramatic_role (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:derivedFrom`
    admin_metadata_derived_from (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:descriptionConventions`
    admin_metadata_description_conventions (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:descriptionLanguage`
    admin_metadata_description_language (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:generationProcess`
    admin_metadata_generation_process (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:descriptionModifier`
    admin_metadata_description_modifier (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:descriptionAuthentication`
    admin_metadata_description_authentication (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:hasInstance`
    work_has_instance (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:itemOf`
    item_item_of (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:eventContent`
    event_event_content (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:otherPhysicalFormat`
    resource_other_physical_format (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:hasReproduction`
    instance_has_reproduction (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::table! {
    /// `bf:arrangement`
    work_arrangement (subject_id, object_id) {
        subject_id -> Int8,
        object_id -> Int8,
    }
}

diesel::joinable!(resource_class -> resource (resource_id));
diesel::joinable!(resource_class -> class (class));
diesel::joinable!(literal -> resource (resource_id));
diesel::joinable!(orphaned_resource -> resource (id));
diesel::joinable!(description_level -> resource (id));
diesel::joinable!(relationship -> resource (id));
diesel::joinable!(work -> resource (id));
diesel::joinable!(instance -> resource (id));
diesel::joinable!(item -> resource (id));
diesel::joinable!(hub -> resource (id));
diesel::joinable!(note -> resource (id));
diesel::joinable!(identifier -> resource (id));
diesel::joinable!(unit -> resource (id));
diesel::joinable!(role -> resource (id));
diesel::joinable!(source -> resource (id));
diesel::joinable!(status -> resource (id));
diesel::joinable!(relation -> resource (id));
diesel::joinable!(agent -> resource (id));
diesel::joinable!(topic -> resource (id));
diesel::joinable!(temporal -> resource (id));
diesel::joinable!(place -> resource (id));
diesel::joinable!(event -> resource (id));
diesel::joinable!(contribution -> resource (id));
diesel::joinable!(content -> resource (id));
diesel::joinable!(media -> resource (id));
diesel::joinable!(carrier -> resource (id));
diesel::joinable!(genre_form -> resource (id));
diesel::joinable!(title -> resource (id));
diesel::joinable!(language -> resource (id));
diesel::joinable!(music_medium -> resource (id));
diesel::joinable!(music_instrument -> resource (id));
diesel::joinable!(ensemble -> resource (id));
diesel::joinable!(music_voice -> resource (id));
diesel::joinable!(geographic_coverage -> resource (id));
diesel::joinable!(intended_audience -> resource (id));
diesel::joinable!(collection_arrangement -> resource (id));
diesel::joinable!(dissertation -> resource (id));
diesel::joinable!(summary -> resource (id));
diesel::joinable!(capture -> resource (id));
diesel::joinable!(notation -> resource (id));
diesel::joinable!(content_accessibility -> resource (id));
diesel::joinable!(illustration -> resource (id));
diesel::joinable!(supplementary_content -> resource (id));
diesel::joinable!(color_content -> resource (id));
diesel::joinable!(sound_content -> resource (id));
diesel::joinable!(aspect_ratio -> resource (id));
diesel::joinable!(music_format -> resource (id));
diesel::joinable!(scale -> resource (id));
diesel::joinable!(cartographic -> resource (id));
diesel::joinable!(projection -> resource (id));
diesel::joinable!(classification -> resource (id));
diesel::joinable!(dramatic_role -> resource (id));
diesel::joinable!(ensemble_size -> resource (id));
diesel::joinable!(key_mode -> resource (id));
diesel::joinable!(medium_component -> resource (id));
diesel::joinable!(medium_component_qualifier -> resource (id));
diesel::joinable!(medium_of_performance -> resource (id));
diesel::joinable!(mode -> resource (id));
diesel::joinable!(tempo -> resource (id));
diesel::joinable!(frequency -> resource (id));
diesel::joinable!(pub_frequency -> resource (id));
diesel::joinable!(issuance -> resource (id));
diesel::joinable!(provision_activity -> resource (id));
diesel::joinable!(acquisition_source -> resource (id));
diesel::joinable!(copyright_registration -> resource (id));
diesel::joinable!(cover_art -> resource (id));
diesel::joinable!(review -> resource (id));
diesel::joinable!(table_of_contents -> resource (id));
diesel::joinable!(relief -> resource (id));
diesel::joinable!(extent -> resource (id));
diesel::joinable!(material -> resource (id));
diesel::joinable!(emulsion -> resource (id));
diesel::joinable!(mount -> resource (id));
diesel::joinable!(production_method -> resource (id));
diesel::joinable!(generation -> resource (id));
diesel::joinable!(layout -> resource (id));
diesel::joinable!(book_format -> resource (id));
diesel::joinable!(font_size -> resource (id));
diesel::joinable!(polarity -> resource (id));
diesel::joinable!(reduction_ratio -> resource (id));
diesel::joinable!(binding -> resource (id));
diesel::joinable!(sound_characteristic -> resource (id));
diesel::joinable!(projection_characteristic -> resource (id));
diesel::joinable!(video_characteristic -> resource (id));
diesel::joinable!(digital_characteristic -> resource (id));
diesel::joinable!(system_requirement -> resource (id));
diesel::joinable!(enumeration_and_chronology -> resource (id));
diesel::joinable!(sublocation -> resource (id));
diesel::joinable!(usage_and_access_policy -> resource (id));
diesel::joinable!(immediate_acquisition -> resource (id));
diesel::joinable!(admin_metadata -> resource (id));
diesel::joinable!(description_conventions -> resource (id));
diesel::joinable!(generation_process -> resource (id));
diesel::joinable!(description_authentication -> resource (id));
diesel::joinable!(title_detail -> resource (resource_id));
diesel::joinable!(identifier_detail -> resource (resource_id));
diesel::joinable!(contribution_detail -> resource (resource_id));
diesel::joinable!(provision_activity_detail -> resource (resource_id));
diesel::joinable!(admin_metadata_description_level -> admin_metadata (subject_id));
diesel::joinable!(admin_metadata_description_level -> description_level (object_id));
diesel::joinable!(resource_identified_by -> resource (subject_id));
diesel::joinable!(resource_identified_by -> identifier (object_id));
diesel::joinable!(resource_admin_metadata -> resource (subject_id));
diesel::joinable!(resource_admin_metadata -> admin_metadata (object_id));
diesel::joinable!(resource_place -> resource (subject_id));
diesel::joinable!(resource_agent -> resource (subject_id));
diesel::joinable!(resource_unit -> resource (subject_id));
diesel::joinable!(resource_unit -> unit (object_id));
diesel::joinable!(resource_assigner -> resource (subject_id));
diesel::joinable!(resource_assigner -> agent (object_id));
diesel::joinable!(resource_source -> resource (subject_id));
diesel::joinable!(resource_source -> source (object_id));
diesel::joinable!(resource_note -> resource (subject_id));
diesel::joinable!(resource_note -> note (object_id));
diesel::joinable!(resource_status -> resource (subject_id));
diesel::joinable!(resource_status -> status (object_id));
diesel::joinable!(resource_language -> resource (subject_id));
diesel::joinable!(work_content -> work (subject_id));
diesel::joinable!(work_content -> resource (object_id));
diesel::joinable!(resource_media -> resource (subject_id));
diesel::joinable!(instance_carrier -> instance (subject_id));
diesel::joinable!(instance_carrier -> resource (object_id));
diesel::joinable!(resource_genre_form -> resource (subject_id));
diesel::joinable!(resource_title -> resource (subject_id));
diesel::joinable!(resource_title -> title (object_id));
diesel::joinable!(resource_origin_place -> resource (subject_id));
diesel::joinable!(work_music_medium -> work (subject_id));
diesel::joinable!(work_music_medium -> music_medium (object_id));
diesel::joinable!(work_instrument -> work (subject_id));
diesel::joinable!(work_instrument -> music_instrument (object_id));
diesel::joinable!(work_ensemble -> work (subject_id));
diesel::joinable!(work_ensemble -> ensemble (object_id));
diesel::joinable!(work_voice -> work (subject_id));
diesel::joinable!(work_voice -> music_voice (object_id));
diesel::joinable!(resource_geographic_coverage -> resource (subject_id));
diesel::joinable!(resource_intended_audience -> resource (subject_id));
diesel::joinable!(resource_collection_arrangement -> resource (subject_id));
diesel::joinable!(resource_collection_arrangement -> collection_arrangement (object_id));
diesel::joinable!(resource_dissertation -> resource (subject_id));
diesel::joinable!(resource_dissertation -> dissertation (object_id));
diesel::joinable!(dissertation_granting_institution -> dissertation (subject_id));
diesel::joinable!(dissertation_granting_institution -> resource (object_id));
diesel::joinable!(resource_summary -> resource (subject_id));
diesel::joinable!(resource_summary -> summary (object_id));
diesel::joinable!(resource_capture -> resource (subject_id));
diesel::joinable!(resource_capture -> capture (object_id));
diesel::joinable!(resource_notation -> resource (subject_id));
diesel::joinable!(resource_notation -> notation (object_id));
diesel::joinable!(resource_content_accessibility -> resource (subject_id));
diesel::joinable!(resource_content_accessibility -> content_accessibility (object_id));
diesel::joinable!(resource_illustrative_content -> resource (subject_id));
diesel::joinable!(resource_illustrative_content -> illustration (object_id));
diesel::joinable!(resource_supplementary_content -> resource (subject_id));
diesel::joinable!(resource_supplementary_content -> supplementary_content (object_id));
diesel::joinable!(resource_color_content -> resource (subject_id));
diesel::joinable!(resource_color_content -> color_content (object_id));
diesel::joinable!(resource_sound_content -> resource (subject_id));
diesel::joinable!(resource_sound_content -> sound_content (object_id));
diesel::joinable!(resource_aspect_ratio -> resource (subject_id));
diesel::joinable!(resource_aspect_ratio -> aspect_ratio (object_id));
diesel::joinable!(resource_music_format -> resource (subject_id));
diesel::joinable!(resource_music_format -> music_format (object_id));
diesel::joinable!(resource_scale -> resource (subject_id));
diesel::joinable!(resource_scale -> scale (object_id));
diesel::joinable!(resource_cartographic_attributes -> resource (subject_id));
diesel::joinable!(resource_cartographic_attributes -> cartographic (object_id));
diesel::joinable!(cartographic_projection -> cartographic (subject_id));
diesel::joinable!(cartographic_projection -> projection (object_id));
diesel::joinable!(work_ensemble_size -> work (subject_id));
diesel::joinable!(work_ensemble_size -> ensemble_size (object_id));
diesel::joinable!(resource_key_mode -> resource (subject_id));
diesel::joinable!(resource_key_mode -> key_mode (object_id));
diesel::joinable!(work_medium_component -> work (subject_id));
diesel::joinable!(work_medium_component -> medium_component (object_id));
diesel::joinable!(medium_component_medium_component_qualifier -> medium_component (subject_id));
diesel::joinable!(medium_component_medium_component_qualifier -> medium_component_qualifier (object_id));
diesel::joinable!(resource_medium_of_performance -> resource (subject_id));
diesel::joinable!(resource_medium_of_performance -> medium_of_performance (object_id));
diesel::joinable!(resource_mode -> resource (subject_id));
diesel::joinable!(resource_mode -> mode (object_id));
diesel::joinable!(resource_tempo -> resource (subject_id));
diesel::joinable!(resource_tempo -> tempo (object_id));
diesel::joinable!(work_uses_medium_of_performance -> work (subject_id));
diesel::joinable!(work_uses_medium_of_performance -> medium_of_performance (object_id));
diesel::joinable!(resource_subject -> resource (subject_id));
diesel::joinable!(resource_classification -> resource (subject_id));
diesel::joinable!(resource_classification -> classification (object_id));
diesel::joinable!(resource_pub_frequency -> resource (subject_id));
diesel::joinable!(resource_pub_frequency -> pub_frequency (object_id));
diesel::joinable!(resource_frequency -> resource (subject_id));
diesel::joinable!(resource_frequency -> frequency (object_id));
diesel::joinable!(resource_issuance -> resource (subject_id));
diesel::joinable!(resource_issuance -> issuance (object_id));
diesel::joinable!(instance_provision_activity -> instance (subject_id));
diesel::joinable!(instance_provision_activity -> provision_activity (object_id));
diesel::joinable!(resource_acquisition_source -> resource (subject_id));
diesel::joinable!(resource_copyright_registration -> resource (subject_id));
diesel::joinable!(resource_copyright_registration -> copyright_registration (object_id));
diesel::joinable!(resource_cover_art -> resource (subject_id));
diesel::joinable!(resource_cover_art -> cover_art (object_id));
diesel::joinable!(resource_review -> resource (subject_id));
diesel::joinable!(resource_review -> review (object_id));
diesel::joinable!(resource_table_of_contents -> resource (subject_id));
diesel::joinable!(resource_table_of_contents -> table_of_contents (object_id));
diesel::joinable!(instance_relief -> instance (subject_id));
diesel::joinable!(instance_relief -> relief (object_id));
diesel::joinable!(resource_extent -> resource (subject_id));
diesel::joinable!(resource_extent -> extent (object_id));
diesel::joinable!(resource_material -> resource (subject_id));
diesel::joinable!(resource_base_material -> resource (subject_id));
diesel::joinable!(resource_applied_material -> resource (subject_id));
diesel::joinable!(instance_emulsion -> instance (subject_id));
diesel::joinable!(instance_emulsion -> emulsion (object_id));
diesel::joinable!(instance_mount -> instance (subject_id));
diesel::joinable!(instance_mount -> resource (object_id));
diesel::joinable!(instance_production_method -> instance (subject_id));
diesel::joinable!(instance_production_method -> production_method (object_id));
diesel::joinable!(instance_generation -> instance (subject_id));
diesel::joinable!(instance_generation -> generation (object_id));
diesel::joinable!(instance_layout -> instance (subject_id));
diesel::joinable!(instance_layout -> layout (object_id));
diesel::joinable!(instance_book_format -> instance (subject_id));
diesel::joinable!(instance_book_format -> book_format (object_id));
diesel::joinable!(instance_font_size -> instance (subject_id));
diesel::joinable!(instance_font_size -> font_size (object_id));
diesel::joinable!(instance_polarity -> instance (subject_id));
diesel::joinable!(instance_polarity -> polarity (object_id));
diesel::joinable!(instance_reduction_ratio -> instance (subject_id));
diesel::joinable!(instance_reduction_ratio -> reduction_ratio (object_id));
diesel::joinable!(instance_sound_characteristic -> instance (subject_id));
diesel::joinable!(instance_sound_characteristic -> sound_characteristic (object_id));
diesel::joinable!(instance_projection_characteristic -> instance (subject_id));
diesel::joinable!(instance_projection_characteristic -> projection_characteristic (object_id));
diesel::joinable!(instance_video_characteristic -> instance (subject_id));
diesel::joinable!(instance_video_characteristic -> video_characteristic (object_id));
diesel::joinable!(instance_digital_characteristic -> instance (subject_id));
diesel::joinable!(instance_digital_characteristic -> digital_characteristic (object_id));
diesel::joinable!(instance_system_requirement -> instance (subject_id));
diesel::joinable!(instance_system_requirement -> system_requirement (object_id));
diesel::joinable!(instance_binding -> instance (subject_id));
diesel::joinable!(instance_binding -> resource (object_id));
diesel::joinable!(resource_enumeration_and_chronology -> resource (subject_id));
diesel::joinable!(resource_enumeration_and_chronology -> enumeration_and_chronology (object_id));
diesel::joinable!(item_held_by -> item (subject_id));
diesel::joinable!(item_held_by -> resource (object_id));
diesel::joinable!(item_sublocation -> item (subject_id));
diesel::joinable!(item_sublocation -> sublocation (object_id));
diesel::joinable!(item_shelf_mark -> item (subject_id));
diesel::joinable!(item_shelf_mark -> identifier (object_id));
diesel::joinable!(resource_electronic_locator -> resource (subject_id));
diesel::joinable!(resource_usage_and_access_policy -> resource (subject_id));
diesel::joinable!(resource_usage_and_access_policy -> usage_and_access_policy (object_id));
diesel::joinable!(resource_immediate_acquisition -> resource (subject_id));
diesel::joinable!(resource_immediate_acquisition -> immediate_acquisition (object_id));
diesel::joinable!(relation_associated_resource -> relation (subject_id));
diesel::joinable!(relation_associated_resource -> resource (object_id));
diesel::joinable!(resource_relation -> resource (subject_id));
diesel::joinable!(resource_relation -> relation (object_id));
diesel::joinable!(relation_relationship -> relation (subject_id));
diesel::joinable!(relation_relationship -> relationship (object_id));
diesel::joinable!(resource_contribution -> resource (subject_id));
diesel::joinable!(resource_contribution -> contribution (object_id));
diesel::joinable!(contribution_role -> contribution (subject_id));
diesel::joinable!(contribution_role -> role (object_id));
diesel::joinable!(contribution_dramatic_role -> contribution (subject_id));
diesel::joinable!(contribution_dramatic_role -> dramatic_role (object_id));
diesel::joinable!(admin_metadata_derived_from -> admin_metadata (subject_id));
diesel::joinable!(admin_metadata_derived_from -> resource (object_id));
diesel::joinable!(admin_metadata_description_conventions -> admin_metadata (subject_id));
diesel::joinable!(admin_metadata_description_conventions -> description_conventions (object_id));
diesel::joinable!(admin_metadata_description_language -> admin_metadata (subject_id));
diesel::joinable!(admin_metadata_description_language -> language (object_id));
diesel::joinable!(admin_metadata_generation_process -> admin_metadata (subject_id));
diesel::joinable!(admin_metadata_generation_process -> generation_process (object_id));
diesel::joinable!(admin_metadata_description_modifier -> admin_metadata (subject_id));
diesel::joinable!(admin_metadata_description_modifier -> resource (object_id));
diesel::joinable!(admin_metadata_description_authentication -> admin_metadata (subject_id));
diesel::joinable!(admin_metadata_description_authentication -> description_authentication (object_id));
diesel::joinable!(work_has_instance -> work (subject_id));
diesel::joinable!(work_has_instance -> instance (object_id));
diesel::joinable!(item_item_of -> item (subject_id));
diesel::joinable!(item_item_of -> instance (object_id));
diesel::joinable!(event_event_content -> event (subject_id));
diesel::joinable!(event_event_content -> work (object_id));
diesel::joinable!(resource_other_physical_format -> resource (subject_id));
diesel::joinable!(resource_other_physical_format -> instance (object_id));
diesel::joinable!(instance_has_reproduction -> instance (subject_id));
diesel::joinable!(work_arrangement -> work (subject_id));

// Each pair is listed once: Diesel's all-tables form grows with the square of the
// table count.
diesel::allow_tables_to_appear_in_same_query!(acquisition_source, literal);
diesel::allow_tables_to_appear_in_same_query!(acquisition_source, resource);
diesel::allow_tables_to_appear_in_same_query!(acquisition_source, resource_class);
diesel::allow_tables_to_appear_in_same_query!(acquisition_source, resource_link);
diesel::allow_tables_to_appear_in_same_query!(acquisition_source, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata, admin_metadata_derived_from);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata,
    admin_metadata_description_authentication
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata,
    admin_metadata_description_conventions
);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata, admin_metadata_description_language);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata, admin_metadata_description_level);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata, admin_metadata_description_modifier);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata, admin_metadata_generation_process);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata, description_authentication);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata, description_conventions);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata, description_level);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata, generation_process);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata, language);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata, literal);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata, resource);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata, resource_admin_metadata);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata, resource_class);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata, resource_link);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_derived_from,
    admin_metadata_description_authentication
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_derived_from,
    admin_metadata_description_conventions
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_derived_from,
    admin_metadata_description_language
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_derived_from,
    admin_metadata_description_level
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_derived_from,
    admin_metadata_description_modifier
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_derived_from,
    admin_metadata_generation_process
);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_derived_from, hub);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_derived_from, instance);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_derived_from, item);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_derived_from, literal);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_derived_from, resource);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_derived_from, resource_admin_metadata);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_derived_from, resource_class);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_derived_from, resource_link);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_derived_from,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_derived_from, work);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_authentication,
    admin_metadata_description_conventions
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_authentication,
    admin_metadata_description_language
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_authentication,
    admin_metadata_description_level
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_authentication,
    admin_metadata_description_modifier
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_authentication,
    admin_metadata_generation_process
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_authentication,
    description_authentication
);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_authentication, literal);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_authentication, resource);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_authentication,
    resource_admin_metadata
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_authentication,
    resource_agent
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_authentication,
    resource_assigner
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_authentication,
    resource_class
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_authentication,
    resource_link
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_authentication,
    resource_note
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_authentication,
    resource_place
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_authentication,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_authentication,
    resource_source
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_authentication,
    resource_status
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_conventions,
    admin_metadata_description_language
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_conventions,
    admin_metadata_description_level
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_conventions,
    admin_metadata_description_modifier
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_conventions,
    admin_metadata_generation_process
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_conventions,
    description_conventions
);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_conventions, literal);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_conventions, resource);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_conventions,
    resource_admin_metadata
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_conventions,
    resource_agent
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_conventions,
    resource_assigner
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_conventions,
    resource_class
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_conventions,
    resource_link
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_conventions,
    resource_note
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_conventions,
    resource_place
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_conventions,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_conventions,
    resource_source
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_conventions,
    resource_status
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_language,
    admin_metadata_description_level
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_language,
    admin_metadata_description_modifier
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_language,
    admin_metadata_generation_process
);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_language, language);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_language, literal);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_language, resource);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_language,
    resource_admin_metadata
);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_language, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_language,
    resource_assigner
);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_language, resource_class);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_language, resource_link);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_language, resource_note);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_language, resource_place);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_language,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_language, resource_source);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_language, resource_status);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_level,
    admin_metadata_description_modifier
);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_level,
    admin_metadata_generation_process
);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_level, description_level);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_level, literal);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_level, resource);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_level,
    resource_admin_metadata
);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_level, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_level, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_level, resource_class);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_level, resource_link);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_level, resource_note);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_level, resource_place);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_level,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_level, resource_source);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_level, resource_status);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_modifier,
    admin_metadata_generation_process
);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_modifier, hub);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_modifier, instance);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_modifier, item);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_modifier, literal);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_modifier, resource);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_modifier,
    resource_admin_metadata
);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_modifier, resource_class);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_modifier, resource_link);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_description_modifier,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_description_modifier, work);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_generation_process,
    generation_process
);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_generation_process, literal);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_generation_process, resource);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_generation_process,
    resource_admin_metadata
);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_generation_process, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_generation_process, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_generation_process, resource_class);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_generation_process, resource_link);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_generation_process, resource_note);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_generation_process, resource_place);
diesel::allow_tables_to_appear_in_same_query!(
    admin_metadata_generation_process,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_generation_process, resource_source);
diesel::allow_tables_to_appear_in_same_query!(admin_metadata_generation_process, resource_status);
diesel::allow_tables_to_appear_in_same_query!(agent, literal);
diesel::allow_tables_to_appear_in_same_query!(agent, resource);
diesel::allow_tables_to_appear_in_same_query!(agent, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(agent, resource_class);
diesel::allow_tables_to_appear_in_same_query!(agent, resource_link);
diesel::allow_tables_to_appear_in_same_query!(agent, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(aspect_ratio, literal);
diesel::allow_tables_to_appear_in_same_query!(aspect_ratio, resource);
diesel::allow_tables_to_appear_in_same_query!(aspect_ratio, resource_aspect_ratio);
diesel::allow_tables_to_appear_in_same_query!(aspect_ratio, resource_class);
diesel::allow_tables_to_appear_in_same_query!(aspect_ratio, resource_link);
diesel::allow_tables_to_appear_in_same_query!(aspect_ratio, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(binding, literal);
diesel::allow_tables_to_appear_in_same_query!(binding, resource);
diesel::allow_tables_to_appear_in_same_query!(binding, resource_class);
diesel::allow_tables_to_appear_in_same_query!(binding, resource_link);
diesel::allow_tables_to_appear_in_same_query!(binding, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(book_format, instance);
diesel::allow_tables_to_appear_in_same_query!(book_format, instance_book_format);
diesel::allow_tables_to_appear_in_same_query!(book_format, literal);
diesel::allow_tables_to_appear_in_same_query!(book_format, resource);
diesel::allow_tables_to_appear_in_same_query!(book_format, resource_class);
diesel::allow_tables_to_appear_in_same_query!(book_format, resource_link);
diesel::allow_tables_to_appear_in_same_query!(book_format, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(capture, literal);
diesel::allow_tables_to_appear_in_same_query!(capture, resource);
diesel::allow_tables_to_appear_in_same_query!(capture, resource_capture);
diesel::allow_tables_to_appear_in_same_query!(capture, resource_class);
diesel::allow_tables_to_appear_in_same_query!(capture, resource_link);
diesel::allow_tables_to_appear_in_same_query!(capture, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(carrier, literal);
diesel::allow_tables_to_appear_in_same_query!(carrier, resource);
diesel::allow_tables_to_appear_in_same_query!(carrier, resource_class);
diesel::allow_tables_to_appear_in_same_query!(carrier, resource_link);
diesel::allow_tables_to_appear_in_same_query!(carrier, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(cartographic, cartographic_projection);
diesel::allow_tables_to_appear_in_same_query!(cartographic, literal);
diesel::allow_tables_to_appear_in_same_query!(cartographic, projection);
diesel::allow_tables_to_appear_in_same_query!(cartographic, resource);
diesel::allow_tables_to_appear_in_same_query!(cartographic, resource_cartographic_attributes);
diesel::allow_tables_to_appear_in_same_query!(cartographic, resource_class);
diesel::allow_tables_to_appear_in_same_query!(cartographic, resource_link);
diesel::allow_tables_to_appear_in_same_query!(cartographic, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(cartographic_projection, literal);
diesel::allow_tables_to_appear_in_same_query!(cartographic_projection, projection);
diesel::allow_tables_to_appear_in_same_query!(cartographic_projection, resource);
diesel::allow_tables_to_appear_in_same_query!(cartographic_projection, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(cartographic_projection, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(
    cartographic_projection,
    resource_cartographic_attributes
);
diesel::allow_tables_to_appear_in_same_query!(cartographic_projection, resource_class);
diesel::allow_tables_to_appear_in_same_query!(cartographic_projection, resource_link);
diesel::allow_tables_to_appear_in_same_query!(cartographic_projection, resource_note);
diesel::allow_tables_to_appear_in_same_query!(cartographic_projection, resource_place);
diesel::allow_tables_to_appear_in_same_query!(cartographic_projection, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(cartographic_projection, resource_source);
diesel::allow_tables_to_appear_in_same_query!(cartographic_projection, resource_status);
diesel::allow_tables_to_appear_in_same_query!(class, literal);
diesel::allow_tables_to_appear_in_same_query!(class, resource);
diesel::allow_tables_to_appear_in_same_query!(class, resource_class);
diesel::allow_tables_to_appear_in_same_query!(class, resource_link);
diesel::allow_tables_to_appear_in_same_query!(class, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(classification, literal);
diesel::allow_tables_to_appear_in_same_query!(classification, resource);
diesel::allow_tables_to_appear_in_same_query!(classification, resource_class);
diesel::allow_tables_to_appear_in_same_query!(classification, resource_classification);
diesel::allow_tables_to_appear_in_same_query!(classification, resource_link);
diesel::allow_tables_to_appear_in_same_query!(classification, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(collection_arrangement, literal);
diesel::allow_tables_to_appear_in_same_query!(collection_arrangement, resource);
diesel::allow_tables_to_appear_in_same_query!(collection_arrangement, resource_class);
diesel::allow_tables_to_appear_in_same_query!(
    collection_arrangement,
    resource_collection_arrangement
);
diesel::allow_tables_to_appear_in_same_query!(collection_arrangement, resource_link);
diesel::allow_tables_to_appear_in_same_query!(collection_arrangement, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(color_content, literal);
diesel::allow_tables_to_appear_in_same_query!(color_content, resource);
diesel::allow_tables_to_appear_in_same_query!(color_content, resource_class);
diesel::allow_tables_to_appear_in_same_query!(color_content, resource_color_content);
diesel::allow_tables_to_appear_in_same_query!(color_content, resource_link);
diesel::allow_tables_to_appear_in_same_query!(color_content, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(content, literal);
diesel::allow_tables_to_appear_in_same_query!(content, resource);
diesel::allow_tables_to_appear_in_same_query!(content, resource_class);
diesel::allow_tables_to_appear_in_same_query!(content, resource_link);
diesel::allow_tables_to_appear_in_same_query!(content, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(content_accessibility, literal);
diesel::allow_tables_to_appear_in_same_query!(content_accessibility, resource);
diesel::allow_tables_to_appear_in_same_query!(content_accessibility, resource_class);
diesel::allow_tables_to_appear_in_same_query!(
    content_accessibility,
    resource_content_accessibility
);
diesel::allow_tables_to_appear_in_same_query!(content_accessibility, resource_link);
diesel::allow_tables_to_appear_in_same_query!(content_accessibility, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(contribution, contribution_dramatic_role);
diesel::allow_tables_to_appear_in_same_query!(contribution, contribution_role);
diesel::allow_tables_to_appear_in_same_query!(contribution, dramatic_role);
diesel::allow_tables_to_appear_in_same_query!(contribution, literal);
diesel::allow_tables_to_appear_in_same_query!(contribution, resource);
diesel::allow_tables_to_appear_in_same_query!(contribution, resource_class);
diesel::allow_tables_to_appear_in_same_query!(contribution, resource_contribution);
diesel::allow_tables_to_appear_in_same_query!(contribution, resource_link);
diesel::allow_tables_to_appear_in_same_query!(contribution, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(contribution, role);
diesel::allow_tables_to_appear_in_same_query!(contribution_detail, event_event_content);
diesel::allow_tables_to_appear_in_same_query!(contribution_detail, hub);
diesel::allow_tables_to_appear_in_same_query!(contribution_detail, identifier_detail);
diesel::allow_tables_to_appear_in_same_query!(contribution_detail, instance);
diesel::allow_tables_to_appear_in_same_query!(contribution_detail, instance_has_reproduction);
diesel::allow_tables_to_appear_in_same_query!(contribution_detail, item);
diesel::allow_tables_to_appear_in_same_query!(contribution_detail, item_item_of);
diesel::allow_tables_to_appear_in_same_query!(contribution_detail, literal);
diesel::allow_tables_to_appear_in_same_query!(contribution_detail, provision_activity_detail);
diesel::allow_tables_to_appear_in_same_query!(contribution_detail, resource);
diesel::allow_tables_to_appear_in_same_query!(contribution_detail, resource_class);
diesel::allow_tables_to_appear_in_same_query!(contribution_detail, resource_link);
diesel::allow_tables_to_appear_in_same_query!(contribution_detail, resource_other_physical_format);
diesel::allow_tables_to_appear_in_same_query!(contribution_detail, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(contribution_detail, title_detail);
diesel::allow_tables_to_appear_in_same_query!(contribution_detail, work);
diesel::allow_tables_to_appear_in_same_query!(contribution_detail, work_arrangement);
diesel::allow_tables_to_appear_in_same_query!(contribution_detail, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(contribution_dramatic_role, contribution_role);
diesel::allow_tables_to_appear_in_same_query!(contribution_dramatic_role, dramatic_role);
diesel::allow_tables_to_appear_in_same_query!(contribution_dramatic_role, literal);
diesel::allow_tables_to_appear_in_same_query!(contribution_dramatic_role, resource);
diesel::allow_tables_to_appear_in_same_query!(contribution_dramatic_role, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(contribution_dramatic_role, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(contribution_dramatic_role, resource_class);
diesel::allow_tables_to_appear_in_same_query!(contribution_dramatic_role, resource_contribution);
diesel::allow_tables_to_appear_in_same_query!(contribution_dramatic_role, resource_link);
diesel::allow_tables_to_appear_in_same_query!(contribution_dramatic_role, resource_note);
diesel::allow_tables_to_appear_in_same_query!(contribution_dramatic_role, resource_place);
diesel::allow_tables_to_appear_in_same_query!(
    contribution_dramatic_role,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(contribution_dramatic_role, resource_source);
diesel::allow_tables_to_appear_in_same_query!(contribution_dramatic_role, resource_status);
diesel::allow_tables_to_appear_in_same_query!(contribution_role, literal);
diesel::allow_tables_to_appear_in_same_query!(contribution_role, resource);
diesel::allow_tables_to_appear_in_same_query!(contribution_role, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(contribution_role, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(contribution_role, resource_class);
diesel::allow_tables_to_appear_in_same_query!(contribution_role, resource_contribution);
diesel::allow_tables_to_appear_in_same_query!(contribution_role, resource_link);
diesel::allow_tables_to_appear_in_same_query!(contribution_role, resource_note);
diesel::allow_tables_to_appear_in_same_query!(contribution_role, resource_place);
diesel::allow_tables_to_appear_in_same_query!(contribution_role, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(contribution_role, resource_source);
diesel::allow_tables_to_appear_in_same_query!(contribution_role, resource_status);
diesel::allow_tables_to_appear_in_same_query!(contribution_role, role);
diesel::allow_tables_to_appear_in_same_query!(copyright_registration, literal);
diesel::allow_tables_to_appear_in_same_query!(copyright_registration, resource);
diesel::allow_tables_to_appear_in_same_query!(copyright_registration, resource_class);
diesel::allow_tables_to_appear_in_same_query!(
    copyright_registration,
    resource_copyright_registration
);
diesel::allow_tables_to_appear_in_same_query!(copyright_registration, resource_link);
diesel::allow_tables_to_appear_in_same_query!(copyright_registration, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(cover_art, literal);
diesel::allow_tables_to_appear_in_same_query!(cover_art, resource);
diesel::allow_tables_to_appear_in_same_query!(cover_art, resource_class);
diesel::allow_tables_to_appear_in_same_query!(cover_art, resource_cover_art);
diesel::allow_tables_to_appear_in_same_query!(cover_art, resource_link);
diesel::allow_tables_to_appear_in_same_query!(cover_art, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(description_authentication, literal);
diesel::allow_tables_to_appear_in_same_query!(description_authentication, resource);
diesel::allow_tables_to_appear_in_same_query!(description_authentication, resource_class);
diesel::allow_tables_to_appear_in_same_query!(description_authentication, resource_link);
diesel::allow_tables_to_appear_in_same_query!(
    description_authentication,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(description_conventions, literal);
diesel::allow_tables_to_appear_in_same_query!(description_conventions, resource);
diesel::allow_tables_to_appear_in_same_query!(description_conventions, resource_class);
diesel::allow_tables_to_appear_in_same_query!(description_conventions, resource_link);
diesel::allow_tables_to_appear_in_same_query!(description_conventions, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(description_level, literal);
diesel::allow_tables_to_appear_in_same_query!(description_level, resource);
diesel::allow_tables_to_appear_in_same_query!(description_level, resource_class);
diesel::allow_tables_to_appear_in_same_query!(description_level, resource_link);
diesel::allow_tables_to_appear_in_same_query!(description_level, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(digital_characteristic, instance);
diesel::allow_tables_to_appear_in_same_query!(
    digital_characteristic,
    instance_digital_characteristic
);
diesel::allow_tables_to_appear_in_same_query!(digital_characteristic, literal);
diesel::allow_tables_to_appear_in_same_query!(digital_characteristic, resource);
diesel::allow_tables_to_appear_in_same_query!(digital_characteristic, resource_class);
diesel::allow_tables_to_appear_in_same_query!(digital_characteristic, resource_link);
diesel::allow_tables_to_appear_in_same_query!(digital_characteristic, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(dissertation, dissertation_granting_institution);
diesel::allow_tables_to_appear_in_same_query!(dissertation, literal);
diesel::allow_tables_to_appear_in_same_query!(dissertation, resource);
diesel::allow_tables_to_appear_in_same_query!(dissertation, resource_class);
diesel::allow_tables_to_appear_in_same_query!(dissertation, resource_dissertation);
diesel::allow_tables_to_appear_in_same_query!(dissertation, resource_link);
diesel::allow_tables_to_appear_in_same_query!(dissertation, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(dissertation_granting_institution, hub);
diesel::allow_tables_to_appear_in_same_query!(dissertation_granting_institution, instance);
diesel::allow_tables_to_appear_in_same_query!(dissertation_granting_institution, item);
diesel::allow_tables_to_appear_in_same_query!(dissertation_granting_institution, literal);
diesel::allow_tables_to_appear_in_same_query!(dissertation_granting_institution, resource);
diesel::allow_tables_to_appear_in_same_query!(dissertation_granting_institution, resource_class);
diesel::allow_tables_to_appear_in_same_query!(
    dissertation_granting_institution,
    resource_dissertation
);
diesel::allow_tables_to_appear_in_same_query!(dissertation_granting_institution, resource_link);
diesel::allow_tables_to_appear_in_same_query!(
    dissertation_granting_institution,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(dissertation_granting_institution, work);
diesel::allow_tables_to_appear_in_same_query!(dramatic_role, literal);
diesel::allow_tables_to_appear_in_same_query!(dramatic_role, resource);
diesel::allow_tables_to_appear_in_same_query!(dramatic_role, resource_class);
diesel::allow_tables_to_appear_in_same_query!(dramatic_role, resource_link);
diesel::allow_tables_to_appear_in_same_query!(dramatic_role, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(emulsion, instance);
diesel::allow_tables_to_appear_in_same_query!(emulsion, instance_emulsion);
diesel::allow_tables_to_appear_in_same_query!(emulsion, literal);
diesel::allow_tables_to_appear_in_same_query!(emulsion, resource);
diesel::allow_tables_to_appear_in_same_query!(emulsion, resource_class);
diesel::allow_tables_to_appear_in_same_query!(emulsion, resource_link);
diesel::allow_tables_to_appear_in_same_query!(emulsion, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(ensemble, literal);
diesel::allow_tables_to_appear_in_same_query!(ensemble, resource);
diesel::allow_tables_to_appear_in_same_query!(ensemble, resource_class);
diesel::allow_tables_to_appear_in_same_query!(ensemble, resource_link);
diesel::allow_tables_to_appear_in_same_query!(ensemble, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(ensemble, work);
diesel::allow_tables_to_appear_in_same_query!(ensemble, work_ensemble);
diesel::allow_tables_to_appear_in_same_query!(ensemble_size, literal);
diesel::allow_tables_to_appear_in_same_query!(ensemble_size, resource);
diesel::allow_tables_to_appear_in_same_query!(ensemble_size, resource_class);
diesel::allow_tables_to_appear_in_same_query!(ensemble_size, resource_link);
diesel::allow_tables_to_appear_in_same_query!(ensemble_size, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(ensemble_size, work);
diesel::allow_tables_to_appear_in_same_query!(ensemble_size, work_ensemble_size);
diesel::allow_tables_to_appear_in_same_query!(enumeration_and_chronology, literal);
diesel::allow_tables_to_appear_in_same_query!(enumeration_and_chronology, resource);
diesel::allow_tables_to_appear_in_same_query!(enumeration_and_chronology, resource_class);
diesel::allow_tables_to_appear_in_same_query!(
    enumeration_and_chronology,
    resource_enumeration_and_chronology
);
diesel::allow_tables_to_appear_in_same_query!(enumeration_and_chronology, resource_link);
diesel::allow_tables_to_appear_in_same_query!(
    enumeration_and_chronology,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(event, event_event_content);
diesel::allow_tables_to_appear_in_same_query!(event, literal);
diesel::allow_tables_to_appear_in_same_query!(event, resource);
diesel::allow_tables_to_appear_in_same_query!(event, resource_class);
diesel::allow_tables_to_appear_in_same_query!(event, resource_link);
diesel::allow_tables_to_appear_in_same_query!(event, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(event, work);
diesel::allow_tables_to_appear_in_same_query!(event_event_content, identifier_detail);
diesel::allow_tables_to_appear_in_same_query!(event_event_content, instance_has_reproduction);
diesel::allow_tables_to_appear_in_same_query!(event_event_content, item_item_of);
diesel::allow_tables_to_appear_in_same_query!(event_event_content, literal);
diesel::allow_tables_to_appear_in_same_query!(event_event_content, provision_activity_detail);
diesel::allow_tables_to_appear_in_same_query!(event_event_content, resource);
diesel::allow_tables_to_appear_in_same_query!(event_event_content, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(event_event_content, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(event_event_content, resource_class);
diesel::allow_tables_to_appear_in_same_query!(event_event_content, resource_link);
diesel::allow_tables_to_appear_in_same_query!(event_event_content, resource_note);
diesel::allow_tables_to_appear_in_same_query!(event_event_content, resource_other_physical_format);
diesel::allow_tables_to_appear_in_same_query!(event_event_content, resource_place);
diesel::allow_tables_to_appear_in_same_query!(event_event_content, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(event_event_content, resource_source);
diesel::allow_tables_to_appear_in_same_query!(event_event_content, resource_status);
diesel::allow_tables_to_appear_in_same_query!(event_event_content, title_detail);
diesel::allow_tables_to_appear_in_same_query!(event_event_content, work);
diesel::allow_tables_to_appear_in_same_query!(event_event_content, work_arrangement);
diesel::allow_tables_to_appear_in_same_query!(event_event_content, work_content);
diesel::allow_tables_to_appear_in_same_query!(event_event_content, work_ensemble);
diesel::allow_tables_to_appear_in_same_query!(event_event_content, work_ensemble_size);
diesel::allow_tables_to_appear_in_same_query!(event_event_content, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(event_event_content, work_instrument);
diesel::allow_tables_to_appear_in_same_query!(event_event_content, work_medium_component);
diesel::allow_tables_to_appear_in_same_query!(event_event_content, work_music_medium);
diesel::allow_tables_to_appear_in_same_query!(event_event_content, work_uses_medium_of_performance);
diesel::allow_tables_to_appear_in_same_query!(event_event_content, work_voice);
diesel::allow_tables_to_appear_in_same_query!(extent, literal);
diesel::allow_tables_to_appear_in_same_query!(extent, resource);
diesel::allow_tables_to_appear_in_same_query!(extent, resource_class);
diesel::allow_tables_to_appear_in_same_query!(extent, resource_extent);
diesel::allow_tables_to_appear_in_same_query!(extent, resource_link);
diesel::allow_tables_to_appear_in_same_query!(extent, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(font_size, instance);
diesel::allow_tables_to_appear_in_same_query!(font_size, instance_font_size);
diesel::allow_tables_to_appear_in_same_query!(font_size, literal);
diesel::allow_tables_to_appear_in_same_query!(font_size, resource);
diesel::allow_tables_to_appear_in_same_query!(font_size, resource_class);
diesel::allow_tables_to_appear_in_same_query!(font_size, resource_link);
diesel::allow_tables_to_appear_in_same_query!(font_size, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(frequency, literal);
diesel::allow_tables_to_appear_in_same_query!(frequency, resource);
diesel::allow_tables_to_appear_in_same_query!(frequency, resource_class);
diesel::allow_tables_to_appear_in_same_query!(frequency, resource_frequency);
diesel::allow_tables_to_appear_in_same_query!(frequency, resource_link);
diesel::allow_tables_to_appear_in_same_query!(frequency, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(generation, instance);
diesel::allow_tables_to_appear_in_same_query!(generation, instance_generation);
diesel::allow_tables_to_appear_in_same_query!(generation, literal);
diesel::allow_tables_to_appear_in_same_query!(generation, resource);
diesel::allow_tables_to_appear_in_same_query!(generation, resource_class);
diesel::allow_tables_to_appear_in_same_query!(generation, resource_link);
diesel::allow_tables_to_appear_in_same_query!(generation, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(generation_process, literal);
diesel::allow_tables_to_appear_in_same_query!(generation_process, resource);
diesel::allow_tables_to_appear_in_same_query!(generation_process, resource_class);
diesel::allow_tables_to_appear_in_same_query!(generation_process, resource_link);
diesel::allow_tables_to_appear_in_same_query!(generation_process, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(genre_form, literal);
diesel::allow_tables_to_appear_in_same_query!(genre_form, resource);
diesel::allow_tables_to_appear_in_same_query!(genre_form, resource_class);
diesel::allow_tables_to_appear_in_same_query!(genre_form, resource_link);
diesel::allow_tables_to_appear_in_same_query!(genre_form, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(geographic_coverage, literal);
diesel::allow_tables_to_appear_in_same_query!(geographic_coverage, resource);
diesel::allow_tables_to_appear_in_same_query!(geographic_coverage, resource_class);
diesel::allow_tables_to_appear_in_same_query!(geographic_coverage, resource_link);
diesel::allow_tables_to_appear_in_same_query!(geographic_coverage, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(hub, identifier_detail);
diesel::allow_tables_to_appear_in_same_query!(hub, instance_binding);
diesel::allow_tables_to_appear_in_same_query!(hub, instance_carrier);
diesel::allow_tables_to_appear_in_same_query!(hub, instance_mount);
diesel::allow_tables_to_appear_in_same_query!(hub, item_held_by);
diesel::allow_tables_to_appear_in_same_query!(hub, literal);
diesel::allow_tables_to_appear_in_same_query!(hub, provision_activity_detail);
diesel::allow_tables_to_appear_in_same_query!(hub, relation_associated_resource);
diesel::allow_tables_to_appear_in_same_query!(hub, resource);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_acquisition_source);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_admin_metadata);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_applied_material);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_aspect_ratio);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_base_material);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_capture);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_cartographic_attributes);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_class);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_classification);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_collection_arrangement);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_color_content);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_content_accessibility);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_contribution);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_copyright_registration);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_cover_art);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_dissertation);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_electronic_locator);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_enumeration_and_chronology);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_extent);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_frequency);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_genre_form);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_geographic_coverage);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_identified_by);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_illustrative_content);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_immediate_acquisition);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_intended_audience);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_issuance);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_key_mode);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_language);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_link);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_material);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_media);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_medium_of_performance);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_mode);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_music_format);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_notation);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_note);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_origin_place);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_other_physical_format);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_place);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_pub_frequency);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_relation);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_review);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_scale);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_sound_content);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_source);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_status);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_subject);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_summary);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_supplementary_content);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_table_of_contents);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_tempo);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_title);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_unit);
diesel::allow_tables_to_appear_in_same_query!(hub, resource_usage_and_access_policy);
diesel::allow_tables_to_appear_in_same_query!(hub, title_detail);
diesel::allow_tables_to_appear_in_same_query!(hub, work_content);
diesel::allow_tables_to_appear_in_same_query!(identifier, item);
diesel::allow_tables_to_appear_in_same_query!(identifier, item_shelf_mark);
diesel::allow_tables_to_appear_in_same_query!(identifier, literal);
diesel::allow_tables_to_appear_in_same_query!(identifier, resource);
diesel::allow_tables_to_appear_in_same_query!(identifier, resource_class);
diesel::allow_tables_to_appear_in_same_query!(identifier, resource_identified_by);
diesel::allow_tables_to_appear_in_same_query!(identifier, resource_link);
diesel::allow_tables_to_appear_in_same_query!(identifier, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(identifier_detail, instance);
diesel::allow_tables_to_appear_in_same_query!(identifier_detail, instance_has_reproduction);
diesel::allow_tables_to_appear_in_same_query!(identifier_detail, item);
diesel::allow_tables_to_appear_in_same_query!(identifier_detail, item_item_of);
diesel::allow_tables_to_appear_in_same_query!(identifier_detail, literal);
diesel::allow_tables_to_appear_in_same_query!(identifier_detail, provision_activity_detail);
diesel::allow_tables_to_appear_in_same_query!(identifier_detail, resource);
diesel::allow_tables_to_appear_in_same_query!(identifier_detail, resource_class);
diesel::allow_tables_to_appear_in_same_query!(identifier_detail, resource_link);
diesel::allow_tables_to_appear_in_same_query!(identifier_detail, resource_other_physical_format);
diesel::allow_tables_to_appear_in_same_query!(identifier_detail, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(identifier_detail, title_detail);
diesel::allow_tables_to_appear_in_same_query!(identifier_detail, work);
diesel::allow_tables_to_appear_in_same_query!(identifier_detail, work_arrangement);
diesel::allow_tables_to_appear_in_same_query!(identifier_detail, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(illustration, literal);
diesel::allow_tables_to_appear_in_same_query!(illustration, resource);
diesel::allow_tables_to_appear_in_same_query!(illustration, resource_class);
diesel::allow_tables_to_appear_in_same_query!(illustration, resource_illustrative_content);
diesel::allow_tables_to_appear_in_same_query!(illustration, resource_link);
diesel::allow_tables_to_appear_in_same_query!(illustration, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(immediate_acquisition, literal);
diesel::allow_tables_to_appear_in_same_query!(immediate_acquisition, resource);
diesel::allow_tables_to_appear_in_same_query!(immediate_acquisition, resource_class);
diesel::allow_tables_to_appear_in_same_query!(
    immediate_acquisition,
    resource_immediate_acquisition
);
diesel::allow_tables_to_appear_in_same_query!(immediate_acquisition, resource_link);
diesel::allow_tables_to_appear_in_same_query!(immediate_acquisition, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(instance, instance_binding);
diesel::allow_tables_to_appear_in_same_query!(instance, instance_book_format);
diesel::allow_tables_to_appear_in_same_query!(instance, instance_carrier);
diesel::allow_tables_to_appear_in_same_query!(instance, instance_digital_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance, instance_emulsion);
diesel::allow_tables_to_appear_in_same_query!(instance, instance_font_size);
diesel::allow_tables_to_appear_in_same_query!(instance, instance_generation);
diesel::allow_tables_to_appear_in_same_query!(instance, instance_has_reproduction);
diesel::allow_tables_to_appear_in_same_query!(instance, instance_layout);
diesel::allow_tables_to_appear_in_same_query!(instance, instance_mount);
diesel::allow_tables_to_appear_in_same_query!(instance, instance_polarity);
diesel::allow_tables_to_appear_in_same_query!(instance, instance_production_method);
diesel::allow_tables_to_appear_in_same_query!(instance, instance_projection_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance, instance_provision_activity);
diesel::allow_tables_to_appear_in_same_query!(instance, instance_reduction_ratio);
diesel::allow_tables_to_appear_in_same_query!(instance, instance_relief);
diesel::allow_tables_to_appear_in_same_query!(instance, instance_sound_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance, instance_system_requirement);
diesel::allow_tables_to_appear_in_same_query!(instance, instance_video_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance, item);
diesel::allow_tables_to_appear_in_same_query!(instance, item_held_by);
diesel::allow_tables_to_appear_in_same_query!(instance, item_item_of);
diesel::allow_tables_to_appear_in_same_query!(instance, layout);
diesel::allow_tables_to_appear_in_same_query!(instance, literal);
diesel::allow_tables_to_appear_in_same_query!(instance, polarity);
diesel::allow_tables_to_appear_in_same_query!(instance, production_method);
diesel::allow_tables_to_appear_in_same_query!(instance, projection_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance, provision_activity);
diesel::allow_tables_to_appear_in_same_query!(instance, provision_activity_detail);
diesel::allow_tables_to_appear_in_same_query!(instance, reduction_ratio);
diesel::allow_tables_to_appear_in_same_query!(instance, relation_associated_resource);
diesel::allow_tables_to_appear_in_same_query!(instance, relief);
diesel::allow_tables_to_appear_in_same_query!(instance, resource);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_acquisition_source);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_admin_metadata);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_applied_material);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_aspect_ratio);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_base_material);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_capture);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_cartographic_attributes);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_class);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_classification);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_collection_arrangement);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_color_content);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_content_accessibility);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_contribution);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_copyright_registration);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_cover_art);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_dissertation);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_electronic_locator);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_enumeration_and_chronology);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_extent);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_frequency);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_genre_form);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_geographic_coverage);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_identified_by);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_illustrative_content);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_immediate_acquisition);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_intended_audience);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_issuance);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_key_mode);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_language);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_link);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_material);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_media);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_medium_of_performance);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_mode);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_music_format);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_notation);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_note);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_origin_place);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_other_physical_format);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_place);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_pub_frequency);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_relation);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_review);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_scale);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_sound_content);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_source);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_status);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_subject);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_summary);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_supplementary_content);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_table_of_contents);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_tempo);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_title);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_unit);
diesel::allow_tables_to_appear_in_same_query!(instance, resource_usage_and_access_policy);
diesel::allow_tables_to_appear_in_same_query!(instance, sound_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance, system_requirement);
diesel::allow_tables_to_appear_in_same_query!(instance, title_detail);
diesel::allow_tables_to_appear_in_same_query!(instance, video_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance, work);
diesel::allow_tables_to_appear_in_same_query!(instance, work_content);
diesel::allow_tables_to_appear_in_same_query!(instance, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(instance_binding, instance_book_format);
diesel::allow_tables_to_appear_in_same_query!(instance_binding, instance_carrier);
diesel::allow_tables_to_appear_in_same_query!(instance_binding, instance_digital_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance_binding, instance_emulsion);
diesel::allow_tables_to_appear_in_same_query!(instance_binding, instance_font_size);
diesel::allow_tables_to_appear_in_same_query!(instance_binding, instance_generation);
diesel::allow_tables_to_appear_in_same_query!(instance_binding, instance_has_reproduction);
diesel::allow_tables_to_appear_in_same_query!(instance_binding, instance_layout);
diesel::allow_tables_to_appear_in_same_query!(instance_binding, instance_mount);
diesel::allow_tables_to_appear_in_same_query!(instance_binding, instance_polarity);
diesel::allow_tables_to_appear_in_same_query!(instance_binding, instance_production_method);
diesel::allow_tables_to_appear_in_same_query!(instance_binding, instance_projection_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance_binding, instance_provision_activity);
diesel::allow_tables_to_appear_in_same_query!(instance_binding, instance_reduction_ratio);
diesel::allow_tables_to_appear_in_same_query!(instance_binding, instance_relief);
diesel::allow_tables_to_appear_in_same_query!(instance_binding, instance_sound_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance_binding, instance_system_requirement);
diesel::allow_tables_to_appear_in_same_query!(instance_binding, instance_video_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance_binding, item);
diesel::allow_tables_to_appear_in_same_query!(instance_binding, item_item_of);
diesel::allow_tables_to_appear_in_same_query!(instance_binding, literal);
diesel::allow_tables_to_appear_in_same_query!(instance_binding, resource);
diesel::allow_tables_to_appear_in_same_query!(instance_binding, resource_class);
diesel::allow_tables_to_appear_in_same_query!(instance_binding, resource_link);
diesel::allow_tables_to_appear_in_same_query!(instance_binding, resource_other_physical_format);
diesel::allow_tables_to_appear_in_same_query!(instance_binding, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(instance_binding, work);
diesel::allow_tables_to_appear_in_same_query!(instance_binding, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(instance_book_format, instance_carrier);
diesel::allow_tables_to_appear_in_same_query!(
    instance_book_format,
    instance_digital_characteristic
);
diesel::allow_tables_to_appear_in_same_query!(instance_book_format, instance_emulsion);
diesel::allow_tables_to_appear_in_same_query!(instance_book_format, instance_font_size);
diesel::allow_tables_to_appear_in_same_query!(instance_book_format, instance_generation);
diesel::allow_tables_to_appear_in_same_query!(instance_book_format, instance_has_reproduction);
diesel::allow_tables_to_appear_in_same_query!(instance_book_format, instance_layout);
diesel::allow_tables_to_appear_in_same_query!(instance_book_format, instance_mount);
diesel::allow_tables_to_appear_in_same_query!(instance_book_format, instance_polarity);
diesel::allow_tables_to_appear_in_same_query!(instance_book_format, instance_production_method);
diesel::allow_tables_to_appear_in_same_query!(
    instance_book_format,
    instance_projection_characteristic
);
diesel::allow_tables_to_appear_in_same_query!(instance_book_format, instance_provision_activity);
diesel::allow_tables_to_appear_in_same_query!(instance_book_format, instance_reduction_ratio);
diesel::allow_tables_to_appear_in_same_query!(instance_book_format, instance_relief);
diesel::allow_tables_to_appear_in_same_query!(instance_book_format, instance_sound_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance_book_format, instance_system_requirement);
diesel::allow_tables_to_appear_in_same_query!(instance_book_format, instance_video_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance_book_format, item_item_of);
diesel::allow_tables_to_appear_in_same_query!(instance_book_format, literal);
diesel::allow_tables_to_appear_in_same_query!(instance_book_format, resource);
diesel::allow_tables_to_appear_in_same_query!(instance_book_format, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(instance_book_format, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(instance_book_format, resource_class);
diesel::allow_tables_to_appear_in_same_query!(instance_book_format, resource_link);
diesel::allow_tables_to_appear_in_same_query!(instance_book_format, resource_note);
diesel::allow_tables_to_appear_in_same_query!(instance_book_format, resource_other_physical_format);
diesel::allow_tables_to_appear_in_same_query!(instance_book_format, resource_place);
diesel::allow_tables_to_appear_in_same_query!(instance_book_format, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(instance_book_format, resource_source);
diesel::allow_tables_to_appear_in_same_query!(instance_book_format, resource_status);
diesel::allow_tables_to_appear_in_same_query!(instance_book_format, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(instance_carrier, instance_digital_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance_carrier, instance_emulsion);
diesel::allow_tables_to_appear_in_same_query!(instance_carrier, instance_font_size);
diesel::allow_tables_to_appear_in_same_query!(instance_carrier, instance_generation);
diesel::allow_tables_to_appear_in_same_query!(instance_carrier, instance_has_reproduction);
diesel::allow_tables_to_appear_in_same_query!(instance_carrier, instance_layout);
diesel::allow_tables_to_appear_in_same_query!(instance_carrier, instance_mount);
diesel::allow_tables_to_appear_in_same_query!(instance_carrier, instance_polarity);
diesel::allow_tables_to_appear_in_same_query!(instance_carrier, instance_production_method);
diesel::allow_tables_to_appear_in_same_query!(instance_carrier, instance_projection_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance_carrier, instance_provision_activity);
diesel::allow_tables_to_appear_in_same_query!(instance_carrier, instance_reduction_ratio);
diesel::allow_tables_to_appear_in_same_query!(instance_carrier, instance_relief);
diesel::allow_tables_to_appear_in_same_query!(instance_carrier, instance_sound_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance_carrier, instance_system_requirement);
diesel::allow_tables_to_appear_in_same_query!(instance_carrier, instance_video_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance_carrier, item);
diesel::allow_tables_to_appear_in_same_query!(instance_carrier, item_item_of);
diesel::allow_tables_to_appear_in_same_query!(instance_carrier, literal);
diesel::allow_tables_to_appear_in_same_query!(instance_carrier, resource);
diesel::allow_tables_to_appear_in_same_query!(instance_carrier, resource_class);
diesel::allow_tables_to_appear_in_same_query!(instance_carrier, resource_link);
diesel::allow_tables_to_appear_in_same_query!(instance_carrier, resource_other_physical_format);
diesel::allow_tables_to_appear_in_same_query!(instance_carrier, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(instance_carrier, work);
diesel::allow_tables_to_appear_in_same_query!(instance_carrier, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(instance_digital_characteristic, instance_emulsion);
diesel::allow_tables_to_appear_in_same_query!(instance_digital_characteristic, instance_font_size);
diesel::allow_tables_to_appear_in_same_query!(instance_digital_characteristic, instance_generation);
diesel::allow_tables_to_appear_in_same_query!(
    instance_digital_characteristic,
    instance_has_reproduction
);
diesel::allow_tables_to_appear_in_same_query!(instance_digital_characteristic, instance_layout);
diesel::allow_tables_to_appear_in_same_query!(instance_digital_characteristic, instance_mount);
diesel::allow_tables_to_appear_in_same_query!(instance_digital_characteristic, instance_polarity);
diesel::allow_tables_to_appear_in_same_query!(
    instance_digital_characteristic,
    instance_production_method
);
diesel::allow_tables_to_appear_in_same_query!(
    instance_digital_characteristic,
    instance_projection_characteristic
);
diesel::allow_tables_to_appear_in_same_query!(
    instance_digital_characteristic,
    instance_provision_activity
);
diesel::allow_tables_to_appear_in_same_query!(
    instance_digital_characteristic,
    instance_reduction_ratio
);
diesel::allow_tables_to_appear_in_same_query!(instance_digital_characteristic, instance_relief);
diesel::allow_tables_to_appear_in_same_query!(
    instance_digital_characteristic,
    instance_sound_characteristic
);
diesel::allow_tables_to_appear_in_same_query!(
    instance_digital_characteristic,
    instance_system_requirement
);
diesel::allow_tables_to_appear_in_same_query!(
    instance_digital_characteristic,
    instance_video_characteristic
);
diesel::allow_tables_to_appear_in_same_query!(instance_digital_characteristic, item_item_of);
diesel::allow_tables_to_appear_in_same_query!(instance_digital_characteristic, literal);
diesel::allow_tables_to_appear_in_same_query!(instance_digital_characteristic, resource);
diesel::allow_tables_to_appear_in_same_query!(instance_digital_characteristic, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(instance_digital_characteristic, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(instance_digital_characteristic, resource_class);
diesel::allow_tables_to_appear_in_same_query!(instance_digital_characteristic, resource_link);
diesel::allow_tables_to_appear_in_same_query!(instance_digital_characteristic, resource_note);
diesel::allow_tables_to_appear_in_same_query!(
    instance_digital_characteristic,
    resource_other_physical_format
);
diesel::allow_tables_to_appear_in_same_query!(instance_digital_characteristic, resource_place);
diesel::allow_tables_to_appear_in_same_query!(
    instance_digital_characteristic,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(instance_digital_characteristic, resource_source);
diesel::allow_tables_to_appear_in_same_query!(instance_digital_characteristic, resource_status);
diesel::allow_tables_to_appear_in_same_query!(instance_digital_characteristic, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(instance_emulsion, instance_font_size);
diesel::allow_tables_to_appear_in_same_query!(instance_emulsion, instance_generation);
diesel::allow_tables_to_appear_in_same_query!(instance_emulsion, instance_has_reproduction);
diesel::allow_tables_to_appear_in_same_query!(instance_emulsion, instance_layout);
diesel::allow_tables_to_appear_in_same_query!(instance_emulsion, instance_mount);
diesel::allow_tables_to_appear_in_same_query!(instance_emulsion, instance_polarity);
diesel::allow_tables_to_appear_in_same_query!(instance_emulsion, instance_production_method);
diesel::allow_tables_to_appear_in_same_query!(
    instance_emulsion,
    instance_projection_characteristic
);
diesel::allow_tables_to_appear_in_same_query!(instance_emulsion, instance_provision_activity);
diesel::allow_tables_to_appear_in_same_query!(instance_emulsion, instance_reduction_ratio);
diesel::allow_tables_to_appear_in_same_query!(instance_emulsion, instance_relief);
diesel::allow_tables_to_appear_in_same_query!(instance_emulsion, instance_sound_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance_emulsion, instance_system_requirement);
diesel::allow_tables_to_appear_in_same_query!(instance_emulsion, instance_video_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance_emulsion, item_item_of);
diesel::allow_tables_to_appear_in_same_query!(instance_emulsion, literal);
diesel::allow_tables_to_appear_in_same_query!(instance_emulsion, resource);
diesel::allow_tables_to_appear_in_same_query!(instance_emulsion, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(instance_emulsion, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(instance_emulsion, resource_class);
diesel::allow_tables_to_appear_in_same_query!(instance_emulsion, resource_link);
diesel::allow_tables_to_appear_in_same_query!(instance_emulsion, resource_note);
diesel::allow_tables_to_appear_in_same_query!(instance_emulsion, resource_other_physical_format);
diesel::allow_tables_to_appear_in_same_query!(instance_emulsion, resource_place);
diesel::allow_tables_to_appear_in_same_query!(instance_emulsion, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(instance_emulsion, resource_source);
diesel::allow_tables_to_appear_in_same_query!(instance_emulsion, resource_status);
diesel::allow_tables_to_appear_in_same_query!(instance_emulsion, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(instance_font_size, instance_generation);
diesel::allow_tables_to_appear_in_same_query!(instance_font_size, instance_has_reproduction);
diesel::allow_tables_to_appear_in_same_query!(instance_font_size, instance_layout);
diesel::allow_tables_to_appear_in_same_query!(instance_font_size, instance_mount);
diesel::allow_tables_to_appear_in_same_query!(instance_font_size, instance_polarity);
diesel::allow_tables_to_appear_in_same_query!(instance_font_size, instance_production_method);
diesel::allow_tables_to_appear_in_same_query!(
    instance_font_size,
    instance_projection_characteristic
);
diesel::allow_tables_to_appear_in_same_query!(instance_font_size, instance_provision_activity);
diesel::allow_tables_to_appear_in_same_query!(instance_font_size, instance_reduction_ratio);
diesel::allow_tables_to_appear_in_same_query!(instance_font_size, instance_relief);
diesel::allow_tables_to_appear_in_same_query!(instance_font_size, instance_sound_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance_font_size, instance_system_requirement);
diesel::allow_tables_to_appear_in_same_query!(instance_font_size, instance_video_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance_font_size, item_item_of);
diesel::allow_tables_to_appear_in_same_query!(instance_font_size, literal);
diesel::allow_tables_to_appear_in_same_query!(instance_font_size, resource);
diesel::allow_tables_to_appear_in_same_query!(instance_font_size, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(instance_font_size, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(instance_font_size, resource_class);
diesel::allow_tables_to_appear_in_same_query!(instance_font_size, resource_link);
diesel::allow_tables_to_appear_in_same_query!(instance_font_size, resource_note);
diesel::allow_tables_to_appear_in_same_query!(instance_font_size, resource_other_physical_format);
diesel::allow_tables_to_appear_in_same_query!(instance_font_size, resource_place);
diesel::allow_tables_to_appear_in_same_query!(instance_font_size, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(instance_font_size, resource_source);
diesel::allow_tables_to_appear_in_same_query!(instance_font_size, resource_status);
diesel::allow_tables_to_appear_in_same_query!(instance_font_size, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(instance_generation, instance_has_reproduction);
diesel::allow_tables_to_appear_in_same_query!(instance_generation, instance_layout);
diesel::allow_tables_to_appear_in_same_query!(instance_generation, instance_mount);
diesel::allow_tables_to_appear_in_same_query!(instance_generation, instance_polarity);
diesel::allow_tables_to_appear_in_same_query!(instance_generation, instance_production_method);
diesel::allow_tables_to_appear_in_same_query!(
    instance_generation,
    instance_projection_characteristic
);
diesel::allow_tables_to_appear_in_same_query!(instance_generation, instance_provision_activity);
diesel::allow_tables_to_appear_in_same_query!(instance_generation, instance_reduction_ratio);
diesel::allow_tables_to_appear_in_same_query!(instance_generation, instance_relief);
diesel::allow_tables_to_appear_in_same_query!(instance_generation, instance_sound_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance_generation, instance_system_requirement);
diesel::allow_tables_to_appear_in_same_query!(instance_generation, instance_video_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance_generation, item_item_of);
diesel::allow_tables_to_appear_in_same_query!(instance_generation, literal);
diesel::allow_tables_to_appear_in_same_query!(instance_generation, resource);
diesel::allow_tables_to_appear_in_same_query!(instance_generation, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(instance_generation, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(instance_generation, resource_class);
diesel::allow_tables_to_appear_in_same_query!(instance_generation, resource_link);
diesel::allow_tables_to_appear_in_same_query!(instance_generation, resource_note);
diesel::allow_tables_to_appear_in_same_query!(instance_generation, resource_other_physical_format);
diesel::allow_tables_to_appear_in_same_query!(instance_generation, resource_place);
diesel::allow_tables_to_appear_in_same_query!(instance_generation, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(instance_generation, resource_source);
diesel::allow_tables_to_appear_in_same_query!(instance_generation, resource_status);
diesel::allow_tables_to_appear_in_same_query!(instance_generation, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(instance_has_reproduction, instance_layout);
diesel::allow_tables_to_appear_in_same_query!(instance_has_reproduction, instance_mount);
diesel::allow_tables_to_appear_in_same_query!(instance_has_reproduction, instance_polarity);
diesel::allow_tables_to_appear_in_same_query!(
    instance_has_reproduction,
    instance_production_method
);
diesel::allow_tables_to_appear_in_same_query!(
    instance_has_reproduction,
    instance_projection_characteristic
);
diesel::allow_tables_to_appear_in_same_query!(
    instance_has_reproduction,
    instance_provision_activity
);
diesel::allow_tables_to_appear_in_same_query!(instance_has_reproduction, instance_reduction_ratio);
diesel::allow_tables_to_appear_in_same_query!(instance_has_reproduction, instance_relief);
diesel::allow_tables_to_appear_in_same_query!(
    instance_has_reproduction,
    instance_sound_characteristic
);
diesel::allow_tables_to_appear_in_same_query!(
    instance_has_reproduction,
    instance_system_requirement
);
diesel::allow_tables_to_appear_in_same_query!(
    instance_has_reproduction,
    instance_video_characteristic
);
diesel::allow_tables_to_appear_in_same_query!(instance_has_reproduction, item_item_of);
diesel::allow_tables_to_appear_in_same_query!(instance_has_reproduction, literal);
diesel::allow_tables_to_appear_in_same_query!(instance_has_reproduction, provision_activity_detail);
diesel::allow_tables_to_appear_in_same_query!(instance_has_reproduction, resource);
diesel::allow_tables_to_appear_in_same_query!(instance_has_reproduction, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(instance_has_reproduction, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(instance_has_reproduction, resource_class);
diesel::allow_tables_to_appear_in_same_query!(instance_has_reproduction, resource_link);
diesel::allow_tables_to_appear_in_same_query!(instance_has_reproduction, resource_note);
diesel::allow_tables_to_appear_in_same_query!(
    instance_has_reproduction,
    resource_other_physical_format
);
diesel::allow_tables_to_appear_in_same_query!(instance_has_reproduction, resource_place);
diesel::allow_tables_to_appear_in_same_query!(
    instance_has_reproduction,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(instance_has_reproduction, resource_source);
diesel::allow_tables_to_appear_in_same_query!(instance_has_reproduction, resource_status);
diesel::allow_tables_to_appear_in_same_query!(instance_has_reproduction, title_detail);
diesel::allow_tables_to_appear_in_same_query!(instance_has_reproduction, work_arrangement);
diesel::allow_tables_to_appear_in_same_query!(instance_has_reproduction, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(instance_layout, instance_mount);
diesel::allow_tables_to_appear_in_same_query!(instance_layout, instance_polarity);
diesel::allow_tables_to_appear_in_same_query!(instance_layout, instance_production_method);
diesel::allow_tables_to_appear_in_same_query!(instance_layout, instance_projection_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance_layout, instance_provision_activity);
diesel::allow_tables_to_appear_in_same_query!(instance_layout, instance_reduction_ratio);
diesel::allow_tables_to_appear_in_same_query!(instance_layout, instance_relief);
diesel::allow_tables_to_appear_in_same_query!(instance_layout, instance_sound_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance_layout, instance_system_requirement);
diesel::allow_tables_to_appear_in_same_query!(instance_layout, instance_video_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance_layout, item_item_of);
diesel::allow_tables_to_appear_in_same_query!(instance_layout, layout);
diesel::allow_tables_to_appear_in_same_query!(instance_layout, literal);
diesel::allow_tables_to_appear_in_same_query!(instance_layout, resource);
diesel::allow_tables_to_appear_in_same_query!(instance_layout, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(instance_layout, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(instance_layout, resource_class);
diesel::allow_tables_to_appear_in_same_query!(instance_layout, resource_link);
diesel::allow_tables_to_appear_in_same_query!(instance_layout, resource_note);
diesel::allow_tables_to_appear_in_same_query!(instance_layout, resource_other_physical_format);
diesel::allow_tables_to_appear_in_same_query!(instance_layout, resource_place);
diesel::allow_tables_to_appear_in_same_query!(instance_layout, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(instance_layout, resource_source);
diesel::allow_tables_to_appear_in_same_query!(instance_layout, resource_status);
diesel::allow_tables_to_appear_in_same_query!(instance_layout, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(instance_mount, instance_polarity);
diesel::allow_tables_to_appear_in_same_query!(instance_mount, instance_production_method);
diesel::allow_tables_to_appear_in_same_query!(instance_mount, instance_projection_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance_mount, instance_provision_activity);
diesel::allow_tables_to_appear_in_same_query!(instance_mount, instance_reduction_ratio);
diesel::allow_tables_to_appear_in_same_query!(instance_mount, instance_relief);
diesel::allow_tables_to_appear_in_same_query!(instance_mount, instance_sound_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance_mount, instance_system_requirement);
diesel::allow_tables_to_appear_in_same_query!(instance_mount, instance_video_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance_mount, item);
diesel::allow_tables_to_appear_in_same_query!(instance_mount, item_item_of);
diesel::allow_tables_to_appear_in_same_query!(instance_mount, literal);
diesel::allow_tables_to_appear_in_same_query!(instance_mount, resource);
diesel::allow_tables_to_appear_in_same_query!(instance_mount, resource_class);
diesel::allow_tables_to_appear_in_same_query!(instance_mount, resource_link);
diesel::allow_tables_to_appear_in_same_query!(instance_mount, resource_other_physical_format);
diesel::allow_tables_to_appear_in_same_query!(instance_mount, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(instance_mount, work);
diesel::allow_tables_to_appear_in_same_query!(instance_mount, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(instance_polarity, instance_production_method);
diesel::allow_tables_to_appear_in_same_query!(
    instance_polarity,
    instance_projection_characteristic
);
diesel::allow_tables_to_appear_in_same_query!(instance_polarity, instance_provision_activity);
diesel::allow_tables_to_appear_in_same_query!(instance_polarity, instance_reduction_ratio);
diesel::allow_tables_to_appear_in_same_query!(instance_polarity, instance_relief);
diesel::allow_tables_to_appear_in_same_query!(instance_polarity, instance_sound_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance_polarity, instance_system_requirement);
diesel::allow_tables_to_appear_in_same_query!(instance_polarity, instance_video_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance_polarity, item_item_of);
diesel::allow_tables_to_appear_in_same_query!(instance_polarity, literal);
diesel::allow_tables_to_appear_in_same_query!(instance_polarity, polarity);
diesel::allow_tables_to_appear_in_same_query!(instance_polarity, resource);
diesel::allow_tables_to_appear_in_same_query!(instance_polarity, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(instance_polarity, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(instance_polarity, resource_class);
diesel::allow_tables_to_appear_in_same_query!(instance_polarity, resource_link);
diesel::allow_tables_to_appear_in_same_query!(instance_polarity, resource_note);
diesel::allow_tables_to_appear_in_same_query!(instance_polarity, resource_other_physical_format);
diesel::allow_tables_to_appear_in_same_query!(instance_polarity, resource_place);
diesel::allow_tables_to_appear_in_same_query!(instance_polarity, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(instance_polarity, resource_source);
diesel::allow_tables_to_appear_in_same_query!(instance_polarity, resource_status);
diesel::allow_tables_to_appear_in_same_query!(instance_polarity, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(
    instance_production_method,
    instance_projection_characteristic
);
diesel::allow_tables_to_appear_in_same_query!(
    instance_production_method,
    instance_provision_activity
);
diesel::allow_tables_to_appear_in_same_query!(instance_production_method, instance_reduction_ratio);
diesel::allow_tables_to_appear_in_same_query!(instance_production_method, instance_relief);
diesel::allow_tables_to_appear_in_same_query!(
    instance_production_method,
    instance_sound_characteristic
);
diesel::allow_tables_to_appear_in_same_query!(
    instance_production_method,
    instance_system_requirement
);
diesel::allow_tables_to_appear_in_same_query!(
    instance_production_method,
    instance_video_characteristic
);
diesel::allow_tables_to_appear_in_same_query!(instance_production_method, item_item_of);
diesel::allow_tables_to_appear_in_same_query!(instance_production_method, literal);
diesel::allow_tables_to_appear_in_same_query!(instance_production_method, production_method);
diesel::allow_tables_to_appear_in_same_query!(instance_production_method, resource);
diesel::allow_tables_to_appear_in_same_query!(instance_production_method, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(instance_production_method, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(instance_production_method, resource_class);
diesel::allow_tables_to_appear_in_same_query!(instance_production_method, resource_link);
diesel::allow_tables_to_appear_in_same_query!(instance_production_method, resource_note);
diesel::allow_tables_to_appear_in_same_query!(
    instance_production_method,
    resource_other_physical_format
);
diesel::allow_tables_to_appear_in_same_query!(instance_production_method, resource_place);
diesel::allow_tables_to_appear_in_same_query!(
    instance_production_method,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(instance_production_method, resource_source);
diesel::allow_tables_to_appear_in_same_query!(instance_production_method, resource_status);
diesel::allow_tables_to_appear_in_same_query!(instance_production_method, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(
    instance_projection_characteristic,
    instance_provision_activity
);
diesel::allow_tables_to_appear_in_same_query!(
    instance_projection_characteristic,
    instance_reduction_ratio
);
diesel::allow_tables_to_appear_in_same_query!(instance_projection_characteristic, instance_relief);
diesel::allow_tables_to_appear_in_same_query!(
    instance_projection_characteristic,
    instance_sound_characteristic
);
diesel::allow_tables_to_appear_in_same_query!(
    instance_projection_characteristic,
    instance_system_requirement
);
diesel::allow_tables_to_appear_in_same_query!(
    instance_projection_characteristic,
    instance_video_characteristic
);
diesel::allow_tables_to_appear_in_same_query!(instance_projection_characteristic, item_item_of);
diesel::allow_tables_to_appear_in_same_query!(instance_projection_characteristic, literal);
diesel::allow_tables_to_appear_in_same_query!(
    instance_projection_characteristic,
    projection_characteristic
);
diesel::allow_tables_to_appear_in_same_query!(instance_projection_characteristic, resource);
diesel::allow_tables_to_appear_in_same_query!(instance_projection_characteristic, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(
    instance_projection_characteristic,
    resource_assigner
);
diesel::allow_tables_to_appear_in_same_query!(instance_projection_characteristic, resource_class);
diesel::allow_tables_to_appear_in_same_query!(instance_projection_characteristic, resource_link);
diesel::allow_tables_to_appear_in_same_query!(instance_projection_characteristic, resource_note);
diesel::allow_tables_to_appear_in_same_query!(
    instance_projection_characteristic,
    resource_other_physical_format
);
diesel::allow_tables_to_appear_in_same_query!(instance_projection_characteristic, resource_place);
diesel::allow_tables_to_appear_in_same_query!(
    instance_projection_characteristic,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(instance_projection_characteristic, resource_source);
diesel::allow_tables_to_appear_in_same_query!(instance_projection_characteristic, resource_status);
diesel::allow_tables_to_appear_in_same_query!(
    instance_projection_characteristic,
    work_has_instance
);
diesel::allow_tables_to_appear_in_same_query!(
    instance_provision_activity,
    instance_reduction_ratio
);
diesel::allow_tables_to_appear_in_same_query!(instance_provision_activity, instance_relief);
diesel::allow_tables_to_appear_in_same_query!(
    instance_provision_activity,
    instance_sound_characteristic
);
diesel::allow_tables_to_appear_in_same_query!(
    instance_provision_activity,
    instance_system_requirement
);
diesel::allow_tables_to_appear_in_same_query!(
    instance_provision_activity,
    instance_video_characteristic
);
diesel::allow_tables_to_appear_in_same_query!(instance_provision_activity, item_item_of);
diesel::allow_tables_to_appear_in_same_query!(instance_provision_activity, literal);
diesel::allow_tables_to_appear_in_same_query!(instance_provision_activity, provision_activity);
diesel::allow_tables_to_appear_in_same_query!(instance_provision_activity, resource);
diesel::allow_tables_to_appear_in_same_query!(instance_provision_activity, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(instance_provision_activity, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(instance_provision_activity, resource_class);
diesel::allow_tables_to_appear_in_same_query!(instance_provision_activity, resource_link);
diesel::allow_tables_to_appear_in_same_query!(instance_provision_activity, resource_note);
diesel::allow_tables_to_appear_in_same_query!(
    instance_provision_activity,
    resource_other_physical_format
);
diesel::allow_tables_to_appear_in_same_query!(instance_provision_activity, resource_place);
diesel::allow_tables_to_appear_in_same_query!(
    instance_provision_activity,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(instance_provision_activity, resource_source);
diesel::allow_tables_to_appear_in_same_query!(instance_provision_activity, resource_status);
diesel::allow_tables_to_appear_in_same_query!(instance_provision_activity, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(instance_reduction_ratio, instance_relief);
diesel::allow_tables_to_appear_in_same_query!(
    instance_reduction_ratio,
    instance_sound_characteristic
);
diesel::allow_tables_to_appear_in_same_query!(
    instance_reduction_ratio,
    instance_system_requirement
);
diesel::allow_tables_to_appear_in_same_query!(
    instance_reduction_ratio,
    instance_video_characteristic
);
diesel::allow_tables_to_appear_in_same_query!(instance_reduction_ratio, item_item_of);
diesel::allow_tables_to_appear_in_same_query!(instance_reduction_ratio, literal);
diesel::allow_tables_to_appear_in_same_query!(instance_reduction_ratio, reduction_ratio);
diesel::allow_tables_to_appear_in_same_query!(instance_reduction_ratio, resource);
diesel::allow_tables_to_appear_in_same_query!(instance_reduction_ratio, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(instance_reduction_ratio, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(instance_reduction_ratio, resource_class);
diesel::allow_tables_to_appear_in_same_query!(instance_reduction_ratio, resource_link);
diesel::allow_tables_to_appear_in_same_query!(instance_reduction_ratio, resource_note);
diesel::allow_tables_to_appear_in_same_query!(
    instance_reduction_ratio,
    resource_other_physical_format
);
diesel::allow_tables_to_appear_in_same_query!(instance_reduction_ratio, resource_place);
diesel::allow_tables_to_appear_in_same_query!(instance_reduction_ratio, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(instance_reduction_ratio, resource_source);
diesel::allow_tables_to_appear_in_same_query!(instance_reduction_ratio, resource_status);
diesel::allow_tables_to_appear_in_same_query!(instance_reduction_ratio, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(instance_relief, instance_sound_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance_relief, instance_system_requirement);
diesel::allow_tables_to_appear_in_same_query!(instance_relief, instance_video_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance_relief, item_item_of);
diesel::allow_tables_to_appear_in_same_query!(instance_relief, literal);
diesel::allow_tables_to_appear_in_same_query!(instance_relief, relief);
diesel::allow_tables_to_appear_in_same_query!(instance_relief, resource);
diesel::allow_tables_to_appear_in_same_query!(instance_relief, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(instance_relief, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(instance_relief, resource_class);
diesel::allow_tables_to_appear_in_same_query!(instance_relief, resource_link);
diesel::allow_tables_to_appear_in_same_query!(instance_relief, resource_note);
diesel::allow_tables_to_appear_in_same_query!(instance_relief, resource_other_physical_format);
diesel::allow_tables_to_appear_in_same_query!(instance_relief, resource_place);
diesel::allow_tables_to_appear_in_same_query!(instance_relief, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(instance_relief, resource_source);
diesel::allow_tables_to_appear_in_same_query!(instance_relief, resource_status);
diesel::allow_tables_to_appear_in_same_query!(instance_relief, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(
    instance_sound_characteristic,
    instance_system_requirement
);
diesel::allow_tables_to_appear_in_same_query!(
    instance_sound_characteristic,
    instance_video_characteristic
);
diesel::allow_tables_to_appear_in_same_query!(instance_sound_characteristic, item_item_of);
diesel::allow_tables_to_appear_in_same_query!(instance_sound_characteristic, literal);
diesel::allow_tables_to_appear_in_same_query!(instance_sound_characteristic, resource);
diesel::allow_tables_to_appear_in_same_query!(instance_sound_characteristic, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(instance_sound_characteristic, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(instance_sound_characteristic, resource_class);
diesel::allow_tables_to_appear_in_same_query!(instance_sound_characteristic, resource_link);
diesel::allow_tables_to_appear_in_same_query!(instance_sound_characteristic, resource_note);
diesel::allow_tables_to_appear_in_same_query!(
    instance_sound_characteristic,
    resource_other_physical_format
);
diesel::allow_tables_to_appear_in_same_query!(instance_sound_characteristic, resource_place);
diesel::allow_tables_to_appear_in_same_query!(
    instance_sound_characteristic,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(instance_sound_characteristic, resource_source);
diesel::allow_tables_to_appear_in_same_query!(instance_sound_characteristic, resource_status);
diesel::allow_tables_to_appear_in_same_query!(instance_sound_characteristic, sound_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance_sound_characteristic, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(
    instance_system_requirement,
    instance_video_characteristic
);
diesel::allow_tables_to_appear_in_same_query!(instance_system_requirement, item_item_of);
diesel::allow_tables_to_appear_in_same_query!(instance_system_requirement, literal);
diesel::allow_tables_to_appear_in_same_query!(instance_system_requirement, resource);
diesel::allow_tables_to_appear_in_same_query!(instance_system_requirement, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(instance_system_requirement, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(instance_system_requirement, resource_class);
diesel::allow_tables_to_appear_in_same_query!(instance_system_requirement, resource_link);
diesel::allow_tables_to_appear_in_same_query!(instance_system_requirement, resource_note);
diesel::allow_tables_to_appear_in_same_query!(
    instance_system_requirement,
    resource_other_physical_format
);
diesel::allow_tables_to_appear_in_same_query!(instance_system_requirement, resource_place);
diesel::allow_tables_to_appear_in_same_query!(
    instance_system_requirement,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(instance_system_requirement, resource_source);
diesel::allow_tables_to_appear_in_same_query!(instance_system_requirement, resource_status);
diesel::allow_tables_to_appear_in_same_query!(instance_system_requirement, system_requirement);
diesel::allow_tables_to_appear_in_same_query!(instance_system_requirement, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(instance_video_characteristic, item_item_of);
diesel::allow_tables_to_appear_in_same_query!(instance_video_characteristic, literal);
diesel::allow_tables_to_appear_in_same_query!(instance_video_characteristic, resource);
diesel::allow_tables_to_appear_in_same_query!(instance_video_characteristic, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(instance_video_characteristic, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(instance_video_characteristic, resource_class);
diesel::allow_tables_to_appear_in_same_query!(instance_video_characteristic, resource_link);
diesel::allow_tables_to_appear_in_same_query!(instance_video_characteristic, resource_note);
diesel::allow_tables_to_appear_in_same_query!(
    instance_video_characteristic,
    resource_other_physical_format
);
diesel::allow_tables_to_appear_in_same_query!(instance_video_characteristic, resource_place);
diesel::allow_tables_to_appear_in_same_query!(
    instance_video_characteristic,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(instance_video_characteristic, resource_source);
diesel::allow_tables_to_appear_in_same_query!(instance_video_characteristic, resource_status);
diesel::allow_tables_to_appear_in_same_query!(instance_video_characteristic, video_characteristic);
diesel::allow_tables_to_appear_in_same_query!(instance_video_characteristic, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(intended_audience, literal);
diesel::allow_tables_to_appear_in_same_query!(intended_audience, resource);
diesel::allow_tables_to_appear_in_same_query!(intended_audience, resource_class);
diesel::allow_tables_to_appear_in_same_query!(intended_audience, resource_link);
diesel::allow_tables_to_appear_in_same_query!(intended_audience, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(issuance, literal);
diesel::allow_tables_to_appear_in_same_query!(issuance, resource);
diesel::allow_tables_to_appear_in_same_query!(issuance, resource_class);
diesel::allow_tables_to_appear_in_same_query!(issuance, resource_issuance);
diesel::allow_tables_to_appear_in_same_query!(issuance, resource_link);
diesel::allow_tables_to_appear_in_same_query!(issuance, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(item, item_held_by);
diesel::allow_tables_to_appear_in_same_query!(item, item_item_of);
diesel::allow_tables_to_appear_in_same_query!(item, item_shelf_mark);
diesel::allow_tables_to_appear_in_same_query!(item, item_sublocation);
diesel::allow_tables_to_appear_in_same_query!(item, literal);
diesel::allow_tables_to_appear_in_same_query!(item, provision_activity_detail);
diesel::allow_tables_to_appear_in_same_query!(item, relation_associated_resource);
diesel::allow_tables_to_appear_in_same_query!(item, resource);
diesel::allow_tables_to_appear_in_same_query!(item, resource_acquisition_source);
diesel::allow_tables_to_appear_in_same_query!(item, resource_admin_metadata);
diesel::allow_tables_to_appear_in_same_query!(item, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(item, resource_applied_material);
diesel::allow_tables_to_appear_in_same_query!(item, resource_aspect_ratio);
diesel::allow_tables_to_appear_in_same_query!(item, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(item, resource_base_material);
diesel::allow_tables_to_appear_in_same_query!(item, resource_capture);
diesel::allow_tables_to_appear_in_same_query!(item, resource_cartographic_attributes);
diesel::allow_tables_to_appear_in_same_query!(item, resource_class);
diesel::allow_tables_to_appear_in_same_query!(item, resource_classification);
diesel::allow_tables_to_appear_in_same_query!(item, resource_collection_arrangement);
diesel::allow_tables_to_appear_in_same_query!(item, resource_color_content);
diesel::allow_tables_to_appear_in_same_query!(item, resource_content_accessibility);
diesel::allow_tables_to_appear_in_same_query!(item, resource_contribution);
diesel::allow_tables_to_appear_in_same_query!(item, resource_copyright_registration);
diesel::allow_tables_to_appear_in_same_query!(item, resource_cover_art);
diesel::allow_tables_to_appear_in_same_query!(item, resource_dissertation);
diesel::allow_tables_to_appear_in_same_query!(item, resource_electronic_locator);
diesel::allow_tables_to_appear_in_same_query!(item, resource_enumeration_and_chronology);
diesel::allow_tables_to_appear_in_same_query!(item, resource_extent);
diesel::allow_tables_to_appear_in_same_query!(item, resource_frequency);
diesel::allow_tables_to_appear_in_same_query!(item, resource_genre_form);
diesel::allow_tables_to_appear_in_same_query!(item, resource_geographic_coverage);
diesel::allow_tables_to_appear_in_same_query!(item, resource_identified_by);
diesel::allow_tables_to_appear_in_same_query!(item, resource_illustrative_content);
diesel::allow_tables_to_appear_in_same_query!(item, resource_immediate_acquisition);
diesel::allow_tables_to_appear_in_same_query!(item, resource_intended_audience);
diesel::allow_tables_to_appear_in_same_query!(item, resource_issuance);
diesel::allow_tables_to_appear_in_same_query!(item, resource_key_mode);
diesel::allow_tables_to_appear_in_same_query!(item, resource_language);
diesel::allow_tables_to_appear_in_same_query!(item, resource_link);
diesel::allow_tables_to_appear_in_same_query!(item, resource_material);
diesel::allow_tables_to_appear_in_same_query!(item, resource_media);
diesel::allow_tables_to_appear_in_same_query!(item, resource_medium_of_performance);
diesel::allow_tables_to_appear_in_same_query!(item, resource_mode);
diesel::allow_tables_to_appear_in_same_query!(item, resource_music_format);
diesel::allow_tables_to_appear_in_same_query!(item, resource_notation);
diesel::allow_tables_to_appear_in_same_query!(item, resource_note);
diesel::allow_tables_to_appear_in_same_query!(item, resource_origin_place);
diesel::allow_tables_to_appear_in_same_query!(item, resource_other_physical_format);
diesel::allow_tables_to_appear_in_same_query!(item, resource_place);
diesel::allow_tables_to_appear_in_same_query!(item, resource_pub_frequency);
diesel::allow_tables_to_appear_in_same_query!(item, resource_relation);
diesel::allow_tables_to_appear_in_same_query!(item, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(item, resource_review);
diesel::allow_tables_to_appear_in_same_query!(item, resource_scale);
diesel::allow_tables_to_appear_in_same_query!(item, resource_sound_content);
diesel::allow_tables_to_appear_in_same_query!(item, resource_source);
diesel::allow_tables_to_appear_in_same_query!(item, resource_status);
diesel::allow_tables_to_appear_in_same_query!(item, resource_subject);
diesel::allow_tables_to_appear_in_same_query!(item, resource_summary);
diesel::allow_tables_to_appear_in_same_query!(item, resource_supplementary_content);
diesel::allow_tables_to_appear_in_same_query!(item, resource_table_of_contents);
diesel::allow_tables_to_appear_in_same_query!(item, resource_tempo);
diesel::allow_tables_to_appear_in_same_query!(item, resource_title);
diesel::allow_tables_to_appear_in_same_query!(item, resource_unit);
diesel::allow_tables_to_appear_in_same_query!(item, resource_usage_and_access_policy);
diesel::allow_tables_to_appear_in_same_query!(item, sublocation);
diesel::allow_tables_to_appear_in_same_query!(item, title_detail);
diesel::allow_tables_to_appear_in_same_query!(item, work_content);
diesel::allow_tables_to_appear_in_same_query!(item_held_by, item_item_of);
diesel::allow_tables_to_appear_in_same_query!(item_held_by, item_shelf_mark);
diesel::allow_tables_to_appear_in_same_query!(item_held_by, item_sublocation);
diesel::allow_tables_to_appear_in_same_query!(item_held_by, literal);
diesel::allow_tables_to_appear_in_same_query!(item_held_by, resource);
diesel::allow_tables_to_appear_in_same_query!(item_held_by, resource_class);
diesel::allow_tables_to_appear_in_same_query!(item_held_by, resource_link);
diesel::allow_tables_to_appear_in_same_query!(item_held_by, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(item_held_by, work);
diesel::allow_tables_to_appear_in_same_query!(item_item_of, item_shelf_mark);
diesel::allow_tables_to_appear_in_same_query!(item_item_of, item_sublocation);
diesel::allow_tables_to_appear_in_same_query!(item_item_of, literal);
diesel::allow_tables_to_appear_in_same_query!(item_item_of, provision_activity_detail);
diesel::allow_tables_to_appear_in_same_query!(item_item_of, resource);
diesel::allow_tables_to_appear_in_same_query!(item_item_of, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(item_item_of, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(item_item_of, resource_class);
diesel::allow_tables_to_appear_in_same_query!(item_item_of, resource_link);
diesel::allow_tables_to_appear_in_same_query!(item_item_of, resource_note);
diesel::allow_tables_to_appear_in_same_query!(item_item_of, resource_other_physical_format);
diesel::allow_tables_to_appear_in_same_query!(item_item_of, resource_place);
diesel::allow_tables_to_appear_in_same_query!(item_item_of, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(item_item_of, resource_source);
diesel::allow_tables_to_appear_in_same_query!(item_item_of, resource_status);
diesel::allow_tables_to_appear_in_same_query!(item_item_of, title_detail);
diesel::allow_tables_to_appear_in_same_query!(item_item_of, work_arrangement);
diesel::allow_tables_to_appear_in_same_query!(item_item_of, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(item_shelf_mark, item_sublocation);
diesel::allow_tables_to_appear_in_same_query!(item_shelf_mark, literal);
diesel::allow_tables_to_appear_in_same_query!(item_shelf_mark, resource);
diesel::allow_tables_to_appear_in_same_query!(item_shelf_mark, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(item_shelf_mark, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(item_shelf_mark, resource_class);
diesel::allow_tables_to_appear_in_same_query!(item_shelf_mark, resource_link);
diesel::allow_tables_to_appear_in_same_query!(item_shelf_mark, resource_note);
diesel::allow_tables_to_appear_in_same_query!(item_shelf_mark, resource_place);
diesel::allow_tables_to_appear_in_same_query!(item_shelf_mark, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(item_shelf_mark, resource_source);
diesel::allow_tables_to_appear_in_same_query!(item_shelf_mark, resource_status);
diesel::allow_tables_to_appear_in_same_query!(item_sublocation, literal);
diesel::allow_tables_to_appear_in_same_query!(item_sublocation, resource);
diesel::allow_tables_to_appear_in_same_query!(item_sublocation, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(item_sublocation, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(item_sublocation, resource_class);
diesel::allow_tables_to_appear_in_same_query!(item_sublocation, resource_link);
diesel::allow_tables_to_appear_in_same_query!(item_sublocation, resource_note);
diesel::allow_tables_to_appear_in_same_query!(item_sublocation, resource_place);
diesel::allow_tables_to_appear_in_same_query!(item_sublocation, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(item_sublocation, resource_source);
diesel::allow_tables_to_appear_in_same_query!(item_sublocation, resource_status);
diesel::allow_tables_to_appear_in_same_query!(item_sublocation, sublocation);
diesel::allow_tables_to_appear_in_same_query!(key_mode, literal);
diesel::allow_tables_to_appear_in_same_query!(key_mode, resource);
diesel::allow_tables_to_appear_in_same_query!(key_mode, resource_class);
diesel::allow_tables_to_appear_in_same_query!(key_mode, resource_key_mode);
diesel::allow_tables_to_appear_in_same_query!(key_mode, resource_link);
diesel::allow_tables_to_appear_in_same_query!(key_mode, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(language, literal);
diesel::allow_tables_to_appear_in_same_query!(language, resource);
diesel::allow_tables_to_appear_in_same_query!(language, resource_class);
diesel::allow_tables_to_appear_in_same_query!(language, resource_link);
diesel::allow_tables_to_appear_in_same_query!(language, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(layout, literal);
diesel::allow_tables_to_appear_in_same_query!(layout, resource);
diesel::allow_tables_to_appear_in_same_query!(layout, resource_class);
diesel::allow_tables_to_appear_in_same_query!(layout, resource_link);
diesel::allow_tables_to_appear_in_same_query!(layout, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(literal, material);
diesel::allow_tables_to_appear_in_same_query!(literal, media);
diesel::allow_tables_to_appear_in_same_query!(literal, medium_component);
diesel::allow_tables_to_appear_in_same_query!(literal, medium_component_medium_component_qualifier);
diesel::allow_tables_to_appear_in_same_query!(literal, medium_component_qualifier);
diesel::allow_tables_to_appear_in_same_query!(literal, medium_of_performance);
diesel::allow_tables_to_appear_in_same_query!(literal, mode);
diesel::allow_tables_to_appear_in_same_query!(literal, mount);
diesel::allow_tables_to_appear_in_same_query!(literal, music_format);
diesel::allow_tables_to_appear_in_same_query!(literal, music_instrument);
diesel::allow_tables_to_appear_in_same_query!(literal, music_medium);
diesel::allow_tables_to_appear_in_same_query!(literal, music_voice);
diesel::allow_tables_to_appear_in_same_query!(literal, notation);
diesel::allow_tables_to_appear_in_same_query!(literal, note);
diesel::allow_tables_to_appear_in_same_query!(literal, orphaned_resource);
diesel::allow_tables_to_appear_in_same_query!(literal, place);
diesel::allow_tables_to_appear_in_same_query!(literal, polarity);
diesel::allow_tables_to_appear_in_same_query!(literal, production_method);
diesel::allow_tables_to_appear_in_same_query!(literal, projection);
diesel::allow_tables_to_appear_in_same_query!(literal, projection_characteristic);
diesel::allow_tables_to_appear_in_same_query!(literal, provision_activity);
diesel::allow_tables_to_appear_in_same_query!(literal, provision_activity_detail);
diesel::allow_tables_to_appear_in_same_query!(literal, pub_frequency);
diesel::allow_tables_to_appear_in_same_query!(literal, reduction_ratio);
diesel::allow_tables_to_appear_in_same_query!(literal, relation);
diesel::allow_tables_to_appear_in_same_query!(literal, relation_associated_resource);
diesel::allow_tables_to_appear_in_same_query!(literal, relation_relationship);
diesel::allow_tables_to_appear_in_same_query!(literal, relationship);
diesel::allow_tables_to_appear_in_same_query!(literal, relief);
diesel::allow_tables_to_appear_in_same_query!(literal, resource);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_acquisition_source);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_admin_metadata);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_applied_material);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_aspect_ratio);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_base_material);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_capture);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_cartographic_attributes);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_class);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_classification);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_collection_arrangement);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_color_content);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_content_accessibility);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_contribution);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_copyright_registration);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_cover_art);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_dissertation);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_electronic_locator);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_enumeration_and_chronology);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_extent);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_frequency);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_genre_form);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_geographic_coverage);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_identified_by);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_illustrative_content);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_immediate_acquisition);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_intended_audience);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_issuance);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_key_mode);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_language);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_link);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_material);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_media);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_medium_of_performance);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_mode);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_music_format);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_notation);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_note);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_origin_place);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_other_physical_format);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_place);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_pub_frequency);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_relation);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_relationship);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_review);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_scale);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_sound_content);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_source);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_status);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_subject);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_summary);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_supplementary_content);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_table_of_contents);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_tempo);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_title);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_unit);
diesel::allow_tables_to_appear_in_same_query!(literal, resource_usage_and_access_policy);
diesel::allow_tables_to_appear_in_same_query!(literal, review);
diesel::allow_tables_to_appear_in_same_query!(literal, role);
diesel::allow_tables_to_appear_in_same_query!(literal, scale);
diesel::allow_tables_to_appear_in_same_query!(literal, sound_characteristic);
diesel::allow_tables_to_appear_in_same_query!(literal, sound_content);
diesel::allow_tables_to_appear_in_same_query!(literal, source);
diesel::allow_tables_to_appear_in_same_query!(literal, status);
diesel::allow_tables_to_appear_in_same_query!(literal, sublocation);
diesel::allow_tables_to_appear_in_same_query!(literal, summary);
diesel::allow_tables_to_appear_in_same_query!(literal, supplementary_content);
diesel::allow_tables_to_appear_in_same_query!(literal, system_requirement);
diesel::allow_tables_to_appear_in_same_query!(literal, table_of_contents);
diesel::allow_tables_to_appear_in_same_query!(literal, tempo);
diesel::allow_tables_to_appear_in_same_query!(literal, temporal);
diesel::allow_tables_to_appear_in_same_query!(literal, title);
diesel::allow_tables_to_appear_in_same_query!(literal, title_detail);
diesel::allow_tables_to_appear_in_same_query!(literal, topic);
diesel::allow_tables_to_appear_in_same_query!(literal, typed_relationship);
diesel::allow_tables_to_appear_in_same_query!(literal, unit);
diesel::allow_tables_to_appear_in_same_query!(literal, usage_and_access_policy);
diesel::allow_tables_to_appear_in_same_query!(literal, video_characteristic);
diesel::allow_tables_to_appear_in_same_query!(literal, work);
diesel::allow_tables_to_appear_in_same_query!(literal, work_arrangement);
diesel::allow_tables_to_appear_in_same_query!(literal, work_content);
diesel::allow_tables_to_appear_in_same_query!(literal, work_ensemble);
diesel::allow_tables_to_appear_in_same_query!(literal, work_ensemble_size);
diesel::allow_tables_to_appear_in_same_query!(literal, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(literal, work_instrument);
diesel::allow_tables_to_appear_in_same_query!(literal, work_medium_component);
diesel::allow_tables_to_appear_in_same_query!(literal, work_music_medium);
diesel::allow_tables_to_appear_in_same_query!(literal, work_uses_medium_of_performance);
diesel::allow_tables_to_appear_in_same_query!(literal, work_voice);
diesel::allow_tables_to_appear_in_same_query!(material, resource);
diesel::allow_tables_to_appear_in_same_query!(material, resource_class);
diesel::allow_tables_to_appear_in_same_query!(material, resource_link);
diesel::allow_tables_to_appear_in_same_query!(material, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(media, resource);
diesel::allow_tables_to_appear_in_same_query!(media, resource_class);
diesel::allow_tables_to_appear_in_same_query!(media, resource_link);
diesel::allow_tables_to_appear_in_same_query!(media, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(
    medium_component,
    medium_component_medium_component_qualifier
);
diesel::allow_tables_to_appear_in_same_query!(medium_component, medium_component_qualifier);
diesel::allow_tables_to_appear_in_same_query!(medium_component, resource);
diesel::allow_tables_to_appear_in_same_query!(medium_component, resource_class);
diesel::allow_tables_to_appear_in_same_query!(medium_component, resource_link);
diesel::allow_tables_to_appear_in_same_query!(medium_component, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(medium_component, work);
diesel::allow_tables_to_appear_in_same_query!(medium_component, work_medium_component);
diesel::allow_tables_to_appear_in_same_query!(
    medium_component_medium_component_qualifier,
    medium_component_qualifier
);
diesel::allow_tables_to_appear_in_same_query!(
    medium_component_medium_component_qualifier,
    resource
);
diesel::allow_tables_to_appear_in_same_query!(
    medium_component_medium_component_qualifier,
    resource_agent
);
diesel::allow_tables_to_appear_in_same_query!(
    medium_component_medium_component_qualifier,
    resource_assigner
);
diesel::allow_tables_to_appear_in_same_query!(
    medium_component_medium_component_qualifier,
    resource_class
);
diesel::allow_tables_to_appear_in_same_query!(
    medium_component_medium_component_qualifier,
    resource_link
);
diesel::allow_tables_to_appear_in_same_query!(
    medium_component_medium_component_qualifier,
    resource_note
);
diesel::allow_tables_to_appear_in_same_query!(
    medium_component_medium_component_qualifier,
    resource_place
);
diesel::allow_tables_to_appear_in_same_query!(
    medium_component_medium_component_qualifier,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(
    medium_component_medium_component_qualifier,
    resource_source
);
diesel::allow_tables_to_appear_in_same_query!(
    medium_component_medium_component_qualifier,
    resource_status
);
diesel::allow_tables_to_appear_in_same_query!(
    medium_component_medium_component_qualifier,
    work_medium_component
);
diesel::allow_tables_to_appear_in_same_query!(medium_component_qualifier, resource);
diesel::allow_tables_to_appear_in_same_query!(medium_component_qualifier, resource_class);
diesel::allow_tables_to_appear_in_same_query!(medium_component_qualifier, resource_link);
diesel::allow_tables_to_appear_in_same_query!(
    medium_component_qualifier,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(medium_of_performance, resource);
diesel::allow_tables_to_appear_in_same_query!(medium_of_performance, resource_class);
diesel::allow_tables_to_appear_in_same_query!(medium_of_performance, resource_link);
diesel::allow_tables_to_appear_in_same_query!(
    medium_of_performance,
    resource_medium_of_performance
);
diesel::allow_tables_to_appear_in_same_query!(medium_of_performance, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(medium_of_performance, work);
diesel::allow_tables_to_appear_in_same_query!(
    medium_of_performance,
    work_uses_medium_of_performance
);
diesel::allow_tables_to_appear_in_same_query!(mode, resource);
diesel::allow_tables_to_appear_in_same_query!(mode, resource_class);
diesel::allow_tables_to_appear_in_same_query!(mode, resource_link);
diesel::allow_tables_to_appear_in_same_query!(mode, resource_mode);
diesel::allow_tables_to_appear_in_same_query!(mode, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(mount, resource);
diesel::allow_tables_to_appear_in_same_query!(mount, resource_class);
diesel::allow_tables_to_appear_in_same_query!(mount, resource_link);
diesel::allow_tables_to_appear_in_same_query!(mount, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(music_format, resource);
diesel::allow_tables_to_appear_in_same_query!(music_format, resource_class);
diesel::allow_tables_to_appear_in_same_query!(music_format, resource_link);
diesel::allow_tables_to_appear_in_same_query!(music_format, resource_music_format);
diesel::allow_tables_to_appear_in_same_query!(music_format, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(music_instrument, resource);
diesel::allow_tables_to_appear_in_same_query!(music_instrument, resource_class);
diesel::allow_tables_to_appear_in_same_query!(music_instrument, resource_link);
diesel::allow_tables_to_appear_in_same_query!(music_instrument, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(music_instrument, work);
diesel::allow_tables_to_appear_in_same_query!(music_instrument, work_instrument);
diesel::allow_tables_to_appear_in_same_query!(music_medium, resource);
diesel::allow_tables_to_appear_in_same_query!(music_medium, resource_class);
diesel::allow_tables_to_appear_in_same_query!(music_medium, resource_link);
diesel::allow_tables_to_appear_in_same_query!(music_medium, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(music_medium, work);
diesel::allow_tables_to_appear_in_same_query!(music_medium, work_music_medium);
diesel::allow_tables_to_appear_in_same_query!(music_voice, resource);
diesel::allow_tables_to_appear_in_same_query!(music_voice, resource_class);
diesel::allow_tables_to_appear_in_same_query!(music_voice, resource_link);
diesel::allow_tables_to_appear_in_same_query!(music_voice, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(music_voice, work);
diesel::allow_tables_to_appear_in_same_query!(music_voice, work_voice);
diesel::allow_tables_to_appear_in_same_query!(notation, resource);
diesel::allow_tables_to_appear_in_same_query!(notation, resource_class);
diesel::allow_tables_to_appear_in_same_query!(notation, resource_link);
diesel::allow_tables_to_appear_in_same_query!(notation, resource_notation);
diesel::allow_tables_to_appear_in_same_query!(notation, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(note, resource);
diesel::allow_tables_to_appear_in_same_query!(note, resource_class);
diesel::allow_tables_to_appear_in_same_query!(note, resource_link);
diesel::allow_tables_to_appear_in_same_query!(note, resource_note);
diesel::allow_tables_to_appear_in_same_query!(note, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(orphaned_resource, resource);
diesel::allow_tables_to_appear_in_same_query!(orphaned_resource, resource_class);
diesel::allow_tables_to_appear_in_same_query!(orphaned_resource, resource_link);
diesel::allow_tables_to_appear_in_same_query!(orphaned_resource, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(place, resource);
diesel::allow_tables_to_appear_in_same_query!(place, resource_class);
diesel::allow_tables_to_appear_in_same_query!(place, resource_link);
diesel::allow_tables_to_appear_in_same_query!(place, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(polarity, resource);
diesel::allow_tables_to_appear_in_same_query!(polarity, resource_class);
diesel::allow_tables_to_appear_in_same_query!(polarity, resource_link);
diesel::allow_tables_to_appear_in_same_query!(polarity, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(production_method, resource);
diesel::allow_tables_to_appear_in_same_query!(production_method, resource_class);
diesel::allow_tables_to_appear_in_same_query!(production_method, resource_link);
diesel::allow_tables_to_appear_in_same_query!(production_method, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(projection, resource);
diesel::allow_tables_to_appear_in_same_query!(projection, resource_class);
diesel::allow_tables_to_appear_in_same_query!(projection, resource_link);
diesel::allow_tables_to_appear_in_same_query!(projection, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(projection_characteristic, resource);
diesel::allow_tables_to_appear_in_same_query!(projection_characteristic, resource_class);
diesel::allow_tables_to_appear_in_same_query!(projection_characteristic, resource_link);
diesel::allow_tables_to_appear_in_same_query!(
    projection_characteristic,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(provision_activity, resource);
diesel::allow_tables_to_appear_in_same_query!(provision_activity, resource_class);
diesel::allow_tables_to_appear_in_same_query!(provision_activity, resource_link);
diesel::allow_tables_to_appear_in_same_query!(provision_activity, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(provision_activity_detail, resource);
diesel::allow_tables_to_appear_in_same_query!(provision_activity_detail, resource_class);
diesel::allow_tables_to_appear_in_same_query!(provision_activity_detail, resource_link);
diesel::allow_tables_to_appear_in_same_query!(
    provision_activity_detail,
    resource_other_physical_format
);
diesel::allow_tables_to_appear_in_same_query!(
    provision_activity_detail,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(provision_activity_detail, title_detail);
diesel::allow_tables_to_appear_in_same_query!(provision_activity_detail, work);
diesel::allow_tables_to_appear_in_same_query!(provision_activity_detail, work_arrangement);
diesel::allow_tables_to_appear_in_same_query!(provision_activity_detail, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(pub_frequency, resource);
diesel::allow_tables_to_appear_in_same_query!(pub_frequency, resource_class);
diesel::allow_tables_to_appear_in_same_query!(pub_frequency, resource_link);
diesel::allow_tables_to_appear_in_same_query!(pub_frequency, resource_pub_frequency);
diesel::allow_tables_to_appear_in_same_query!(pub_frequency, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(reduction_ratio, resource);
diesel::allow_tables_to_appear_in_same_query!(reduction_ratio, resource_class);
diesel::allow_tables_to_appear_in_same_query!(reduction_ratio, resource_link);
diesel::allow_tables_to_appear_in_same_query!(reduction_ratio, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(relation, relation_associated_resource);
diesel::allow_tables_to_appear_in_same_query!(relation, relation_relationship);
diesel::allow_tables_to_appear_in_same_query!(relation, relationship);
diesel::allow_tables_to_appear_in_same_query!(relation, resource);
diesel::allow_tables_to_appear_in_same_query!(relation, resource_class);
diesel::allow_tables_to_appear_in_same_query!(relation, resource_link);
diesel::allow_tables_to_appear_in_same_query!(relation, resource_relation);
diesel::allow_tables_to_appear_in_same_query!(relation, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(relation_associated_resource, relation_relationship);
diesel::allow_tables_to_appear_in_same_query!(relation_associated_resource, resource);
diesel::allow_tables_to_appear_in_same_query!(relation_associated_resource, resource_class);
diesel::allow_tables_to_appear_in_same_query!(relation_associated_resource, resource_link);
diesel::allow_tables_to_appear_in_same_query!(relation_associated_resource, resource_relation);
diesel::allow_tables_to_appear_in_same_query!(
    relation_associated_resource,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(relation_associated_resource, work);
diesel::allow_tables_to_appear_in_same_query!(relation_relationship, relationship);
diesel::allow_tables_to_appear_in_same_query!(relation_relationship, resource);
diesel::allow_tables_to_appear_in_same_query!(relation_relationship, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(relation_relationship, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(relation_relationship, resource_class);
diesel::allow_tables_to_appear_in_same_query!(relation_relationship, resource_link);
diesel::allow_tables_to_appear_in_same_query!(relation_relationship, resource_note);
diesel::allow_tables_to_appear_in_same_query!(relation_relationship, resource_place);
diesel::allow_tables_to_appear_in_same_query!(relation_relationship, resource_relation);
diesel::allow_tables_to_appear_in_same_query!(relation_relationship, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(relation_relationship, resource_source);
diesel::allow_tables_to_appear_in_same_query!(relation_relationship, resource_status);
diesel::allow_tables_to_appear_in_same_query!(relationship, resource);
diesel::allow_tables_to_appear_in_same_query!(relationship, resource_class);
diesel::allow_tables_to_appear_in_same_query!(relationship, resource_link);
diesel::allow_tables_to_appear_in_same_query!(relationship, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(relief, resource);
diesel::allow_tables_to_appear_in_same_query!(relief, resource_class);
diesel::allow_tables_to_appear_in_same_query!(relief, resource_link);
diesel::allow_tables_to_appear_in_same_query!(relief, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_acquisition_source);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_admin_metadata);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_applied_material);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_aspect_ratio);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_base_material);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_capture);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_cartographic_attributes);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_class);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_classification);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_collection_arrangement);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_color_content);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_content_accessibility);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_contribution);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_copyright_registration);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_cover_art);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_dissertation);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_electronic_locator);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_enumeration_and_chronology);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_extent);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_frequency);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_genre_form);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_geographic_coverage);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_identified_by);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_illustrative_content);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_immediate_acquisition);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_intended_audience);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_issuance);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_key_mode);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_language);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_link);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_material);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_media);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_medium_of_performance);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_mode);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_music_format);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_notation);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_note);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_origin_place);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_other_physical_format);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_place);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_pub_frequency);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_relation);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_relationship);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_review);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_scale);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_sound_content);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_subject);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_summary);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_supplementary_content);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_table_of_contents);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_tempo);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_title);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_unit);
diesel::allow_tables_to_appear_in_same_query!(resource, resource_usage_and_access_policy);
diesel::allow_tables_to_appear_in_same_query!(resource, review);
diesel::allow_tables_to_appear_in_same_query!(resource, role);
diesel::allow_tables_to_appear_in_same_query!(resource, scale);
diesel::allow_tables_to_appear_in_same_query!(resource, sound_characteristic);
diesel::allow_tables_to_appear_in_same_query!(resource, sound_content);
diesel::allow_tables_to_appear_in_same_query!(resource, source);
diesel::allow_tables_to_appear_in_same_query!(resource, status);
diesel::allow_tables_to_appear_in_same_query!(resource, sublocation);
diesel::allow_tables_to_appear_in_same_query!(resource, summary);
diesel::allow_tables_to_appear_in_same_query!(resource, supplementary_content);
diesel::allow_tables_to_appear_in_same_query!(resource, system_requirement);
diesel::allow_tables_to_appear_in_same_query!(resource, table_of_contents);
diesel::allow_tables_to_appear_in_same_query!(resource, tempo);
diesel::allow_tables_to_appear_in_same_query!(resource, temporal);
diesel::allow_tables_to_appear_in_same_query!(resource, title);
diesel::allow_tables_to_appear_in_same_query!(resource, title_detail);
diesel::allow_tables_to_appear_in_same_query!(resource, topic);
diesel::allow_tables_to_appear_in_same_query!(resource, typed_relationship);
diesel::allow_tables_to_appear_in_same_query!(resource, unit);
diesel::allow_tables_to_appear_in_same_query!(resource, usage_and_access_policy);
diesel::allow_tables_to_appear_in_same_query!(resource, video_characteristic);
diesel::allow_tables_to_appear_in_same_query!(resource, work);
diesel::allow_tables_to_appear_in_same_query!(resource, work_arrangement);
diesel::allow_tables_to_appear_in_same_query!(resource, work_content);
diesel::allow_tables_to_appear_in_same_query!(resource, work_ensemble);
diesel::allow_tables_to_appear_in_same_query!(resource, work_ensemble_size);
diesel::allow_tables_to_appear_in_same_query!(resource, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(resource, work_instrument);
diesel::allow_tables_to_appear_in_same_query!(resource, work_medium_component);
diesel::allow_tables_to_appear_in_same_query!(resource, work_music_medium);
diesel::allow_tables_to_appear_in_same_query!(resource, work_uses_medium_of_performance);
diesel::allow_tables_to_appear_in_same_query!(resource, work_voice);
diesel::allow_tables_to_appear_in_same_query!(resource_acquisition_source, resource_class);
diesel::allow_tables_to_appear_in_same_query!(resource_acquisition_source, resource_link);
diesel::allow_tables_to_appear_in_same_query!(
    resource_acquisition_source,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(resource_acquisition_source, work);
diesel::allow_tables_to_appear_in_same_query!(resource_admin_metadata, resource_agent);
diesel::allow_tables_to_appear_in_same_query!(resource_admin_metadata, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(resource_admin_metadata, resource_class);
diesel::allow_tables_to_appear_in_same_query!(resource_admin_metadata, resource_link);
diesel::allow_tables_to_appear_in_same_query!(resource_admin_metadata, resource_note);
diesel::allow_tables_to_appear_in_same_query!(resource_admin_metadata, resource_place);
diesel::allow_tables_to_appear_in_same_query!(resource_admin_metadata, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource_admin_metadata, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_admin_metadata, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_admin_metadata, work);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_aspect_ratio);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_capture);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_cartographic_attributes);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_class);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_classification);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_collection_arrangement);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_color_content);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_content_accessibility);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_contribution);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_copyright_registration);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_cover_art);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_dissertation);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_enumeration_and_chronology);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_extent);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_frequency);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_identified_by);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_illustrative_content);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_immediate_acquisition);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_issuance);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_key_mode);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_link);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_medium_of_performance);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_mode);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_music_format);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_notation);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_note);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_other_physical_format);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_pub_frequency);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_relation);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_review);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_scale);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_sound_content);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_summary);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_supplementary_content);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_table_of_contents);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_tempo);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_title);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_unit);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, resource_usage_and_access_policy);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, work);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, work_arrangement);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, work_ensemble);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, work_ensemble_size);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, work_instrument);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, work_medium_component);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, work_music_medium);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, work_uses_medium_of_performance);
diesel::allow_tables_to_appear_in_same_query!(resource_agent, work_voice);
diesel::allow_tables_to_appear_in_same_query!(resource_applied_material, resource_class);
diesel::allow_tables_to_appear_in_same_query!(resource_applied_material, resource_link);
diesel::allow_tables_to_appear_in_same_query!(
    resource_applied_material,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(resource_applied_material, work);
diesel::allow_tables_to_appear_in_same_query!(resource_aspect_ratio, resource_assigner);
diesel::allow_tables_to_appear_in_same_query!(resource_aspect_ratio, resource_class);
diesel::allow_tables_to_appear_in_same_query!(resource_aspect_ratio, resource_link);
diesel::allow_tables_to_appear_in_same_query!(resource_aspect_ratio, resource_note);
diesel::allow_tables_to_appear_in_same_query!(resource_aspect_ratio, resource_place);
diesel::allow_tables_to_appear_in_same_query!(resource_aspect_ratio, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource_aspect_ratio, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_aspect_ratio, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_aspect_ratio, work);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_capture);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_cartographic_attributes);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_class);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_classification);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_collection_arrangement);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_color_content);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_content_accessibility);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_contribution);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_copyright_registration);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_cover_art);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_dissertation);
diesel::allow_tables_to_appear_in_same_query!(
    resource_assigner,
    resource_enumeration_and_chronology
);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_extent);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_frequency);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_identified_by);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_illustrative_content);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_immediate_acquisition);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_issuance);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_key_mode);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_link);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_medium_of_performance);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_mode);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_music_format);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_notation);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_note);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_other_physical_format);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_place);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_pub_frequency);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_relation);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_review);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_scale);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_sound_content);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_summary);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_supplementary_content);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_table_of_contents);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_tempo);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_title);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_unit);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, resource_usage_and_access_policy);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, work);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, work_arrangement);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, work_ensemble);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, work_ensemble_size);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, work_instrument);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, work_medium_component);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, work_music_medium);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, work_uses_medium_of_performance);
diesel::allow_tables_to_appear_in_same_query!(resource_assigner, work_voice);
diesel::allow_tables_to_appear_in_same_query!(resource_base_material, resource_class);
diesel::allow_tables_to_appear_in_same_query!(resource_base_material, resource_link);
diesel::allow_tables_to_appear_in_same_query!(resource_base_material, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource_base_material, work);
diesel::allow_tables_to_appear_in_same_query!(resource_capture, resource_class);
diesel::allow_tables_to_appear_in_same_query!(resource_capture, resource_link);
diesel::allow_tables_to_appear_in_same_query!(resource_capture, resource_note);
diesel::allow_tables_to_appear_in_same_query!(resource_capture, resource_place);
diesel::allow_tables_to_appear_in_same_query!(resource_capture, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource_capture, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_capture, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_capture, work);
diesel::allow_tables_to_appear_in_same_query!(resource_cartographic_attributes, resource_class);
diesel::allow_tables_to_appear_in_same_query!(resource_cartographic_attributes, resource_link);
diesel::allow_tables_to_appear_in_same_query!(resource_cartographic_attributes, resource_note);
diesel::allow_tables_to_appear_in_same_query!(resource_cartographic_attributes, resource_place);
diesel::allow_tables_to_appear_in_same_query!(
    resource_cartographic_attributes,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(resource_cartographic_attributes, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_cartographic_attributes, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_cartographic_attributes, work);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_classification);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_collection_arrangement);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_color_content);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_content_accessibility);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_contribution);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_copyright_registration);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_cover_art);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_dissertation);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_electronic_locator);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_enumeration_and_chronology);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_extent);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_frequency);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_genre_form);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_geographic_coverage);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_identified_by);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_illustrative_content);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_immediate_acquisition);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_intended_audience);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_issuance);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_key_mode);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_language);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_link);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_material);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_media);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_medium_of_performance);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_mode);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_music_format);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_notation);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_note);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_origin_place);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_other_physical_format);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_place);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_pub_frequency);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_relation);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_relationship);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_review);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_scale);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_sound_content);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_subject);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_summary);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_supplementary_content);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_table_of_contents);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_tempo);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_title);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_unit);
diesel::allow_tables_to_appear_in_same_query!(resource_class, resource_usage_and_access_policy);
diesel::allow_tables_to_appear_in_same_query!(resource_class, review);
diesel::allow_tables_to_appear_in_same_query!(resource_class, role);
diesel::allow_tables_to_appear_in_same_query!(resource_class, scale);
diesel::allow_tables_to_appear_in_same_query!(resource_class, sound_characteristic);
diesel::allow_tables_to_appear_in_same_query!(resource_class, sound_content);
diesel::allow_tables_to_appear_in_same_query!(resource_class, source);
diesel::allow_tables_to_appear_in_same_query!(resource_class, status);
diesel::allow_tables_to_appear_in_same_query!(resource_class, sublocation);
diesel::allow_tables_to_appear_in_same_query!(resource_class, summary);
diesel::allow_tables_to_appear_in_same_query!(resource_class, supplementary_content);
diesel::allow_tables_to_appear_in_same_query!(resource_class, system_requirement);
diesel::allow_tables_to_appear_in_same_query!(resource_class, table_of_contents);
diesel::allow_tables_to_appear_in_same_query!(resource_class, tempo);
diesel::allow_tables_to_appear_in_same_query!(resource_class, temporal);
diesel::allow_tables_to_appear_in_same_query!(resource_class, title);
diesel::allow_tables_to_appear_in_same_query!(resource_class, title_detail);
diesel::allow_tables_to_appear_in_same_query!(resource_class, topic);
diesel::allow_tables_to_appear_in_same_query!(resource_class, typed_relationship);
diesel::allow_tables_to_appear_in_same_query!(resource_class, unit);
diesel::allow_tables_to_appear_in_same_query!(resource_class, usage_and_access_policy);
diesel::allow_tables_to_appear_in_same_query!(resource_class, video_characteristic);
diesel::allow_tables_to_appear_in_same_query!(resource_class, work);
diesel::allow_tables_to_appear_in_same_query!(resource_class, work_arrangement);
diesel::allow_tables_to_appear_in_same_query!(resource_class, work_content);
diesel::allow_tables_to_appear_in_same_query!(resource_class, work_ensemble);
diesel::allow_tables_to_appear_in_same_query!(resource_class, work_ensemble_size);
diesel::allow_tables_to_appear_in_same_query!(resource_class, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(resource_class, work_instrument);
diesel::allow_tables_to_appear_in_same_query!(resource_class, work_medium_component);
diesel::allow_tables_to_appear_in_same_query!(resource_class, work_music_medium);
diesel::allow_tables_to_appear_in_same_query!(resource_class, work_uses_medium_of_performance);
diesel::allow_tables_to_appear_in_same_query!(resource_class, work_voice);
diesel::allow_tables_to_appear_in_same_query!(resource_classification, resource_link);
diesel::allow_tables_to_appear_in_same_query!(resource_classification, resource_note);
diesel::allow_tables_to_appear_in_same_query!(resource_classification, resource_place);
diesel::allow_tables_to_appear_in_same_query!(resource_classification, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource_classification, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_classification, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_classification, work);
diesel::allow_tables_to_appear_in_same_query!(resource_collection_arrangement, resource_link);
diesel::allow_tables_to_appear_in_same_query!(resource_collection_arrangement, resource_note);
diesel::allow_tables_to_appear_in_same_query!(resource_collection_arrangement, resource_place);
diesel::allow_tables_to_appear_in_same_query!(
    resource_collection_arrangement,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(resource_collection_arrangement, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_collection_arrangement, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_collection_arrangement, work);
diesel::allow_tables_to_appear_in_same_query!(resource_color_content, resource_link);
diesel::allow_tables_to_appear_in_same_query!(resource_color_content, resource_note);
diesel::allow_tables_to_appear_in_same_query!(resource_color_content, resource_place);
diesel::allow_tables_to_appear_in_same_query!(resource_color_content, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource_color_content, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_color_content, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_color_content, work);
diesel::allow_tables_to_appear_in_same_query!(resource_content_accessibility, resource_link);
diesel::allow_tables_to_appear_in_same_query!(resource_content_accessibility, resource_note);
diesel::allow_tables_to_appear_in_same_query!(resource_content_accessibility, resource_place);
diesel::allow_tables_to_appear_in_same_query!(
    resource_content_accessibility,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(resource_content_accessibility, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_content_accessibility, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_content_accessibility, work);
diesel::allow_tables_to_appear_in_same_query!(resource_contribution, resource_link);
diesel::allow_tables_to_appear_in_same_query!(resource_contribution, resource_note);
diesel::allow_tables_to_appear_in_same_query!(resource_contribution, resource_place);
diesel::allow_tables_to_appear_in_same_query!(resource_contribution, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource_contribution, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_contribution, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_contribution, work);
diesel::allow_tables_to_appear_in_same_query!(resource_copyright_registration, resource_link);
diesel::allow_tables_to_appear_in_same_query!(resource_copyright_registration, resource_note);
diesel::allow_tables_to_appear_in_same_query!(resource_copyright_registration, resource_place);
diesel::allow_tables_to_appear_in_same_query!(
    resource_copyright_registration,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(resource_copyright_registration, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_copyright_registration, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_copyright_registration, work);
diesel::allow_tables_to_appear_in_same_query!(resource_cover_art, resource_link);
diesel::allow_tables_to_appear_in_same_query!(resource_cover_art, resource_note);
diesel::allow_tables_to_appear_in_same_query!(resource_cover_art, resource_place);
diesel::allow_tables_to_appear_in_same_query!(resource_cover_art, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource_cover_art, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_cover_art, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_cover_art, work);
diesel::allow_tables_to_appear_in_same_query!(resource_dissertation, resource_link);
diesel::allow_tables_to_appear_in_same_query!(resource_dissertation, resource_note);
diesel::allow_tables_to_appear_in_same_query!(resource_dissertation, resource_place);
diesel::allow_tables_to_appear_in_same_query!(resource_dissertation, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource_dissertation, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_dissertation, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_dissertation, work);
diesel::allow_tables_to_appear_in_same_query!(resource_electronic_locator, resource_link);
diesel::allow_tables_to_appear_in_same_query!(
    resource_electronic_locator,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(resource_electronic_locator, work);
diesel::allow_tables_to_appear_in_same_query!(resource_enumeration_and_chronology, resource_link);
diesel::allow_tables_to_appear_in_same_query!(resource_enumeration_and_chronology, resource_note);
diesel::allow_tables_to_appear_in_same_query!(resource_enumeration_and_chronology, resource_place);
diesel::allow_tables_to_appear_in_same_query!(
    resource_enumeration_and_chronology,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(resource_enumeration_and_chronology, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_enumeration_and_chronology, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_enumeration_and_chronology, work);
diesel::allow_tables_to_appear_in_same_query!(resource_extent, resource_link);
diesel::allow_tables_to_appear_in_same_query!(resource_extent, resource_note);
diesel::allow_tables_to_appear_in_same_query!(resource_extent, resource_place);
diesel::allow_tables_to_appear_in_same_query!(resource_extent, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource_extent, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_extent, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_extent, work);
diesel::allow_tables_to_appear_in_same_query!(resource_frequency, resource_link);
diesel::allow_tables_to_appear_in_same_query!(resource_frequency, resource_note);
diesel::allow_tables_to_appear_in_same_query!(resource_frequency, resource_place);
diesel::allow_tables_to_appear_in_same_query!(resource_frequency, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource_frequency, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_frequency, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_frequency, work);
diesel::allow_tables_to_appear_in_same_query!(resource_genre_form, resource_link);
diesel::allow_tables_to_appear_in_same_query!(resource_genre_form, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource_genre_form, work);
diesel::allow_tables_to_appear_in_same_query!(resource_geographic_coverage, resource_link);
diesel::allow_tables_to_appear_in_same_query!(
    resource_geographic_coverage,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(resource_geographic_coverage, work);
diesel::allow_tables_to_appear_in_same_query!(resource_identified_by, resource_link);
diesel::allow_tables_to_appear_in_same_query!(resource_identified_by, resource_note);
diesel::allow_tables_to_appear_in_same_query!(resource_identified_by, resource_place);
diesel::allow_tables_to_appear_in_same_query!(resource_identified_by, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource_identified_by, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_identified_by, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_identified_by, work);
diesel::allow_tables_to_appear_in_same_query!(resource_illustrative_content, resource_link);
diesel::allow_tables_to_appear_in_same_query!(resource_illustrative_content, resource_note);
diesel::allow_tables_to_appear_in_same_query!(resource_illustrative_content, resource_place);
diesel::allow_tables_to_appear_in_same_query!(
    resource_illustrative_content,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(resource_illustrative_content, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_illustrative_content, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_illustrative_content, work);
diesel::allow_tables_to_appear_in_same_query!(resource_immediate_acquisition, resource_link);
diesel::allow_tables_to_appear_in_same_query!(resource_immediate_acquisition, resource_note);
diesel::allow_tables_to_appear_in_same_query!(resource_immediate_acquisition, resource_place);
diesel::allow_tables_to_appear_in_same_query!(
    resource_immediate_acquisition,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(resource_immediate_acquisition, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_immediate_acquisition, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_immediate_acquisition, work);
diesel::allow_tables_to_appear_in_same_query!(resource_intended_audience, resource_link);
diesel::allow_tables_to_appear_in_same_query!(
    resource_intended_audience,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(resource_intended_audience, work);
diesel::allow_tables_to_appear_in_same_query!(resource_issuance, resource_link);
diesel::allow_tables_to_appear_in_same_query!(resource_issuance, resource_note);
diesel::allow_tables_to_appear_in_same_query!(resource_issuance, resource_place);
diesel::allow_tables_to_appear_in_same_query!(resource_issuance, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource_issuance, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_issuance, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_issuance, work);
diesel::allow_tables_to_appear_in_same_query!(resource_key_mode, resource_link);
diesel::allow_tables_to_appear_in_same_query!(resource_key_mode, resource_note);
diesel::allow_tables_to_appear_in_same_query!(resource_key_mode, resource_place);
diesel::allow_tables_to_appear_in_same_query!(resource_key_mode, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource_key_mode, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_key_mode, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_key_mode, work);
diesel::allow_tables_to_appear_in_same_query!(resource_language, resource_link);
diesel::allow_tables_to_appear_in_same_query!(resource_language, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource_language, work);
diesel::allow_tables_to_appear_in_same_query!(resource_link, resource_material);
diesel::allow_tables_to_appear_in_same_query!(resource_link, resource_media);
diesel::allow_tables_to_appear_in_same_query!(resource_link, resource_medium_of_performance);
diesel::allow_tables_to_appear_in_same_query!(resource_link, resource_mode);
diesel::allow_tables_to_appear_in_same_query!(resource_link, resource_music_format);
diesel::allow_tables_to_appear_in_same_query!(resource_link, resource_notation);
diesel::allow_tables_to_appear_in_same_query!(resource_link, resource_note);
diesel::allow_tables_to_appear_in_same_query!(resource_link, resource_origin_place);
diesel::allow_tables_to_appear_in_same_query!(resource_link, resource_other_physical_format);
diesel::allow_tables_to_appear_in_same_query!(resource_link, resource_place);
diesel::allow_tables_to_appear_in_same_query!(resource_link, resource_pub_frequency);
diesel::allow_tables_to_appear_in_same_query!(resource_link, resource_relation);
diesel::allow_tables_to_appear_in_same_query!(resource_link, resource_relationship);
diesel::allow_tables_to_appear_in_same_query!(resource_link, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource_link, resource_review);
diesel::allow_tables_to_appear_in_same_query!(resource_link, resource_scale);
diesel::allow_tables_to_appear_in_same_query!(resource_link, resource_sound_content);
diesel::allow_tables_to_appear_in_same_query!(resource_link, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_link, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_link, resource_subject);
diesel::allow_tables_to_appear_in_same_query!(resource_link, resource_summary);
diesel::allow_tables_to_appear_in_same_query!(resource_link, resource_supplementary_content);
diesel::allow_tables_to_appear_in_same_query!(resource_link, resource_table_of_contents);
diesel::allow_tables_to_appear_in_same_query!(resource_link, resource_tempo);
diesel::allow_tables_to_appear_in_same_query!(resource_link, resource_title);
diesel::allow_tables_to_appear_in_same_query!(resource_link, resource_unit);
diesel::allow_tables_to_appear_in_same_query!(resource_link, resource_usage_and_access_policy);
diesel::allow_tables_to_appear_in_same_query!(resource_link, review);
diesel::allow_tables_to_appear_in_same_query!(resource_link, role);
diesel::allow_tables_to_appear_in_same_query!(resource_link, scale);
diesel::allow_tables_to_appear_in_same_query!(resource_link, sound_characteristic);
diesel::allow_tables_to_appear_in_same_query!(resource_link, sound_content);
diesel::allow_tables_to_appear_in_same_query!(resource_link, source);
diesel::allow_tables_to_appear_in_same_query!(resource_link, status);
diesel::allow_tables_to_appear_in_same_query!(resource_link, sublocation);
diesel::allow_tables_to_appear_in_same_query!(resource_link, summary);
diesel::allow_tables_to_appear_in_same_query!(resource_link, supplementary_content);
diesel::allow_tables_to_appear_in_same_query!(resource_link, system_requirement);
diesel::allow_tables_to_appear_in_same_query!(resource_link, table_of_contents);
diesel::allow_tables_to_appear_in_same_query!(resource_link, tempo);
diesel::allow_tables_to_appear_in_same_query!(resource_link, temporal);
diesel::allow_tables_to_appear_in_same_query!(resource_link, title);
diesel::allow_tables_to_appear_in_same_query!(resource_link, title_detail);
diesel::allow_tables_to_appear_in_same_query!(resource_link, topic);
diesel::allow_tables_to_appear_in_same_query!(resource_link, typed_relationship);
diesel::allow_tables_to_appear_in_same_query!(resource_link, unit);
diesel::allow_tables_to_appear_in_same_query!(resource_link, usage_and_access_policy);
diesel::allow_tables_to_appear_in_same_query!(resource_link, video_characteristic);
diesel::allow_tables_to_appear_in_same_query!(resource_link, work);
diesel::allow_tables_to_appear_in_same_query!(resource_link, work_arrangement);
diesel::allow_tables_to_appear_in_same_query!(resource_link, work_content);
diesel::allow_tables_to_appear_in_same_query!(resource_link, work_ensemble);
diesel::allow_tables_to_appear_in_same_query!(resource_link, work_ensemble_size);
diesel::allow_tables_to_appear_in_same_query!(resource_link, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(resource_link, work_instrument);
diesel::allow_tables_to_appear_in_same_query!(resource_link, work_medium_component);
diesel::allow_tables_to_appear_in_same_query!(resource_link, work_music_medium);
diesel::allow_tables_to_appear_in_same_query!(resource_link, work_uses_medium_of_performance);
diesel::allow_tables_to_appear_in_same_query!(resource_link, work_voice);
diesel::allow_tables_to_appear_in_same_query!(resource_material, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource_material, work);
diesel::allow_tables_to_appear_in_same_query!(resource_media, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource_media, work);
diesel::allow_tables_to_appear_in_same_query!(resource_medium_of_performance, resource_note);
diesel::allow_tables_to_appear_in_same_query!(resource_medium_of_performance, resource_place);
diesel::allow_tables_to_appear_in_same_query!(
    resource_medium_of_performance,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(resource_medium_of_performance, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_medium_of_performance, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_medium_of_performance, work);
diesel::allow_tables_to_appear_in_same_query!(resource_mode, resource_note);
diesel::allow_tables_to_appear_in_same_query!(resource_mode, resource_place);
diesel::allow_tables_to_appear_in_same_query!(resource_mode, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource_mode, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_mode, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_mode, work);
diesel::allow_tables_to_appear_in_same_query!(resource_music_format, resource_note);
diesel::allow_tables_to_appear_in_same_query!(resource_music_format, resource_place);
diesel::allow_tables_to_appear_in_same_query!(resource_music_format, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource_music_format, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_music_format, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_music_format, work);
diesel::allow_tables_to_appear_in_same_query!(resource_notation, resource_note);
diesel::allow_tables_to_appear_in_same_query!(resource_notation, resource_place);
diesel::allow_tables_to_appear_in_same_query!(resource_notation, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource_notation, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_notation, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_notation, work);
diesel::allow_tables_to_appear_in_same_query!(resource_note, resource_other_physical_format);
diesel::allow_tables_to_appear_in_same_query!(resource_note, resource_place);
diesel::allow_tables_to_appear_in_same_query!(resource_note, resource_pub_frequency);
diesel::allow_tables_to_appear_in_same_query!(resource_note, resource_relation);
diesel::allow_tables_to_appear_in_same_query!(resource_note, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource_note, resource_review);
diesel::allow_tables_to_appear_in_same_query!(resource_note, resource_scale);
diesel::allow_tables_to_appear_in_same_query!(resource_note, resource_sound_content);
diesel::allow_tables_to_appear_in_same_query!(resource_note, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_note, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_note, resource_summary);
diesel::allow_tables_to_appear_in_same_query!(resource_note, resource_supplementary_content);
diesel::allow_tables_to_appear_in_same_query!(resource_note, resource_table_of_contents);
diesel::allow_tables_to_appear_in_same_query!(resource_note, resource_tempo);
diesel::allow_tables_to_appear_in_same_query!(resource_note, resource_title);
diesel::allow_tables_to_appear_in_same_query!(resource_note, resource_unit);
diesel::allow_tables_to_appear_in_same_query!(resource_note, resource_usage_and_access_policy);
diesel::allow_tables_to_appear_in_same_query!(resource_note, work);
diesel::allow_tables_to_appear_in_same_query!(resource_note, work_arrangement);
diesel::allow_tables_to_appear_in_same_query!(resource_note, work_ensemble);
diesel::allow_tables_to_appear_in_same_query!(resource_note, work_ensemble_size);
diesel::allow_tables_to_appear_in_same_query!(resource_note, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(resource_note, work_instrument);
diesel::allow_tables_to_appear_in_same_query!(resource_note, work_medium_component);
diesel::allow_tables_to_appear_in_same_query!(resource_note, work_music_medium);
diesel::allow_tables_to_appear_in_same_query!(resource_note, work_uses_medium_of_performance);
diesel::allow_tables_to_appear_in_same_query!(resource_note, work_voice);
diesel::allow_tables_to_appear_in_same_query!(resource_origin_place, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource_origin_place, work);
diesel::allow_tables_to_appear_in_same_query!(resource_other_physical_format, resource_place);
diesel::allow_tables_to_appear_in_same_query!(
    resource_other_physical_format,
    resource_relationship_both
);
diesel::allow_tables_to_appear_in_same_query!(resource_other_physical_format, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_other_physical_format, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_other_physical_format, title_detail);
diesel::allow_tables_to_appear_in_same_query!(resource_other_physical_format, work);
diesel::allow_tables_to_appear_in_same_query!(resource_other_physical_format, work_arrangement);
diesel::allow_tables_to_appear_in_same_query!(resource_other_physical_format, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(resource_place, resource_pub_frequency);
diesel::allow_tables_to_appear_in_same_query!(resource_place, resource_relation);
diesel::allow_tables_to_appear_in_same_query!(resource_place, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource_place, resource_review);
diesel::allow_tables_to_appear_in_same_query!(resource_place, resource_scale);
diesel::allow_tables_to_appear_in_same_query!(resource_place, resource_sound_content);
diesel::allow_tables_to_appear_in_same_query!(resource_place, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_place, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_place, resource_summary);
diesel::allow_tables_to_appear_in_same_query!(resource_place, resource_supplementary_content);
diesel::allow_tables_to_appear_in_same_query!(resource_place, resource_table_of_contents);
diesel::allow_tables_to_appear_in_same_query!(resource_place, resource_tempo);
diesel::allow_tables_to_appear_in_same_query!(resource_place, resource_title);
diesel::allow_tables_to_appear_in_same_query!(resource_place, resource_unit);
diesel::allow_tables_to_appear_in_same_query!(resource_place, resource_usage_and_access_policy);
diesel::allow_tables_to_appear_in_same_query!(resource_place, work);
diesel::allow_tables_to_appear_in_same_query!(resource_place, work_arrangement);
diesel::allow_tables_to_appear_in_same_query!(resource_place, work_ensemble);
diesel::allow_tables_to_appear_in_same_query!(resource_place, work_ensemble_size);
diesel::allow_tables_to_appear_in_same_query!(resource_place, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(resource_place, work_instrument);
diesel::allow_tables_to_appear_in_same_query!(resource_place, work_medium_component);
diesel::allow_tables_to_appear_in_same_query!(resource_place, work_music_medium);
diesel::allow_tables_to_appear_in_same_query!(resource_place, work_uses_medium_of_performance);
diesel::allow_tables_to_appear_in_same_query!(resource_place, work_voice);
diesel::allow_tables_to_appear_in_same_query!(resource_pub_frequency, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource_pub_frequency, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_pub_frequency, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_pub_frequency, work);
diesel::allow_tables_to_appear_in_same_query!(resource_relation, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource_relation, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_relation, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_relation, work);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship, resource_relationship_both);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, resource_review);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, resource_scale);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, resource_sound_content);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, resource_subject);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, resource_summary);
diesel::allow_tables_to_appear_in_same_query!(
    resource_relationship_both,
    resource_supplementary_content
);
diesel::allow_tables_to_appear_in_same_query!(
    resource_relationship_both,
    resource_table_of_contents
);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, resource_tempo);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, resource_title);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, resource_unit);
diesel::allow_tables_to_appear_in_same_query!(
    resource_relationship_both,
    resource_usage_and_access_policy
);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, review);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, role);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, scale);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, sound_characteristic);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, sound_content);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, source);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, status);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, sublocation);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, summary);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, supplementary_content);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, system_requirement);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, table_of_contents);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, tempo);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, temporal);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, title);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, title_detail);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, topic);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, typed_relationship);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, unit);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, usage_and_access_policy);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, video_characteristic);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, work);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, work_arrangement);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, work_content);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, work_ensemble);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, work_ensemble_size);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, work_instrument);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, work_medium_component);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, work_music_medium);
diesel::allow_tables_to_appear_in_same_query!(
    resource_relationship_both,
    work_uses_medium_of_performance
);
diesel::allow_tables_to_appear_in_same_query!(resource_relationship_both, work_voice);
diesel::allow_tables_to_appear_in_same_query!(resource_review, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_review, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_review, review);
diesel::allow_tables_to_appear_in_same_query!(resource_review, work);
diesel::allow_tables_to_appear_in_same_query!(resource_scale, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_scale, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_scale, scale);
diesel::allow_tables_to_appear_in_same_query!(resource_scale, work);
diesel::allow_tables_to_appear_in_same_query!(resource_sound_content, resource_source);
diesel::allow_tables_to_appear_in_same_query!(resource_sound_content, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_sound_content, sound_content);
diesel::allow_tables_to_appear_in_same_query!(resource_sound_content, work);
diesel::allow_tables_to_appear_in_same_query!(resource_source, resource_status);
diesel::allow_tables_to_appear_in_same_query!(resource_source, resource_summary);
diesel::allow_tables_to_appear_in_same_query!(resource_source, resource_supplementary_content);
diesel::allow_tables_to_appear_in_same_query!(resource_source, resource_table_of_contents);
diesel::allow_tables_to_appear_in_same_query!(resource_source, resource_tempo);
diesel::allow_tables_to_appear_in_same_query!(resource_source, resource_title);
diesel::allow_tables_to_appear_in_same_query!(resource_source, resource_unit);
diesel::allow_tables_to_appear_in_same_query!(resource_source, resource_usage_and_access_policy);
diesel::allow_tables_to_appear_in_same_query!(resource_source, source);
diesel::allow_tables_to_appear_in_same_query!(resource_source, work);
diesel::allow_tables_to_appear_in_same_query!(resource_source, work_arrangement);
diesel::allow_tables_to_appear_in_same_query!(resource_source, work_ensemble);
diesel::allow_tables_to_appear_in_same_query!(resource_source, work_ensemble_size);
diesel::allow_tables_to_appear_in_same_query!(resource_source, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(resource_source, work_instrument);
diesel::allow_tables_to_appear_in_same_query!(resource_source, work_medium_component);
diesel::allow_tables_to_appear_in_same_query!(resource_source, work_music_medium);
diesel::allow_tables_to_appear_in_same_query!(resource_source, work_uses_medium_of_performance);
diesel::allow_tables_to_appear_in_same_query!(resource_source, work_voice);
diesel::allow_tables_to_appear_in_same_query!(resource_status, resource_summary);
diesel::allow_tables_to_appear_in_same_query!(resource_status, resource_supplementary_content);
diesel::allow_tables_to_appear_in_same_query!(resource_status, resource_table_of_contents);
diesel::allow_tables_to_appear_in_same_query!(resource_status, resource_tempo);
diesel::allow_tables_to_appear_in_same_query!(resource_status, resource_title);
diesel::allow_tables_to_appear_in_same_query!(resource_status, resource_unit);
diesel::allow_tables_to_appear_in_same_query!(resource_status, resource_usage_and_access_policy);
diesel::allow_tables_to_appear_in_same_query!(resource_status, status);
diesel::allow_tables_to_appear_in_same_query!(resource_status, work);
diesel::allow_tables_to_appear_in_same_query!(resource_status, work_arrangement);
diesel::allow_tables_to_appear_in_same_query!(resource_status, work_ensemble);
diesel::allow_tables_to_appear_in_same_query!(resource_status, work_ensemble_size);
diesel::allow_tables_to_appear_in_same_query!(resource_status, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(resource_status, work_instrument);
diesel::allow_tables_to_appear_in_same_query!(resource_status, work_medium_component);
diesel::allow_tables_to_appear_in_same_query!(resource_status, work_music_medium);
diesel::allow_tables_to_appear_in_same_query!(resource_status, work_uses_medium_of_performance);
diesel::allow_tables_to_appear_in_same_query!(resource_status, work_voice);
diesel::allow_tables_to_appear_in_same_query!(resource_subject, work);
diesel::allow_tables_to_appear_in_same_query!(resource_summary, summary);
diesel::allow_tables_to_appear_in_same_query!(resource_summary, work);
diesel::allow_tables_to_appear_in_same_query!(
    resource_supplementary_content,
    supplementary_content
);
diesel::allow_tables_to_appear_in_same_query!(resource_supplementary_content, work);
diesel::allow_tables_to_appear_in_same_query!(resource_table_of_contents, table_of_contents);
diesel::allow_tables_to_appear_in_same_query!(resource_table_of_contents, work);
diesel::allow_tables_to_appear_in_same_query!(resource_tempo, tempo);
diesel::allow_tables_to_appear_in_same_query!(resource_tempo, work);
diesel::allow_tables_to_appear_in_same_query!(resource_title, title);
diesel::allow_tables_to_appear_in_same_query!(resource_title, work);
diesel::allow_tables_to_appear_in_same_query!(resource_unit, unit);
diesel::allow_tables_to_appear_in_same_query!(resource_unit, work);
diesel::allow_tables_to_appear_in_same_query!(
    resource_usage_and_access_policy,
    usage_and_access_policy
);
diesel::allow_tables_to_appear_in_same_query!(resource_usage_and_access_policy, work);
diesel::allow_tables_to_appear_in_same_query!(title_detail, work);
diesel::allow_tables_to_appear_in_same_query!(title_detail, work_arrangement);
diesel::allow_tables_to_appear_in_same_query!(title_detail, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(work, work_arrangement);
diesel::allow_tables_to_appear_in_same_query!(work, work_content);
diesel::allow_tables_to_appear_in_same_query!(work, work_ensemble);
diesel::allow_tables_to_appear_in_same_query!(work, work_ensemble_size);
diesel::allow_tables_to_appear_in_same_query!(work, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(work, work_instrument);
diesel::allow_tables_to_appear_in_same_query!(work, work_medium_component);
diesel::allow_tables_to_appear_in_same_query!(work, work_music_medium);
diesel::allow_tables_to_appear_in_same_query!(work, work_uses_medium_of_performance);
diesel::allow_tables_to_appear_in_same_query!(work, work_voice);
diesel::allow_tables_to_appear_in_same_query!(work_arrangement, work_content);
diesel::allow_tables_to_appear_in_same_query!(work_arrangement, work_ensemble);
diesel::allow_tables_to_appear_in_same_query!(work_arrangement, work_ensemble_size);
diesel::allow_tables_to_appear_in_same_query!(work_arrangement, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(work_arrangement, work_instrument);
diesel::allow_tables_to_appear_in_same_query!(work_arrangement, work_medium_component);
diesel::allow_tables_to_appear_in_same_query!(work_arrangement, work_music_medium);
diesel::allow_tables_to_appear_in_same_query!(work_arrangement, work_uses_medium_of_performance);
diesel::allow_tables_to_appear_in_same_query!(work_arrangement, work_voice);
diesel::allow_tables_to_appear_in_same_query!(work_content, work_ensemble);
diesel::allow_tables_to_appear_in_same_query!(work_content, work_ensemble_size);
diesel::allow_tables_to_appear_in_same_query!(work_content, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(work_content, work_instrument);
diesel::allow_tables_to_appear_in_same_query!(work_content, work_medium_component);
diesel::allow_tables_to_appear_in_same_query!(work_content, work_music_medium);
diesel::allow_tables_to_appear_in_same_query!(work_content, work_uses_medium_of_performance);
diesel::allow_tables_to_appear_in_same_query!(work_content, work_voice);
diesel::allow_tables_to_appear_in_same_query!(work_ensemble, work_ensemble_size);
diesel::allow_tables_to_appear_in_same_query!(work_ensemble, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(work_ensemble, work_instrument);
diesel::allow_tables_to_appear_in_same_query!(work_ensemble, work_medium_component);
diesel::allow_tables_to_appear_in_same_query!(work_ensemble, work_music_medium);
diesel::allow_tables_to_appear_in_same_query!(work_ensemble, work_uses_medium_of_performance);
diesel::allow_tables_to_appear_in_same_query!(work_ensemble, work_voice);
diesel::allow_tables_to_appear_in_same_query!(work_ensemble_size, work_has_instance);
diesel::allow_tables_to_appear_in_same_query!(work_ensemble_size, work_instrument);
diesel::allow_tables_to_appear_in_same_query!(work_ensemble_size, work_medium_component);
diesel::allow_tables_to_appear_in_same_query!(work_ensemble_size, work_music_medium);
diesel::allow_tables_to_appear_in_same_query!(work_ensemble_size, work_uses_medium_of_performance);
diesel::allow_tables_to_appear_in_same_query!(work_ensemble_size, work_voice);
diesel::allow_tables_to_appear_in_same_query!(work_has_instance, work_instrument);
diesel::allow_tables_to_appear_in_same_query!(work_has_instance, work_medium_component);
diesel::allow_tables_to_appear_in_same_query!(work_has_instance, work_music_medium);
diesel::allow_tables_to_appear_in_same_query!(work_has_instance, work_uses_medium_of_performance);
diesel::allow_tables_to_appear_in_same_query!(work_has_instance, work_voice);
diesel::allow_tables_to_appear_in_same_query!(work_instrument, work_medium_component);
diesel::allow_tables_to_appear_in_same_query!(work_instrument, work_music_medium);
diesel::allow_tables_to_appear_in_same_query!(work_instrument, work_uses_medium_of_performance);
diesel::allow_tables_to_appear_in_same_query!(work_instrument, work_voice);
diesel::allow_tables_to_appear_in_same_query!(work_medium_component, work_music_medium);
diesel::allow_tables_to_appear_in_same_query!(
    work_medium_component,
    work_uses_medium_of_performance
);
diesel::allow_tables_to_appear_in_same_query!(work_medium_component, work_voice);
diesel::allow_tables_to_appear_in_same_query!(work_music_medium, work_uses_medium_of_performance);
diesel::allow_tables_to_appear_in_same_query!(work_music_medium, work_voice);
diesel::allow_tables_to_appear_in_same_query!(work_uses_medium_of_performance, work_voice);
