//! The Rust types of the scalars in bruce-db's record schema, `graphql/records.graphql`, which build.rs maps them to.
//!
//! Each is read strictly, in exactly the form record-types.md gives for it, and written in that form, so that a value
//! has one spelling in a record.

use std::fmt::{self, Display};

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use time::format_description::well_known::Rfc3339;
use time::{OffsetDateTime, UtcOffset};

/// An instant, `Time` in the schema: RFC 3339 in UTC, written with `Z` and with fractional seconds only where it has
/// them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Time(OffsetDateTime);

impl Time {
    /// The instant given, which must be in UTC, so that every Time is written the same way.
    pub fn new(instant: OffsetDateTime) -> Option<Time> {
        (instant.offset() == UtcOffset::UTC).then_some(Time(instant))
    }

    /// The instant.
    pub fn instant(&self) -> OffsetDateTime {
        self.0
    }

    /// Reads a Time, refusing one not in UTC or not RFC 3339.
    pub fn parse(text: &str) -> Result<Time, String> {
        if !text.ends_with('Z') {
            return Err(format!("{text:?} is not a time in UTC, ending in Z"));
        }
        let instant =
            OffsetDateTime::parse(text, &Rfc3339).map_err(|error| format!("{text:?} is not RFC 3339: {error}"))?;
        Ok(Time(instant))
    }
}

impl Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Rfc3339 writes the shortest fraction which holds the nanoseconds, and none for a whole second.
        match self.0.format(&Rfc3339) {
            Ok(text) => f.write_str(&text),
            Err(_) => Err(fmt::Error),
        }
    }
}

/// A calendar date, `Date` in the schema: `YYYY-MM-DD`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date(time::Date);

impl Date {
    /// The date given.
    pub fn new(date: time::Date) -> Date {
        Date(date)
    }

    /// Today's date in UTC, as a verifier dates its checks.
    pub fn today() -> Date {
        Date(OffsetDateTime::now_utc().date())
    }

    /// The date.
    pub fn date(&self) -> time::Date {
        self.0
    }

    /// Reads a Date, refusing anything but `YYYY-MM-DD`.
    pub fn parse(text: &str) -> Result<Date, String> {
        let format = time::macros::format_description!("[year]-[month]-[day]");
        time::Date::parse(text, &format)
            .map(Date)
            .map_err(|error| format!("{text:?} is not a date, YYYY-MM-DD: {error}"))
    }
}

impl Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let format = time::macros::format_description!("[year]-[month]-[day]");
        match self.0.format(&format) {
            Ok(text) => f.write_str(&text),
            Err(_) => Err(fmt::Error),
        }
    }
}

/// A period, `Duration` in the schema: an ISO 8601 duration of whole numbers, such as `P1M`, `P7D` or `PT12H`, kept as
/// written, since a month or a year has no fixed length until it is applied to a date.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Duration(String);

impl Duration {
    /// Reads a Duration, refusing anything but `P`, then years, months, weeks and days, then `T` and hours, minutes
    /// and seconds, each a whole number and present only if not zero, in that order, with at least one.
    pub fn parse(text: &str) -> Result<Duration, String> {
        let invalid = || format!("{text:?} is not an ISO 8601 duration, such as P1M, P7D or PT12H");
        let rest = text.strip_prefix('P').ok_or_else(invalid)?;
        let (date, time) = match rest.split_once('T') {
            Some((date, time)) if !time.is_empty() => (date, Some(time)),
            Some(_) => return Err(invalid()),
            None => (rest, None),
        };
        let mut any = false;
        for (part, units) in [(date, "YMWD"), (time.unwrap_or(""), "HMS")] {
            let mut allowed = units;
            let mut digits = 0;
            for c in part.chars() {
                if c.is_ascii_digit() {
                    digits += 1;
                    continue;
                }
                let at = allowed.find(c).ok_or_else(invalid)?;
                if digits == 0 {
                    return Err(invalid());
                }
                allowed = &allowed[at + 1..];
                digits = 0;
                any = true;
            }
            if digits != 0 {
                return Err(invalid());
            }
        }
        if any {
            Ok(Duration(text.to_string()))
        } else {
            Err(invalid())
        }
    }

    /// The duration as written.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Display for Duration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Bytes, `Bytes` in the schema: written in JSON as Base64 with padding (RFC 4648 Section 4).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Bytes(Vec<u8>);

impl Bytes {
    /// The bytes given.
    pub fn new(bytes: Vec<u8>) -> Bytes {
        Bytes(bytes)
    }

    /// The bytes.
    pub fn as_slice(&self) -> &[u8] {
        &self.0
    }

    /// Reads Bytes from Base64 with padding.
    pub fn parse(text: &str) -> Result<Bytes, String> {
        STANDARD
            .decode(text)
            .map(Bytes)
            .map_err(|error| format!("{text:?} is not Base64 with padding: {error}"))
    }
}

impl Display for Bytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&STANDARD.encode(&self.0))
    }
}

/// One component of a public key, `PublicKey` in the schema, in its own standard encoding: written in JSON as Base64
/// without padding (protection.md Section 4.3).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PublicKey(Vec<u8>);

impl PublicKey {
    /// The component given.
    pub fn new(bytes: Vec<u8>) -> PublicKey {
        PublicKey(bytes)
    }

    /// The component's bytes.
    pub fn as_slice(&self) -> &[u8] {
        &self.0
    }

    /// Reads a component from Base64 without padding.
    pub fn parse(text: &str) -> Result<PublicKey, String> {
        STANDARD_NO_PAD
            .decode(text)
            .map(PublicKey)
            .map_err(|error| format!("{text:?} is not Base64 without padding: {error}"))
    }
}

impl Display for PublicKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&STANDARD_NO_PAD.encode(&self.0))
    }
}

/// A signed text, `SignedText` in the schema: one JSON text on one line, kept exactly as its signer wrote it and never
/// written again, since its signature and its Content Hash are over these bytes (records.md Section 2.5).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SignedText(String);

impl SignedText {
    /// Reads a signed text, refusing one with a line break or which is not JSON.
    pub fn parse(text: &str) -> Result<SignedText, String> {
        if text.contains(['\n', '\r']) {
            return Err("a signed text has a line break".to_string());
        }
        serde_json::from_str::<serde::de::IgnoredAny>(text)
            .map_err(|error| format!("a signed text is not one JSON text: {error}"))?;
        Ok(SignedText(text.to_string()))
    }

    /// The text, exactly as signed.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The text's bytes, which its signature and Content Hash are over.
    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }
}

impl Display for SignedText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Writes and reads each scalar as a JSON string, in its Display form and through its parse.
macro_rules! string_serde {
    ($($scalar:ident),*) => {$(
        impl Serialize for $scalar {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.collect_str(self)
            }
        }

        impl<'de> Deserialize<'de> for $scalar {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let text = <std::borrow::Cow<'de, str>>::deserialize(deserializer)?;
                $scalar::parse(&text).map_err(D::Error::custom)
            }
        }
    )*};
}

string_serde!(Time, Date, Duration, Bytes, PublicKey, SignedText);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_written_as_read_and_only_in_utc() {
        for text in [
            "2026-12-05T10:02:11Z",
            "2026-12-05T10:02:11.5Z",
            "2026-12-05T10:02:11.123456789Z",
        ] {
            assert_eq!(Time::parse(text).unwrap().to_string(), text);
        }
        assert!(Time::parse("2026-12-05T10:02:11+01:00").is_err());
        assert!(Time::parse("2026-12-05").is_err());
    }

    #[test]
    fn a_date_is_only_year_month_day() {
        assert_eq!(Date::parse("2026-12-05").unwrap().to_string(), "2026-12-05");
        assert!(Date::parse("2026-12-5").is_err());
        assert!(Date::parse("2026-12-05T00:00:00Z").is_err());
    }

    #[test]
    fn a_duration_is_strict_iso_8601() {
        for text in ["P1M", "P7D", "P1Y2M3W4D", "PT12H", "P1DT30M", "PT0S"] {
            assert_eq!(Duration::parse(text).unwrap().as_str(), text);
        }
        for text in ["", "P", "PT", "1M", "P1", "PM", "P1D2M", "P1.5D", "PT1Y", "P1MT"] {
            assert!(Duration::parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn bytes_are_padded_and_public_keys_are_not() {
        assert_eq!(Bytes::parse("AQI=").unwrap().as_slice(), &[1, 2]);
        assert!(Bytes::parse("AQI").is_err());
        assert_eq!(PublicKey::parse("AQI").unwrap().as_slice(), &[1, 2]);
        assert!(PublicKey::parse("AQI=").is_err());
    }

    #[test]
    fn a_signed_text_is_kept_exactly_and_is_one_line_of_json() {
        let text = r#"{"b":1,  "a":2}"#;
        let json = serde_json::to_string(&text).unwrap();
        let signed: SignedText = serde_json::from_str(&json).unwrap();
        assert_eq!(signed.as_str(), text);
        assert_eq!(serde_json::to_string(&signed).unwrap(), json);
        assert!(SignedText::parse("{\"a\":\n1}").is_err());
        assert!(SignedText::parse("{\"a\":").is_err());
    }
}
