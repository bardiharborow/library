//! Times and sizes as people read them.

use time::{
    OffsetDateTime, UtcOffset, format_description::well_known::Rfc3339, macros::format_description,
};

fn parse(text: &str) -> Option<OffsetDateTime> {
    // Postgres writes the zone of `to_jsonb` in full, so this works for it too.
    OffsetDateTime::parse(text, &Rfc3339)
        .ok()
        .map(|at| at.to_offset(UtcOffset::UTC))
}

pub fn day(text: &str) -> String {
    let format = format_description!("[day padding:none] [month repr:long] [year]");
    parse(text)
        .and_then(|at| at.format(format).ok())
        .unwrap_or_else(|| text.to_owned())
}

pub fn moment(text: &str) -> String {
    let format =
        format_description!("[day padding:none] [month repr:long] [year], [hour]:[minute] UTC");
    parse(text)
        .and_then(|at| at.format(format).ok())
        .unwrap_or_else(|| text.to_owned())
}

/// The same moment in UTC without fractions, for feeds and APIs.
pub fn utc(text: &str) -> String {
    let at = parse(text).and_then(|at| at.replace_nanosecond(0).ok());
    at.and_then(|at| at.format(&Rfc3339).ok())
        .unwrap_or_else(|| text.to_owned())
}

pub fn size(bytes: u64) -> String {
    let mut whole = bytes;
    let mut tenths = 0;
    for unit in ["bytes", "kB", "MB", "GB"] {
        if whole < 1000 || unit == "GB" {
            return if unit != "bytes" && whole < 10 {
                format!("{whole}.{tenths} {unit}")
            } else {
                format!("{whole} {unit}")
            };
        }
        tenths = whole % 1000 / 100;
        whole /= 1000;
    }
    String::new()
}

/// A time as the filters read it
pub fn text(at: &OffsetDateTime) -> String {
    at.format(&Rfc3339).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_and_sizes_are_readable() {
        assert_eq!(day("2027-01-02T03:04:05.123456+00:00"), "2 January 2027");
        assert_eq!(day("2027-01-02T23:04:05-03:00"), "3 January 2027");
        assert_eq!(
            moment("2027-01-02T03:04:05+00:00"),
            "2 January 2027, 03:04 UTC"
        );
        assert_eq!(utc("2027-01-02T03:04:05.9+01:00"), "2027-01-02T02:04:05Z");
        assert_eq!(size(12), "12 bytes");
        assert_eq!(size(1_250_000), "1.2 MB");
        assert_eq!(size(536_870_912), "536 MB");
    }
}
