// @generated from ontology/bibframe-3.0.1.rdf by `cargo run -p bibframe_diesel_codegen`.

use crate::models::Resource;
use crate::schema::*;
use diesel::prelude::*;

/// Designation of the descriptive content of the metadata
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = description_level, belongs_to(Resource, foreign_key = id))]
pub struct DescriptionLevel {
    pub id: i64,
}

/// Type of relationship between resources
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = relationship, belongs_to(Resource, foreign_key = id))]
pub struct Relationship {
    pub id: i64,
}

/// Resource reflecting a conceptual essence of a cataloging resource
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = work, belongs_to(Resource, foreign_key = id))]
pub struct Work {
    pub id: i64,
}

/// Resource reflecting an individual, material embodiment of a Work
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = instance, belongs_to(Resource, foreign_key = id))]
pub struct Instance {
    pub id: i64,
}

/// Single example of an Instance
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = item, belongs_to(Resource, foreign_key = id))]
pub struct Item {
    pub id: i64,
}

/// An abstract resource that functions as a bridge between two Works
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = hub, belongs_to(Resource, foreign_key = id))]
pub struct Hub {
    pub id: i64,
}

/// Information, usually in textual form, on attributes of a resource or some aspect of a resource
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = note, belongs_to(Resource, foreign_key = id))]
pub struct Note {
    pub id: i64,
}

/// Token or name that is associated with a resource, such as a URI or an ISBN
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = identifier, belongs_to(Resource, foreign_key = id))]
pub struct Identifier {
    pub id: i64,
}

/// Units in which a value is expressed
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = unit, belongs_to(Resource, foreign_key = id))]
pub struct Unit {
    pub id: i64,
}

/// Function played or provided by a contributor, e.g., author or illustrator
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = role, belongs_to(Resource, foreign_key = id))]
pub struct Role {
    pub id: i64,
}

/// Resource from which value or label came or was derived
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = source, belongs_to(Resource, foreign_key = id))]
pub struct Source {
    pub id: i64,
}

/// Designation of the validity or position of something, e.g., whether something is incorrect or available
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = status, belongs_to(Resource, foreign_key = id))]
pub struct Status {
    pub id: i64,
}

/// Associated resource and its relationship to the resource being described
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = relation, belongs_to(Resource, foreign_key = id))]
pub struct Relation {
    pub id: i64,
}

/// Entity having a role in a resource, such as a person or organization
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = agent, belongs_to(Resource, foreign_key = id))]
pub struct Agent {
    pub id: i64,
}

/// Concept or area of knowledge
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = topic, belongs_to(Resource, foreign_key = id))]
pub struct Topic {
    pub id: i64,
}

/// Chronological period
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = temporal, belongs_to(Resource, foreign_key = id))]
pub struct Temporal {
    pub id: i64,
}

/// Geographic location
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = place, belongs_to(Resource, foreign_key = id))]
pub struct Place {
    pub id: i64,
}

/// Something that happens at a certain time and location, such as a performance, speech, or athletic event
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = event, belongs_to(Resource, foreign_key = id))]
pub struct Event {
    pub id: i64,
}

/// Agent and role with respect to the resource being described
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = contribution, belongs_to(Resource, foreign_key = id))]
pub struct Contribution {
    pub id: i64,
}

/// Categorization reflecting the fundamental form of communication in which the content is expressed and the human sense through which it is intended to be perceived
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = content, belongs_to(Resource, foreign_key = id))]
pub struct Content {
    pub id: i64,
}

/// Categorization reflecting the general type of intermediation device required to view, play, run, etc., the content of a resource
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = media, belongs_to(Resource, foreign_key = id))]
pub struct Media {
    pub id: i64,
}

/// Categorization reflecting the format of the storage medium and housing of a carrier
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = carrier, belongs_to(Resource, foreign_key = id))]
pub struct Carrier {
    pub id: i64,
}

/// Form category or genre to which a resource belongs
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = genre_form, belongs_to(Resource, foreign_key = id))]
pub struct GenreForm {
    pub id: i64,
}

/// Title information relating to a resource: work title, preferred title, instance title, transcribed title, translated title, variant form of title, etc.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = title, belongs_to(Resource, foreign_key = id))]
pub struct Title {
    pub id: i64,
}

/// Language entity
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = language, belongs_to(Resource, foreign_key = id))]
pub struct Language {
    pub id: i64,
}

/// Summary statement of the medium for a musical work
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = music_medium, belongs_to(Resource, foreign_key = id))]
pub struct MusicMedium {
    pub id: i64,
}

/// Instrument for which a musical work is appropriate
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = music_instrument, belongs_to(Resource, foreign_key = id))]
pub struct MusicInstrument {
    pub id: i64,
}

/// Composition of the ensemble, including the size of the ensemble and the medium of performance components
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = ensemble, belongs_to(Resource, foreign_key = id))]
pub struct Ensemble {
    pub id: i64,
}

/// Voice for which a musical work is appropriate
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = music_voice, belongs_to(Resource, foreign_key = id))]
pub struct MusicVoice {
    pub id: i64,
}

/// Geographic coverage of the content of the resource
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = geographic_coverage, belongs_to(Resource, foreign_key = id))]
pub struct GeographicCoverage {
    pub id: i64,
}

/// Information that identifies the specific intended or target audience or intellectual level for which the content described is considered appropriate; also used to record interest and motivation levels and special learner characteristics
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = intended_audience, belongs_to(Resource, foreign_key = id))]
pub struct IntendedAudience {
    pub id: i64,
}

/// Information about the organization and arrangement of a collection of items
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = collection_arrangement, belongs_to(Resource, foreign_key = id))]
pub struct CollectionArrangement {
    pub id: i64,
}

/// Information about a work presented as part of the formal requirements for an academic degree
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = dissertation, belongs_to(Resource, foreign_key = id))]
pub struct Dissertation {
    pub id: i64,
}

/// Description of the content of a resource, such as an abstract, summary, etc.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = summary, belongs_to(Resource, foreign_key = id))]
pub struct Summary {
    pub id: i64,
}

/// Information about place and date associated with the capture (i.e., recording, filming, etc.) of the content of a resource
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = capture, belongs_to(Resource, foreign_key = id))]
pub struct Capture {
    pub id: i64,
}

/// Information on the alphabet, script, or symbol system used to convey the content of the resource, including specialized scripts, typefaces, tactile notation, movement notation, and musical notation
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = notation, belongs_to(Resource, foreign_key = id))]
pub struct Notation {
    pub id: i64,
}

/// Information that assists those with a sensory impairment for greater understanding of content, e.g., captions
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = content_accessibility, belongs_to(Resource, foreign_key = id))]
pub struct ContentAccessibility {
    pub id: i64,
}

/// Information about content intended to illustrate a resource
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = illustration, belongs_to(Resource, foreign_key = id))]
pub struct Illustration {
    pub id: i64,
}

/// Index, bibliography, appendix, etc. intended to supplement the primary content of a resource
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = supplementary_content, belongs_to(Resource, foreign_key = id))]
pub struct SupplementaryContent {
    pub id: i64,
}

/// Color characteristics of a resource, e.g., black and white, multicolored, etc.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = color_content, belongs_to(Resource, foreign_key = id))]
pub struct ColorContent {
    pub id: i64,
}

/// Indication of whether the production of sound is an integral part of the resource
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = sound_content, belongs_to(Resource, foreign_key = id))]
pub struct SoundContent {
    pub id: i64,
}

/// Proportional relationship between an image's width and its height
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = aspect_ratio, belongs_to(Resource, foreign_key = id))]
pub struct AspectRatio {
    pub id: i64,
}

/// Layout for content of a resource that is presented in the form of musical notation
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = music_format, belongs_to(Resource, foreign_key = id))]
pub struct MusicFormat {
    pub id: i64,
}

/// Ratio of the dimensions of a form contained or embodied in a resource to the dimensions of the entity it represents, e.g., for images or cartographic resources
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = scale, belongs_to(Resource, foreign_key = id))]
pub struct Scale {
    pub id: i64,
}

/// Content that represents the whole or part of the earth, any celestial body, or imaginary place at any scale
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = cartographic, belongs_to(Resource, foreign_key = id))]
pub struct Cartographic {
    pub id: i64,
}

/// Method or system used to represent the surface of the earth or of a celestial sphere on a plane
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = projection, belongs_to(Resource, foreign_key = id))]
pub struct Projection {
    pub id: i64,
}

/// System of coding and organizing materials according to their subject
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = classification, belongs_to(Resource, foreign_key = id))]
pub struct Classification {
    pub id: i64,
}

/// The dramatic role performed by a contributing agent
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = dramatic_role, belongs_to(Resource, foreign_key = id))]
pub struct DramaticRole {
    pub id: i64,
}

/// A designation of the size of the individual musical ensemble
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = ensemble_size, belongs_to(Resource, foreign_key = id))]
pub struct EnsembleSize {
    pub id: i64,
}

/// Key and mode, or key only if no mode is present, of a music work
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = key_mode, belongs_to(Resource, foreign_key = id))]
pub struct KeyMode {
    pub id: i64,
}

/// An individual component of a medium of performance, gathering together the medium of performance, medium count, number of hands, and component qualifier
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = medium_component, belongs_to(Resource, foreign_key = id))]
pub struct MediumComponent {
    pub id: i64,
}

/// Relates a medium component to a qualifier (solo, optional, etc.) that affects the medium component
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = medium_component_qualifier, belongs_to(Resource, foreign_key = id))]
pub struct MediumComponentQualifier {
    pub id: i64,
}

/// An individual instrument, voice, ensemble, or instrumental group
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = medium_of_performance, belongs_to(Resource, foreign_key = id))]
pub struct MediumOfPerformance {
    pub id: i64,
}

/// Mode (not associated with a key) of a musical work
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = mode, belongs_to(Resource, foreign_key = id))]
pub struct Mode {
    pub id: i64,
}

/// The speed of pace of a music work, whether declared in a score or performed
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = tempo, belongs_to(Resource, foreign_key = id))]
pub struct Tempo {
    pub id: i64,
}

/// Information about intervals at which the parts of a serially produced resource or the updates to an integrating resource are issued
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = frequency, belongs_to(Resource, foreign_key = id))]
pub struct Frequency {
    pub id: i64,
}

/// Information about the publication frequency of a resource
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = pub_frequency, belongs_to(Resource, foreign_key = id))]
pub struct PubFrequency {
    pub id: i64,
}

/// Information about whether a resource is issued in one or more parts, the way it is updated, and its intended termination
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = issuance, belongs_to(Resource, foreign_key = id))]
pub struct Issuance {
    pub id: i64,
}

/// Information about the agent or place relating to the publication, printing, distribution, issue, release, or production of a resource
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = provision_activity, belongs_to(Resource, foreign_key = id))]
pub struct ProvisionActivity {
    pub id: i64,
}

/// Information about an organization, person, etc., from which a resource may be obtained
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = acquisition_source, belongs_to(Resource, foreign_key = id))]
pub struct AcquisitionSource {
    pub id: i64,
}

/// Copyright or Legal Deposit registration information
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = copyright_registration, belongs_to(Resource, foreign_key = id))]
pub struct CopyrightRegistration {
    pub id: i64,
}

/// Cover illustration of a resource
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = cover_art, belongs_to(Resource, foreign_key = id))]
pub struct CoverArt {
    pub id: i64,
}

/// Review of a resource
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = review, belongs_to(Resource, foreign_key = id))]
pub struct Review {
    pub id: i64,
}

/// Table of contents of a resource
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = table_of_contents, belongs_to(Resource, foreign_key = id))]
pub struct TableOfContents {
    pub id: i64,
}

/// Relief term specified on a cartographic resource
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = relief, belongs_to(Resource, foreign_key = id))]
pub struct Relief {
    pub id: i64,
}

/// Number and type of units and/or subunits making up a resource
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = extent, belongs_to(Resource, foreign_key = id))]
pub struct Extent {
    pub id: i64,
}

/// Substance or composition of the resource
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = material, belongs_to(Resource, foreign_key = id))]
pub struct Material {
    pub id: i64,
}

/// Suspension of light-sensitive chemicals used as a coating on a microfilm or microfiche, e.g., silver halide
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = emulsion, belongs_to(Resource, foreign_key = id))]
pub struct Emulsion {
    pub id: i64,
}

/// Physical material or object used for the support or backing to which the base material of a resource has been attached
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = mount, belongs_to(Resource, foreign_key = id))]
pub struct Mount {
    pub id: i64,
}

/// Process used to produce a resource
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = production_method, belongs_to(Resource, foreign_key = id))]
pub struct ProductionMethod {
    pub id: i64,
}

/// Relationship between an original carrier and the carrier of a reproduction made from the original
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = generation, belongs_to(Resource, foreign_key = id))]
pub struct Generation {
    pub id: i64,
}

/// Arrangement of text, images, tactile notation, etc., in a resource
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = layout, belongs_to(Resource, foreign_key = id))]
pub struct Layout {
    pub id: i64,
}

/// Result of folding a printed sheet to form a gathering of leaves
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = book_format, belongs_to(Resource, foreign_key = id))]
pub struct BookFormat {
    pub id: i64,
}

/// Size of the type used to represent the characters and symbols in a resource
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = font_size, belongs_to(Resource, foreign_key = id))]
pub struct FontSize {
    pub id: i64,
}

/// Relationship of the colors and tones in an image to the colors and tones of the object reproduced
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = polarity, belongs_to(Resource, foreign_key = id))]
pub struct Polarity {
    pub id: i64,
}

/// Size of a micro-image in relation to the original from which it was produced
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = reduction_ratio, belongs_to(Resource, foreign_key = id))]
pub struct ReductionRatio {
    pub id: i64,
}

/// Information about methods used to bind a published or unpublished resource, or other binding information
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = binding, belongs_to(Resource, foreign_key = id))]
pub struct Binding {
    pub id: i64,
}

/// Technical specification relating to the encoding of sound in a resource
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = sound_characteristic, belongs_to(Resource, foreign_key = id))]
pub struct SoundCharacteristic {
    pub id: i64,
}

/// Technical specification relating to the projection of a motion picture film
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = projection_characteristic, belongs_to(Resource, foreign_key = id))]
pub struct ProjectionCharacteristic {
    pub id: i64,
}

/// Technical specification relating to the encoding of video images in a resource
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = video_characteristic, belongs_to(Resource, foreign_key = id))]
pub struct VideoCharacteristic {
    pub id: i64,
}

/// Technical specification relating to the digital encoding of text, image, audio, video, and other types of data in a resource
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = digital_characteristic, belongs_to(Resource, foreign_key = id))]
pub struct DigitalCharacteristic {
    pub id: i64,
}

/// Equipment or system requirements beyond what is normal and obvious for the type of carrier or type of file, such as make and model of equipment or hardware, operating system, amount of memory, programming language, other necessary software, any plug-ins or peripherals required to play, view, or run the resource
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = system_requirement, belongs_to(Resource, foreign_key = id))]
pub struct SystemRequirement {
    pub id: i64,
}

/// Numbering or other enumeration and dates associated with issues or items held
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = enumeration_and_chronology, belongs_to(Resource, foreign_key = id))]
pub struct EnumerationAndChronology {
    pub id: i64,
}

/// Specific place within the holding entity where the item is located or made available
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = sublocation, belongs_to(Resource, foreign_key = id))]
pub struct Sublocation {
    pub id: i64,
}

/// General statement of allowances and restrictions on access to a resource, including retention, reproduction, access, and lending
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = usage_and_access_policy, belongs_to(Resource, foreign_key = id))]
pub struct UsageAndAccessPolicy {
    pub id: i64,
}

/// Information about the circumstances, e.g., source, date, method, under which the resource was directly acquired
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = immediate_acquisition, belongs_to(Resource, foreign_key = id))]
pub struct ImmediateAcquisition {
    pub id: i64,
}

/// Metadata about the metadata, especially provenance information
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = admin_metadata, belongs_to(Resource, foreign_key = id))]
pub struct AdminMetadata {
    pub id: i64,
}

/// Rules used for the descriptive content of the resource description
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = description_conventions, belongs_to(Resource, foreign_key = id))]
pub struct DescriptionConventions {
    pub id: i64,
}

/// Indication of the program or process used to generate the description by application of a particular transformation
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = generation_process, belongs_to(Resource, foreign_key = id))]
pub struct GenerationProcess {
    pub id: i64,
}

/// Indication of specific types of reviews that have been carried out on the description information
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Queryable, Selectable, Identifiable, Associations,
)]
#[diesel(table_name = description_authentication, belongs_to(Resource, foreign_key = id))]
pub struct DescriptionAuthentication {
    pub id: i64,
}

/// Designation of the descriptive content of the metadata
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = admin_metadata_description_level, primary_key(subject_id, object_id), belongs_to(AdminMetadata, foreign_key = subject_id), belongs_to(DescriptionLevel, foreign_key = object_id))]
pub struct AdminMetadataDescriptionLevel {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Character string associated with a resource that serves to differentiate that resource from other resources, i.e., that uniquely identifies an entity.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_identified_by, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(Identifier, foreign_key = object_id))]
pub struct ResourceIdentifiedBy {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Metadata about the metadata, especially provenance information.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_admin_metadata, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(AdminMetadata, foreign_key = object_id))]
pub struct ResourceAdminMetadata {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Geographic location or place entity associated with a resource or element of description, such as the place associated with the publication, printing, distribution, issue, release or production of a resource, place of an event.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_place, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id))]
pub struct ResourcePlace {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Entity associated with a resource or element of description, such as the name of the entity responsible for the content or of the publication, printing, distribution, issue, release or production of a resource.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_agent, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id))]
pub struct ResourceAgent {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Units in which a value is expressed, such as the physical or logical constituent of a resource (e.g., a volume, audiocassette, film reel, a map, a digital file).
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_unit, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(Unit, foreign_key = object_id))]
pub struct ResourceUnit {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Entity that assigned the metadata, such as the entity that assigned a classification number, entity that assigned a name, entity that assigned an identifier.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_assigner, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(Agent, foreign_key = object_id))]
pub struct ResourceAssigner {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Resource from which value or label came or was derived, such as the formal source/scheme from which a classification number is taken or derived, list from which an agent name is taken or derived, source within which an identifier is unique.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_source, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(Source, foreign_key = object_id))]
pub struct ResourceSource {
    pub subject_id: i64,
    pub object_id: i64,
}

/// General textual information relating to a resource, such as Information about a specific copy of a resource or information about a particular attribute of a resource.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_note, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(Note, foreign_key = object_id))]
pub struct ResourceNote {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Designation of the validity or position of something, such as indication that the classification number is canceled or invalid, circulation availability of an item, indication of whether the identifier is canceled or invalid.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_status, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(Status, foreign_key = object_id))]
pub struct ResourceStatus {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Language associated with a resource or its parts.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_language, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id))]
pub struct ResourceLanguage {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Categorization reflecting the fundamental form of communication in which the content is expressed and the human sense through which it is intended to be perceived.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = work_content, primary_key(subject_id, object_id), belongs_to(Work, foreign_key = subject_id), belongs_to(Resource, foreign_key = object_id))]
pub struct WorkContent {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Categorization reflecting the general type of intermediation device required to view, play, run, etc., the content of a resource.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_media, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id))]
pub struct ResourceMedia {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Categorization reflecting the format of the storage medium and housing of a carrier.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = instance_carrier, primary_key(subject_id, object_id), belongs_to(Instance, foreign_key = subject_id), belongs_to(Resource, foreign_key = object_id))]
pub struct InstanceCarrier {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Form category or genre to which a resource belongs
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_genre_form, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id))]
pub struct ResourceGenreForm {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Name given to a resource.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_title, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(Title, foreign_key = object_id))]
pub struct ResourceTitle {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Place from which the creation of the resource originated.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_origin_place, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id))]
pub struct ResourceOriginPlace {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Instrumental, vocal, and/or other medium of performance for which a musical resource was originally conceived, written or performed.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = work_music_medium, primary_key(subject_id, object_id), belongs_to(Work, foreign_key = subject_id), belongs_to(MusicMedium, foreign_key = object_id))]
pub struct WorkMusicMedium {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Instrument for which a musical Work is appropriate.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = work_instrument, primary_key(subject_id, object_id), belongs_to(Work, foreign_key = subject_id), belongs_to(MusicInstrument, foreign_key = object_id))]
pub struct WorkInstrument {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Composition of the ensemble applicable to the Work.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = work_ensemble, primary_key(subject_id, object_id), belongs_to(Work, foreign_key = subject_id), belongs_to(Ensemble, foreign_key = object_id))]
pub struct WorkEnsemble {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Voice for which a musical work is appropriate, such as soprano, tenor, mixed.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = work_voice, primary_key(subject_id, object_id), belongs_to(Work, foreign_key = subject_id), belongs_to(MusicVoice, foreign_key = object_id))]
pub struct WorkVoice {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Geographic coverage of the content of the resource.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_geographic_coverage, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id))]
pub struct ResourceGeographicCoverage {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Information that identifies the specific audience or intellectual level for which the content of the resource is considered appropriate.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_intended_audience, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id))]
pub struct ResourceIntendedAudience {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Information about the organization and arrangement of a collection of resources.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_collection_arrangement, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(CollectionArrangement, foreign_key = object_id))]
pub struct ResourceCollectionArrangement {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Work presented as part of the formal requirements for an academic degree.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_dissertation, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(Dissertation, foreign_key = object_id))]
pub struct ResourceDissertation {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Name of degree granting institution.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = dissertation_granting_institution, primary_key(subject_id, object_id), belongs_to(Dissertation, foreign_key = subject_id), belongs_to(Resource, foreign_key = object_id))]
pub struct DissertationGrantingInstitution {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Summary or abstract of the resource described.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_summary, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(Summary, foreign_key = object_id))]
pub struct ResourceSummary {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Information about place and date associated with the capture (e.g., recording, filming) of the content of a resource.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_capture, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(Capture, foreign_key = object_id))]
pub struct ResourceCapture {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Alphabet, script, or symbol system used to convey the content of the resource, including specialized scripts, typefaces, tactile notation, movement notation, and musical notation.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_notation, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(Notation, foreign_key = object_id))]
pub struct ResourceNotation {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Information that assists those with a sensory impairment for greater understanding of content, e.g., captions.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_content_accessibility, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(ContentAccessibility, foreign_key = object_id))]
pub struct ResourceContentAccessibility {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Information about content intended to illustrate a resource.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_illustrative_content, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(Illustration, foreign_key = object_id))]
pub struct ResourceIllustrativeContent {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Material such as an index, bibliography, appendix intended to supplement the primary content of a resource.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_supplementary_content, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(SupplementaryContent, foreign_key = object_id))]
pub struct ResourceSupplementaryContent {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Color characteristics, e.g., black and white, multicolored.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_color_content, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(ColorContent, foreign_key = object_id))]
pub struct ResourceColorContent {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Indication of whether the production of sound is an integral part of the resource.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_sound_content, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(SoundContent, foreign_key = object_id))]
pub struct ResourceSoundContent {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Proportional relationship between an image's width and its height.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_aspect_ratio, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(AspectRatio, foreign_key = object_id))]
pub struct ResourceAspectRatio {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Layout for content of a resource that is presented in the form of musical notation, such as full score, condensed score, vocal score, etc.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_music_format, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(MusicFormat, foreign_key = object_id))]
pub struct ResourceMusicFormat {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Ratio of the dimensions of a form contained or embodied in a resource to the dimensions of the entity it represents, e.g., for images or cartographic resources.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_scale, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(Scale, foreign_key = object_id))]
pub struct ResourceScale {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Cartographic data that identifies characteristics of the resource, such as coordinates, projection, etc.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_cartographic_attributes, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(Cartographic, foreign_key = object_id))]
pub struct ResourceCartographicAttributes {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Method or system used to represent the surface of the earth or of a celestial sphere on a plane.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = cartographic_projection, primary_key(subject_id, object_id), belongs_to(Cartographic, foreign_key = subject_id), belongs_to(Projection, foreign_key = object_id))]
pub struct CartographicProjection {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Relates a work to the musical ensemble size
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = work_ensemble_size, primary_key(subject_id, object_id), belongs_to(Work, foreign_key = subject_id), belongs_to(EnsembleSize, foreign_key = object_id))]
pub struct WorkEnsembleSize {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Relates a work to a musical key and mode
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_key_mode, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(KeyMode, foreign_key = object_id))]
pub struct ResourceKeyMode {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Relates a work to a medium component
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = work_medium_component, primary_key(subject_id, object_id), belongs_to(Work, foreign_key = subject_id), belongs_to(MediumComponent, foreign_key = object_id))]
pub struct WorkMediumComponent {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Relates a medium component to a qualifier that affects the medium of component
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = medium_component_medium_component_qualifier, primary_key(subject_id, object_id), belongs_to(MediumComponent, foreign_key = subject_id), belongs_to(MediumComponentQualifier, foreign_key = object_id))]
pub struct MediumComponentMediumComponentQualifier {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Relates a work to a musical medium of performance
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_medium_of_performance, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(MediumOfPerformance, foreign_key = object_id))]
pub struct ResourceMediumOfPerformance {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Relates a work to a music mode
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_mode, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(Mode, foreign_key = object_id))]
pub struct ResourceMode {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Relates a work to a music tempo
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_tempo, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(Tempo, foreign_key = object_id))]
pub struct ResourceTempo {
    pub subject_id: i64,
    pub object_id: i64,
}

/// The medium of performance used by a contributing agent
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = work_uses_medium_of_performance, primary_key(subject_id, object_id), belongs_to(Work, foreign_key = subject_id), belongs_to(MediumOfPerformance, foreign_key = object_id))]
pub struct WorkUsesMediumOfPerformance {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Subject term(s) describing a resource.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_subject, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id))]
pub struct ResourceSubject {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Classification number in any scheme.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_classification, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(Classification, foreign_key = object_id))]
pub struct ResourceClassification {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Relates a resource to a publication frequency resource to capture such details as first issue, last issue, status, etc.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_pub_frequency, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(PubFrequency, foreign_key = object_id))]
pub struct ResourcePubFrequency {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Intervals at which the parts of a serially produced resource or the updates to an integrating resource are issued.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_frequency, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(Frequency, foreign_key = object_id))]
pub struct ResourceFrequency {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Categorization reflecting whether a resource is issued in one or more parts, the way it is updated, and its intended termination.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_issuance, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(Issuance, foreign_key = object_id))]
pub struct ResourceIssuance {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Place, name, and/or date information relating to the publication, printing, distribution, issue, release, production, etc. of a resource.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = instance_provision_activity, primary_key(subject_id, object_id), belongs_to(Instance, foreign_key = subject_id), belongs_to(ProvisionActivity, foreign_key = object_id))]
pub struct InstanceProvisionActivity {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Information about an organization, person, etc., from which a resource may be obtained.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_acquisition_source, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id))]
pub struct ResourceAcquisitionSource {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Copyright and Legal Deposit registration information
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_copyright_registration, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(CopyrightRegistration, foreign_key = object_id))]
pub struct ResourceCopyrightRegistration {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Cover art image of a resource.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_cover_art, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(CoverArt, foreign_key = object_id))]
pub struct ResourceCoverArt {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Review of a resource.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_review, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(Review, foreign_key = object_id))]
pub struct ResourceReview {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Table of contents of the described resource.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_table_of_contents, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(TableOfContents, foreign_key = object_id))]
pub struct ResourceTableOfContents {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Relief term specified on a cartographic resource
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = instance_relief, primary_key(subject_id, object_id), belongs_to(Instance, foreign_key = subject_id), belongs_to(Relief, foreign_key = object_id))]
pub struct InstanceRelief {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Number and type of units and/or subunits making up a resource.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_extent, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(Extent, foreign_key = object_id))]
pub struct ResourceExtent {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Resource uses, is composed of, integrates, etc. the related material.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_material, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id))]
pub struct ResourceMaterial {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Underlying physical material of a resource.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_base_material, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id))]
pub struct ResourceBaseMaterial {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Physical or chemical substance applied to a base material of a resource.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_applied_material, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id))]
pub struct ResourceAppliedMaterial {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Suspension of light-sensitive chemicals used as a coating on a microfilm or microfiche, e.g., silver halide.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = instance_emulsion, primary_key(subject_id, object_id), belongs_to(Instance, foreign_key = subject_id), belongs_to(Emulsion, foreign_key = object_id))]
pub struct InstanceEmulsion {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Physical material or object used for the support or backing to which the base material of a resource has been attached.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = instance_mount, primary_key(subject_id, object_id), belongs_to(Instance, foreign_key = subject_id), belongs_to(Resource, foreign_key = object_id))]
pub struct InstanceMount {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Process used to produce a resource.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = instance_production_method, primary_key(subject_id, object_id), belongs_to(Instance, foreign_key = subject_id), belongs_to(ProductionMethod, foreign_key = object_id))]
pub struct InstanceProductionMethod {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Relationship between an original carrier and the carrier of a reproduction made from the original.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = instance_generation, primary_key(subject_id, object_id), belongs_to(Instance, foreign_key = subject_id), belongs_to(Generation, foreign_key = object_id))]
pub struct InstanceGeneration {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Arrangement of text, images, tactile notation, etc., in a resource.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = instance_layout, primary_key(subject_id, object_id), belongs_to(Instance, foreign_key = subject_id), belongs_to(Layout, foreign_key = object_id))]
pub struct InstanceLayout {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Result of folding a printed sheet to form a gathering of leaves.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = instance_book_format, primary_key(subject_id, object_id), belongs_to(Instance, foreign_key = subject_id), belongs_to(BookFormat, foreign_key = object_id))]
pub struct InstanceBookFormat {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Size of the type used to represent the characters and symbols in a resource.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = instance_font_size, primary_key(subject_id, object_id), belongs_to(Instance, foreign_key = subject_id), belongs_to(FontSize, foreign_key = object_id))]
pub struct InstanceFontSize {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Relationship of the colors and tones in an image to the colors and tones of the object reproduced.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = instance_polarity, primary_key(subject_id, object_id), belongs_to(Instance, foreign_key = subject_id), belongs_to(Polarity, foreign_key = object_id))]
pub struct InstancePolarity {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Size of a micro-image in relation to the original from which it was produced.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = instance_reduction_ratio, primary_key(subject_id, object_id), belongs_to(Instance, foreign_key = subject_id), belongs_to(ReductionRatio, foreign_key = object_id))]
pub struct InstanceReductionRatio {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Technical specification relating to the encoding of sound in a resource.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = instance_sound_characteristic, primary_key(subject_id, object_id), belongs_to(Instance, foreign_key = subject_id), belongs_to(SoundCharacteristic, foreign_key = object_id))]
pub struct InstanceSoundCharacteristic {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Technical specification relating to the projection of a motion picture film.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = instance_projection_characteristic, primary_key(subject_id, object_id), belongs_to(Instance, foreign_key = subject_id), belongs_to(ProjectionCharacteristic, foreign_key = object_id))]
pub struct InstanceProjectionCharacteristic {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Technical specification relating to the encoding of video images in a resource
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = instance_video_characteristic, primary_key(subject_id, object_id), belongs_to(Instance, foreign_key = subject_id), belongs_to(VideoCharacteristic, foreign_key = object_id))]
pub struct InstanceVideoCharacteristic {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Technical specification relating to the digital encoding of text, image, audio, video, and other types of data in a resource.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = instance_digital_characteristic, primary_key(subject_id, object_id), belongs_to(Instance, foreign_key = subject_id), belongs_to(DigitalCharacteristic, foreign_key = object_id))]
pub struct InstanceDigitalCharacteristic {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Equipment or system requirement beyond what is normal and obvious for the type of carrier or type of file, such as make and model of equipment or hardware, operating system, amount of memory, programming language, other necessary software, any plug-ins or peripherals required to play, view, or run the resource, etc.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = instance_system_requirement, primary_key(subject_id, object_id), belongs_to(Instance, foreign_key = subject_id), belongs_to(SystemRequirement, foreign_key = object_id))]
pub struct InstanceSystemRequirement {
    pub subject_id: i64,
    pub object_id: i64,
}

/// A method used to bind a published or unpublished resource,or other binding information.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = instance_binding, primary_key(subject_id, object_id), belongs_to(Instance, foreign_key = subject_id), belongs_to(Resource, foreign_key = object_id))]
pub struct InstanceBinding {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Numbering and dates of issues or items held.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_enumeration_and_chronology, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(EnumerationAndChronology, foreign_key = object_id))]
pub struct ResourceEnumerationAndChronology {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Entity holding the item or from which it is available.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = item_held_by, primary_key(subject_id, object_id), belongs_to(Item, foreign_key = subject_id), belongs_to(Resource, foreign_key = object_id))]
pub struct ItemHeldBy {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Specific place within the holding entity where the item is located or made available.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = item_sublocation, primary_key(subject_id, object_id), belongs_to(Item, foreign_key = subject_id), belongs_to(Sublocation, foreign_key = object_id))]
pub struct ItemSublocation {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Piece identifier, such as a call or other type of number.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = item_shelf_mark, primary_key(subject_id, object_id), belongs_to(Item, foreign_key = subject_id), belongs_to(Identifier, foreign_key = object_id))]
pub struct ItemShelfMark {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Electronic location from which the resource is available.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_electronic_locator, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id))]
pub struct ResourceElectronicLocator {
    pub subject_id: i64,
    pub object_id: i64,
}

/// General statement of allowances and restrictions on access to a resource, including retention, reproduction, access, and lending.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_usage_and_access_policy, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(UsageAndAccessPolicy, foreign_key = object_id))]
pub struct ResourceUsageAndAccessPolicy {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Information about the circumstances, e.g., source, date, method, under which the resource was directly acquired.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_immediate_acquisition, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(ImmediateAcquisition, foreign_key = object_id))]
pub struct ResourceImmediateAcquisition {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Associated resource
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = relation_associated_resource, primary_key(subject_id, object_id), belongs_to(Relation, foreign_key = subject_id), belongs_to(Resource, foreign_key = object_id))]
pub struct RelationAssociatedResource {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Associated resource and its relationship to the resource being described
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_relation, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(Relation, foreign_key = object_id))]
pub struct ResourceRelation {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Type of relationship between resources
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = relation_relationship, primary_key(subject_id, object_id), belongs_to(Relation, foreign_key = subject_id), belongs_to(Relationship, foreign_key = object_id))]
pub struct RelationRelationship {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Agent and its role in relation to the resource
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_contribution, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(Contribution, foreign_key = object_id))]
pub struct ResourceContribution {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Function provided by a contributor, e.g., author, illustrator, etc.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = contribution_role, primary_key(subject_id, object_id), belongs_to(Contribution, foreign_key = subject_id), belongs_to(Role, foreign_key = object_id))]
pub struct ContributionRole {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Relates a contribution to a dramatic role
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = contribution_dramatic_role, primary_key(subject_id, object_id), belongs_to(Contribution, foreign_key = subject_id), belongs_to(DramaticRole, foreign_key = object_id))]
pub struct ContributionDramaticRole {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Meant to establish a link from a description that was derived from, perhaps via copy, another description; example: X description/metadata was derived from Y description/metadata
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = admin_metadata_derived_from, primary_key(subject_id, object_id), belongs_to(AdminMetadata, foreign_key = subject_id), belongs_to(Resource, foreign_key = object_id))]
pub struct AdminMetadataDerivedFrom {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Rules used for the descriptive content of the resource description
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = admin_metadata_description_conventions, primary_key(subject_id, object_id), belongs_to(AdminMetadata, foreign_key = subject_id), belongs_to(DescriptionConventions, foreign_key = object_id))]
pub struct AdminMetadataDescriptionConventions {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Language used for the metadata
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = admin_metadata_description_language, primary_key(subject_id, object_id), belongs_to(AdminMetadata, foreign_key = subject_id), belongs_to(Language, foreign_key = object_id))]
pub struct AdminMetadataDescriptionLanguage {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Indication of the program or process used to generate the description by application of a particular transformation
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = admin_metadata_generation_process, primary_key(subject_id, object_id), belongs_to(AdminMetadata, foreign_key = subject_id), belongs_to(GenerationProcess, foreign_key = object_id))]
pub struct AdminMetadataGenerationProcess {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Agency that modified a description
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = admin_metadata_description_modifier, primary_key(subject_id, object_id), belongs_to(AdminMetadata, foreign_key = subject_id), belongs_to(Resource, foreign_key = object_id))]
pub struct AdminMetadataDescriptionModifier {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Indication of specific types of reviews that have been carried out on the description information
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = admin_metadata_description_authentication, primary_key(subject_id, object_id), belongs_to(AdminMetadata, foreign_key = subject_id), belongs_to(DescriptionAuthentication, foreign_key = object_id))]
pub struct AdminMetadataDescriptionAuthentication {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Instance is related to described Work ; used to connect Works to Instances in the BIBFRAME structure
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = work_has_instance, primary_key(subject_id, object_id), belongs_to(Work, foreign_key = subject_id), belongs_to(Instance, foreign_key = object_id))]
pub struct WorkHasInstance {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Instance for which the described Item is an example
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = item_item_of, primary_key(subject_id, object_id), belongs_to(Item, foreign_key = subject_id), belongs_to(Instance, foreign_key = object_id))]
pub struct ItemItemOf {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Work whose content is the described event
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = event_event_content, primary_key(subject_id, object_id), belongs_to(Event, foreign_key = subject_id), belongs_to(Work, foreign_key = object_id))]
pub struct EventEventContent {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Resource that is manifested in another physical carrier
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = resource_other_physical_format, primary_key(subject_id, object_id), belongs_to(Resource, foreign_key = subject_id), belongs_to(Instance, foreign_key = object_id))]
pub struct ResourceOtherPhysicalFormat {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Resource that reproduces another Resource
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = instance_has_reproduction, primary_key(subject_id, object_id), belongs_to(Instance, foreign_key = subject_id))]
pub struct InstanceHasReproduction {
    pub subject_id: i64,
    pub object_id: i64,
}

/// Relates one resource to another of which it is an arrangement of the first
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Queryable,
    Selectable,
    Identifiable,
    Insertable,
    Associations,
)]
#[diesel(table_name = work_arrangement, primary_key(subject_id, object_id), belongs_to(Work, foreign_key = subject_id))]
pub struct WorkArrangement {
    pub subject_id: i64,
    pub object_id: i64,
}
