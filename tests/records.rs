//! Reads every example in docs/record-types.md as the record type it is an example of, from the generated
//! `bruce_db::records`, and checks that writing it again gives the same JSON, so that the schema, its examples and the
//! Rust types cannot drift apart.
//!
//! docs/tools/record_types.py writes the examples, each with its type's name, to tests/record_examples.json.

use bruce_db::records::*;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

/// One example: the name of its type in the schema, and its JSON text.
#[derive(Deserialize)]
struct Example {
    #[serde(rename = "type")]
    type_name: String,
    json: String,
}

/// An example's text with an ellipsis, `…`, stands for a value too long to show, such as a key or a signature, which
/// is cut short and so is not valid; such an example is read only for its shape, with each such value made valid.
const ELLIPSIS: char = '…';

/// Reads the text as a T and writes it again, failing with the type's name and the error if either does not work, or
/// if the JSON written differs from the JSON read in anything but its fields' order.
fn round_trip<T: DeserializeOwned + serde::Serialize>(type_name: &str, text: &str) -> Result<(), String> {
    let record: T = serde_json::from_str(text).map_err(|error| format!("{type_name}: {error:#}\n{text}"))?;
    let written = serde_json::to_value(&record).map_err(|error| format!("{type_name}: {error:#}"))?;
    let read: Value = serde_json::from_str(text).map_err(|error| format!("{type_name}: {error:#}"))?;
    if canonical_ids(&written) != canonical_ids(&read) {
        return Err(format!(
            "{type_name} was written differently:\n read    {read}\n written {written}"
        ));
    }
    Ok(())
}

/// The value with each string which is a Bruce ID in another form written in the Canonical form, as a record writes
/// every ID, so that an example which shows an ID in its Short form, as people read them, compares equal.
fn canonical_ids(value: &Value) -> Value {
    match value {
        Value::String(text) => match bruce_graphql::bruce_id::BruceId::parse_str(text) {
            Ok(id) if text.contains('-') => Value::String(id.canonical()),
            _ => value.clone(),
        },
        Value::Array(items) => Value::Array(items.iter().map(canonical_ids).collect()),
        Value::Object(fields) => Value::Object(fields.iter().map(|(k, v)| (k.clone(), canonical_ids(v))).collect()),
        other => other.clone(),
    }
}

/// Replaces each string cut short with an ellipsis by a valid value of the same field: Base64 of 32 zero bytes, with
/// padding for Bytes and without for a PublicKey, which the examples distinguish by the field's name. A signed text,
/// a string holding JSON, is filled within, as it is the values inside it which are cut short.
fn fill_ellipses(value: &mut Value, field: &str) {
    match value {
        Value::String(text) if text.contains(ELLIPSIS) && text.starts_with('{') => {
            let mut inner: Value = serde_json::from_str(text).expect("a signed text in an example is not JSON");
            fill_ellipses(&mut inner, "");
            *text = inner.to_string();
        }
        Value::String(text) if text.contains(ELLIPSIS) => {
            *text = if field == "publicKey" {
                "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA".to_string()
            } else {
                "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=".to_string()
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|item| fill_ellipses(item, field)),
        Value::Object(fields) => fields.iter_mut().for_each(|(name, item)| fill_ellipses(item, name)),
        _ => {}
    }
}

/// Reads the text as the named type.
fn check(type_name: &str, text: &str) -> Result<(), String> {
    match type_name {
        "Signature" => round_trip::<Signature>(type_name, text),
        "Endpoint" => round_trip::<Endpoint>(type_name, text),
        "Record" => round_trip::<Record>(type_name, text),
        "ReviewStatement" => round_trip::<ReviewStatement>(type_name, text),
        "Review" => round_trip::<Review>(type_name, text),
        "NotaryStatement" => round_trip::<NotaryStatement>(type_name, text),
        "Notarisation" => round_trip::<Notarisation>(type_name, text),
        "Version" => round_trip::<Version>(type_name, text),
        "Item" => round_trip::<Item>(type_name, text),
        "Payload" => round_trip::<Payload>(type_name, text),
        "Domain" => round_trip::<Domain>(type_name, text),
        "Principal" => round_trip::<Principal>(type_name, text),
        "Device" => round_trip::<Device>(type_name, text),
        "Key" => round_trip::<Key>(type_name, text),
        "Delegation" => round_trip::<Delegation>(type_name, text),
        "SecurityContext" => round_trip::<SecurityContext>(type_name, text),
        "SCKey" => round_trip::<ScKey>(type_name, text),
        "Membership" => round_trip::<Membership>(type_name, text),
        "IndexEntry" => round_trip::<IndexEntry>(type_name, text),
        "IdMark" => round_trip::<IdMark>(type_name, text),
        "SubBlockGrant" => round_trip::<SubBlockGrant>(type_name, text),
        "SubBlockRequest" => round_trip::<SubBlockRequest>(type_name, text),
        "SecurityContextMemberKey" => round_trip::<SecurityContextMemberKey>(type_name, text),
        "Policy" => round_trip::<Policy>(type_name, text),
        "Binding" => round_trip::<Binding>(type_name, text),
        "CipherSuite" => round_trip::<CipherSuite>(type_name, text),
        "Node" => round_trip::<Node>(type_name, text),
        "Peering" => round_trip::<Peering>(type_name, text),
        "Pool" => round_trip::<Pool>(type_name, text),
        "Descriptor" => round_trip::<Descriptor>(type_name, text),
        "Export" => round_trip::<Export>(type_name, text),
        "Attestation" => round_trip::<Attestation>(type_name, text),
        "Revocation" => round_trip::<Revocation>(type_name, text),
        "LocalException" => round_trip::<LocalException>(type_name, text),
        "Allocation" => round_trip::<Allocation>(type_name, text),
        "Contact" => round_trip::<Contact>(type_name, text),
        "Announcement" => round_trip::<Announcement>(type_name, text),
        "Answer" => round_trip::<Answer>(type_name, text),
        other => Err(format!("no type {other} in this test's list; add it")),
    }
}

#[test]
fn every_example_in_record_types_reads_as_its_type_and_writes_back() {
    let examples: Vec<Example> =
        serde_json::from_str(include_str!("record_examples.json")).expect("tests/record_examples.json is not valid");
    assert!(!examples.is_empty());
    let mut failures = Vec::new();
    for example in &examples {
        let text = if example.json.contains(ELLIPSIS) {
            let mut value: Value = serde_json::from_str(&example.json).expect("an example is not JSON");
            fill_ellipses(&mut value, "");
            value.to_string()
        } else {
            example.json.clone()
        };
        if let Err(failure) = check(&example.type_name, &text) {
            failures.push(failure);
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} examples failed:\n\n{}",
        failures.len(),
        examples.len(),
        failures.join("\n\n")
    );
}
