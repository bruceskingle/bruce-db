//! Generates bruce-db's record types, `records::*`, from `graphql/records.graphql`, which docs/tools/record_types.py
//! writes from the schema in docs/record-types.md.

fn main() {
    println!("cargo::rerun-if-changed=graphql/records.graphql");
    let result = bruce_graphql_builder::builder("schema")
        .with_schema("graphql/records.graphql")
        .with_type("BruceId", "bruce_graphql::bruce_id::BruceId")
        .with_type("Time", "crate::scalars::Time")
        .with_type("Date", "crate::scalars::Date")
        .with_type("Duration", "crate::scalars::Duration")
        .with_type("Bytes", "crate::scalars::Bytes")
        .with_type("SignedText", "crate::scalars::SignedText")
        .with_type("PublicKey", "crate::scalars::PublicKey")
        .with_records("records")
        .build();
    if let Err(error) = result {
        // The builder has already reported each error against the schema.
        panic!("Unable to generate the record types from graphql/records.graphql: {error:#}");
    }
}
