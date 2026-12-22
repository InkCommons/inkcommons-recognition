//! Ruling ids of the InkCommons Core notebook rulings catalogue, accepted
//! as the optional `guides.ruling` of capture manifests: which catalogue
//! ruling the site drew behind the pad. The list is `schema/ruling-ids.json`,
//! copied from inkcommons-core; ids are only ever added.

use serde_json::Value;
use std::collections::BTreeSet;
use std::sync::OnceLock;

const IDS: &str = include_str!("../../../schema/ruling-ids.json");

/// The known ruling ids.
pub fn ids() -> &'static BTreeSet<String> {
    static SET: OnceLock<BTreeSet<String>> = OnceLock::new();
    SET.get_or_init(|| {
        let doc: Value = serde_json::from_str(IDS).expect("schema/ruling-ids.json is JSON");
        doc["ids"]
            .as_array()
            .expect("schema/ruling-ids.json has ids")
            .iter()
            .map(|v| v.as_str().expect("ruling ids are strings").to_owned())
            .collect()
    })
}

/// Whether `value` is a known ruling id.
pub fn known(value: &Value) -> bool {
    value.as_str().is_some_and(|id| ids().contains(id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ids_are_well_formed_and_known() {
        assert!(ids().len() >= 72);
        for id in ids() {
            assert!(
                id.len() <= 64
                    && id.chars().all(|c| c.is_ascii_lowercase()
                        || c.is_ascii_digit()
                        || c == '-'
                        || c == '.'),
                "{id}"
            );
        }
        for id in [
            "fr-seyes-2",
            "de-lineatur-1",
            "cn-tianzige-14",
            "ar-school-four-line",
        ] {
            assert!(known(&json!(id)), "{id}");
        }
        for bad in [
            json!("fr-seyes-9"),
            json!(""),
            json!(null),
            json!(1),
            json!(["fr-seyes-2"]),
        ] {
            assert!(!known(&bad), "{bad}");
        }
    }
}
