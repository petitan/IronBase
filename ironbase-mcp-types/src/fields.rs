//! Names of the fields the server writes into documents
//!
//! Auto-embedding stores, next to its target field (the vector), the hash of
//! the text the vector was made from, and during a re-embed a shadow vector.
//! Clients recognise these server-managed fields by these names.

/// Suffix of the field next to an auto-embed target that records which
/// source text its vector was made from: `<target_field>_source_hash` (D4)
pub const SOURCE_HASH_SUFFIX: &str = "_source_hash";

/// Suffix of the shadow field a forced re-embed fills next to its target:
/// `<target_field>__next` (D3)
pub const SHADOW_SUFFIX: &str = "__next";

/// The source-hash field of `target_field`
pub fn source_hash_field(target_field: &str) -> String {
    format!("{target_field}{SOURCE_HASH_SUFFIX}")
}

/// The shadow field of `target_field`
pub fn shadow_field(target_field: &str) -> String {
    format!("{target_field}{SHADOW_SUFFIX}")
}

/// Every field the server writes for the auto-embed target `target_field`:
/// the vector, its source hash, and the shadow pair of a re-embed
pub fn managed_fields(target_field: &str) -> [String; 4] {
    let shadow = shadow_field(target_field);
    [
        target_field.to_string(),
        source_hash_field(target_field),
        source_hash_field(&shadow),
        shadow,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_managed_field_names() {
        assert_eq!(
            managed_fields("emb"),
            [
                "emb",
                "emb_source_hash",
                "emb__next_source_hash",
                "emb__next"
            ]
        );
    }
}
