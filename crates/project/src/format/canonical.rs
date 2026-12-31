//! L'écriture canonique d'une valeur JSON (ADR 0005) : dans chaque objet,
//! `schema_version` d'abord, puis les autres clés dans l'ordre de leurs
//! octets ; les tableaux dans leur ordre ; les scalaires tels quels.
//!
//! serde écrit une structure dans l'ordre de ses champs et une carte dans
//! l'ordre de ses clés : ni l'un ni l'autre ne donne un texte qui ne
//! dépende que du contenu, et le premier changerait le fichier à chaque
//! champ déplacé dans un domaine. Trier ici, en réécrivant la valeur,
//! plutôt que compter sur l'ordre de `serde_json::Map` : sa feature
//! `preserve_order`, qu'un crate de l'arbre peut activer sans qu'une ligne
//! d'ici bouge, en fait une carte d'insertion.

use std::cmp::Ordering;

use serde::ser::{Serialize, SerializeMap, Serializer};
use serde_json::Value;

/// La clé qui passe devant toutes les autres : un lecteur la lit avant
/// tout, et une personne la voit sur la première ligne. Elle n'existe qu'à
/// la racine, les domaines la refusent.
const FIRST: &str = "schema_version";

/// Une valeur JSON écrite clés triées, à tous les niveaux.
pub(super) struct Canonical<'a>(pub(super) &'a Value);

impl Serialize for Canonical<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.0 {
            Value::Object(fields) => {
                let mut entries: Vec<(&String, &Value)> = fields.iter().collect();
                entries.sort_by(|(left, _), (right, _)| key_order(left, right));
                let mut map = serializer.serialize_map(Some(entries.len()))?;
                for (key, value) in entries {
                    map.serialize_entry(key, &Canonical(value))?;
                }
                map.end()
            }
            Value::Array(items) => serializer.collect_seq(items.iter().map(Canonical)),
            scalar => scalar.serialize(serializer),
        }
    }
}

/// `schema_version` avant tout, puis l'ordre des octets.
fn key_order(left: &str, right: &str) -> Ordering {
    (left != FIRST, left).cmp(&(right != FIRST, right))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// L'ordre des octets, la carte de `serde_json` le donne déjà sans
    /// `preserve_order` ; ce que ce test peut voir tomber, c'est
    /// `schema_version` en tête, la descente dans les tableaux et les
    /// objets, et les scalaires laissés tels quels.
    #[test]
    fn objects_are_written_schema_version_first_then_keys_in_byte_order_at_every_level() {
        let value = json!({
            "z": 1,
            "a": [{"b": null, "schema_version": 0, "Z": "é"}, 2.5, "x"],
            "schema_version": 1,
            "é": {"schema_version": 3, "a": true},
        });
        assert_eq!(
            serde_json::to_string(&Canonical(&value)).ok().as_deref(),
            Some(concat!(
                r#"{"schema_version":1,"a":[{"schema_version":0,"Z":"é","b":null},2.5,"x"],"#,
                r#""z":1,"é":{"schema_version":3,"a":true}}"#
            ))
        );
    }

    #[test]
    fn schema_version_precedes_every_key_and_the_rest_follows_str_order() {
        assert_eq!(key_order(FIRST, "a"), Ordering::Less);
        assert_eq!(key_order("~", FIRST), Ordering::Greater);
        assert_eq!(key_order(FIRST, FIRST), Ordering::Equal);
        assert_eq!(
            key_order("Z", "a"),
            Ordering::Less,
            "majuscules avant minuscules"
        );
        assert_eq!(key_order("z", "é"), Ordering::Less, "ASCII avant le reste");
        assert_eq!(key_order("schema", "schema_version_2"), Ordering::Less);
    }
}
