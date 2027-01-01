//! BIBFRAME's classes and properties as Rust enums.

/// Declares an enum whose variants are stored under their BIBFRAME names.
macro_rules! term_enum {
    (
        $(#[$meta:meta])*
        pub enum $name:ident: $sql_type:ty {
            $($(#[$variant_meta:meta])* $variant:ident = $term:literal,)*
        }
    ) => {
        $(#[$meta])*
        #[derive(
            Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash,
            diesel::expression::AsExpression, diesel::deserialize::FromSqlRow,
        )]
        #[diesel(sql_type = $sql_type)]
        pub enum $name {
            $($(#[$variant_meta])* $variant,)*
        }

        impl $name {
            /// Every term, in ontology order.
            pub const ALL: &'static [Self] = &[$(Self::$variant),*];

            /// The term's name, as stored in the database.
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $term,)*
                }
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl std::str::FromStr for $name {
            type Err = $crate::terms::UnknownTerm;

            fn from_str(term: &str) -> Result<Self, Self::Err> {
                match term {
                    $($term => Ok(Self::$variant),)*
                    _ => Err($crate::terms::UnknownTerm(term.to_owned())),
                }
            }
        }

        impl diesel::serialize::ToSql<$sql_type, diesel::pg::Pg> for $name {
            fn to_sql<'b>(
                &'b self,
                out: &mut diesel::serialize::Output<'b, '_, diesel::pg::Pg>,
            ) -> diesel::serialize::Result {
                std::io::Write::write_all(out, self.as_str().as_bytes())?;
                Ok(diesel::serialize::IsNull::No)
            }
        }

        impl diesel::deserialize::FromSql<$sql_type, diesel::pg::Pg> for $name {
            fn from_sql(value: diesel::pg::PgValue<'_>) -> diesel::deserialize::Result<Self> {
                Ok(std::str::from_utf8(value.as_bytes())?.parse()?)
            }
        }
    };
}

#[path = "generated/terms.rs"]
mod generated;
pub use generated::*;

/// The name is not a BIBFRAME term of the expected kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownTerm(pub String);

impl std::fmt::Display for UnknownTerm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "unknown BIBFRAME term {:?}", self.0)
    }
}

impl std::error::Error for UnknownTerm {}

impl Class {
    /// Namespace of every BIBFRAME term. [`LiteralProperty::Label`] and
    /// [`LiteralProperty::Value`] are not in it: they come from RDF Schema and RDF.
    pub const NAMESPACE: &'static str = "http://id.loc.gov/ontologies/bibframe/";
}

macro_rules! hierarchy {
    ($($name:ident: $example:literal;)*) => {$(
        impl $name {
            /// Whether this is `other` or anywhere below it,
            #[doc = $example]
            pub fn is_a(self, other: Self) -> bool {
                std::iter::successors(Some(self), |term| term.parent()).any(|term| term == other)
            }

            /// This term and every term below it, for use with `eq_any`.
            pub fn with_descendants(self) -> Vec<Self> {
                Self::ALL.iter().copied().filter(|term| term.is_a(self)).collect()
            }
        }
    )*};
}
hierarchy! {
    Class: "as `Person` is below `Agent`.";
    LinkProperty: "as `baseMaterial` is below `material`.";
    LiteralProperty: "as `originDate` is below `date`.";
    ResourceProperty: "as `translationOf` is below `derivativeOf`.";
}
