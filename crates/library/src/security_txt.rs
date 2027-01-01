//! Tells security researchers how to report vulnerabilities. See <https://securitytxt.org>.

use std::{fmt, str::FromStr, time::Duration};

use anyhow::{Context, bail, ensure};
use time::{Date, OffsetDateTime, macros::format_description};
use tokio::time::interval;

/// How many days before the expiry date to start reporting it.
const REPORT_DAYS: i64 = 30;

/// Contents of `security.txt`. Displayed in the format of RFC 9116.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecurityTxt {
    pub contact: SecurityContact,
    /// The file is out of date from the start of this day, in UTC.
    pub expires: Date,
}

/// Where to report vulnerabilities: a `mailto:`, `https://` or `tel:` URI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecurityContact(String);

impl SecurityContact {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl SecurityTxt {
    /// Both settings are needed, or neither.
    pub(crate) fn from_settings(
        contact: Option<SecurityContact>,
        expires: Option<String>,
    ) -> anyhow::Result<Option<Self>> {
        match (contact, expires) {
            (Some(contact), Some(expires)) => {
                let expires = Date::parse(&expires, format_description!("[year]-[month]-[day]"))
                    .with_context(|| {
                        format!(
                            "invalid SECURITY_CONTACT_EXPIRES `{expires}`: \
                             expected a date such as `2030-01-31`"
                        )
                    })?;
                Ok(Some(Self { contact, expires }))
            }
            (None, None) => Ok(None),
            _ => bail!("SECURITY_CONTACT and SECURITY_CONTACT_EXPIRES must be set together"),
        }
    }
}

impl fmt::Display for SecurityTxt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { contact, expires } = self;
        writeln!(f, "Contact: {}", contact.as_str())?;
        writeln!(f, "Expires: {expires}T00:00:00Z")
    }
}

impl FromStr for SecurityContact {
    type Err = anyhow::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        ensure!(
            ["mailto:", "https://", "tel:"]
                .iter()
                .any(|scheme| s.strip_prefix(scheme).is_some_and(|rest| !rest.is_empty())),
            "expected a URI starting with `mailto:`, `https://` or `tel:`"
        );
        // A line break would let the value add other fields to the file.
        ensure!(
            s.chars().all(|c| c.is_ascii_graphic()),
            "expected only ASCII characters, without spaces"
        );
        Ok(Self(s.to_owned()))
    }
}

/// Logs an error now and then daily, once the expiry date is near or has passed. Never returns.
pub async fn report_expiry(expires: Date) {
    let mut daily = interval(Duration::from_hours(24));
    loop {
        daily.tick().await;
        let days_left = (expires - OffsetDateTime::now_utc().date()).whole_days();
        if let Some(problem) = expiry_problem(days_left) {
            // The date and count are fields, so that Sentry groups the daily reports together.
            tracing::error!(%expires, days_left, "{problem}");
        }
    }
}

fn expiry_problem(days_left: i64) -> Option<&'static str> {
    match days_left {
        ..=0 => Some(
            "security.txt has expired: check SECURITY_CONTACT, then update SECURITY_CONTACT_EXPIRES",
        ),
        1..=REPORT_DAYS => Some(
            "security.txt expires soon: check SECURITY_CONTACT, then update SECURITY_CONTACT_EXPIRES",
        ),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    #[test]
    fn security_txt_needs_a_contact_and_a_valid_date() {
        let contact: SecurityContact = "mailto:security@example.com".parse().unwrap();
        let parse = |contact: Option<&SecurityContact>, expires: Option<&str>| {
            SecurityTxt::from_settings(contact.cloned(), expires.map(str::to_owned))
        };

        assert_eq!(parse(None, None).unwrap(), None);
        let parsed = parse(Some(&contact), Some("2030-01-31")).unwrap().unwrap();
        assert_eq!(parsed.expires, date!(2030 - 01 - 31));

        assert!(parse(Some(&contact), None).is_err());
        assert!(parse(None, Some("2030-01-31")).is_err());
        for invalid in ["", "2030-02-30", "31/01/2030", "2030-01-31T00:00:00Z"] {
            assert!(parse(Some(&contact), Some(invalid)).is_err(), "{invalid}");
        }
    }

    #[test]
    fn security_contact_must_be_a_uri() {
        for valid in [
            "mailto:security@example.com",
            "https://example.com/report",
            "tel:+1-201-555-0123",
        ] {
            assert_eq!(valid.parse::<SecurityContact>().unwrap().as_str(), valid);
        }
        for invalid in [
            "",
            "mailto:",
            "security@example.com",
            "http://example.com/report",
            "mailto:a@example.com\nPolicy: https://example.com",
        ] {
            assert!(invalid.parse::<SecurityContact>().is_err(), "{invalid}");
        }
    }

    #[test]
    fn expiry_is_reported_from_30_days_before() {
        assert_eq!(expiry_problem(31), None);
        for days_left in [30, 1] {
            assert!(expiry_problem(days_left).unwrap().contains("expires soon"));
        }
        for days_left in [0, -1] {
            assert!(expiry_problem(days_left).unwrap().contains("has expired"));
        }
    }
}
