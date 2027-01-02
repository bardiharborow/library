//! Filters for templates. askama finds them by the module's name.

#![expect(
    clippy::inline_always,
    clippy::unnecessary_wraps,
    clippy::unused_self,
    reason = "askama's macro asks for this"
)]

use std::fmt::Display;

/// The day of a time in RFC 3339, such as `2 January 2027`.
#[askama::filter_fn]
pub fn day(value: impl Display, _: &dyn askama::Values) -> askama::Result<String> {
    Ok(crate::dates::day(&value.to_string()))
}

/// Day and time in UTC
#[askama::filter_fn]
pub fn moment(value: impl Display, _: &dyn askama::Values) -> askama::Result<String> {
    Ok(crate::dates::moment(&value.to_string()))
}

/// A number of bytes in a readable unit
#[askama::filter_fn]
pub fn size(value: impl Display, _: &dyn askama::Values) -> askama::Result<String> {
    Ok(crate::dates::size(value.to_string().parse().unwrap_or(0)))
}
