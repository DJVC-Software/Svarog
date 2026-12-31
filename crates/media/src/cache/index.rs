//! Ce que le cache sait de ses entrées : leur clé, leur poids, et l'ordre
//! dans lequel on les a demandées. C'est l'index qui fait foi, pas le
//! disque : un fichier que l'index ne connaît pas n'est pas une entrée, et
//! un fichier partiel n'y entre jamais (`cache.rs`).
//!
//! L'ordre d'accès est un compteur, pas une date : deux demandes dans la
//! même seconde restent ordonnées, et une horloge qui recule ne change pas
//! qui est le moins récent. `clock` est la dernière valeur donnée ; chaque
//! entrée garde celle de son dernier accès. Sérialisé par `derive` dans
//! `cache.json` (`disk.rs`), un champ inconnu refusé plutôt qu'ignoré, et
//! `version` en tête : un fichier d'une autre version — celle d'un code
//! plus récent, dont les champs ne sont pas ceux-ci — se reconnaît avant
//! qu'un champ inconnu ne le fasse passer pour corrompu.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::CacheStats;

/// Les entrées du cache, par clé, et le compteur d'accès.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Index {
    version: u32,
    clock: u64,
    entries: BTreeMap<String, Entry>,
}

impl Default for Index {
    fn default() -> Self {
        Self {
            version: Self::VERSION,
            clock: 0,
            entries: BTreeMap::new(),
        }
    }
}

/// Une entrée : son poids et son dernier accès.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Entry {
    /// Octets du fichier, tels que mesurés au renommage.
    pub bytes: u64,
    /// Valeur de `clock` au dernier accès.
    pub last_access: u64,
}

impl Index {
    /// La forme de `cache.json` que ce code écrit et lit ; une autre fait
    /// repartir le cache vide (`disk.rs`).
    pub(super) const VERSION: u32 = 1;

    /// Marque `key` comme la plus récente ; `false` si l'index ne la
    /// connaît pas, et rien ne change alors.
    pub(super) fn touch(&mut self, key: &str) -> bool {
        let Some(entry) = self.entries.get_mut(key) else {
            return false;
        };
        self.clock += 1;
        entry.last_access = self.clock;
        true
    }

    /// Enregistre `key` avec `bytes`, comme la plus récente ; une entrée
    /// du même nom est remplacée.
    pub(super) fn insert(&mut self, key: String, bytes: u64) {
        self.clock += 1;
        self.entries.insert(
            key,
            Entry {
                bytes,
                last_access: self.clock,
            },
        );
    }

    /// Oublie `key` ; `None` si l'index ne la connaissait pas.
    pub(super) fn remove(&mut self, key: &str) -> Option<Entry> {
        self.entries.remove(key)
    }

    /// Les clés du moins récent au plus récent, sans `except` : l'ordre
    /// d'éviction quand le plafond est dépassé, l'entrée qu'on vient de
    /// produire mise à part.
    pub(super) fn oldest_first_except(&self, except: Option<&str>) -> Vec<String> {
        let mut by_age: Vec<(u64, &String)> = self
            .entries
            .iter()
            .filter(|(key, _)| Some(key.as_str()) != except)
            .map(|(key, entry)| (entry.last_access, key))
            .collect();
        by_age.sort_unstable();
        by_age.into_iter().map(|(_, key)| key.clone()).collect()
    }

    /// Nombre d'entrées et somme de leurs octets.
    pub(super) fn stats(&self) -> CacheStats {
        CacheStats {
            entries: self.entries.len(),
            bytes: self.entries.values().map(|entry| entry.bytes).sum(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn a_touch_makes_the_entry_the_most_recent_and_an_unknown_key_changes_nothing() {
        let mut index = Index::default();
        index.insert("a".to_owned(), 1);
        index.insert("b".to_owned(), 2);
        index.insert("c".to_owned(), 3);
        assert_eq!(index.oldest_first_except(None), ["a", "b", "c"]);
        assert!(index.touch("a"));
        assert_eq!(index.oldest_first_except(None), ["b", "c", "a"]);
        assert_eq!(index.oldest_first_except(Some("b")), ["c", "a"]);
        let before = index.clone();
        assert!(!index.touch("zz"));
        assert_eq!(index, before);
    }

    #[test]
    fn stats_count_the_entries_and_sum_their_bytes_through_insert_and_remove() {
        let mut index = Index::default();
        assert_eq!(
            index.stats(),
            CacheStats {
                entries: 0,
                bytes: 0
            }
        );
        index.insert("a".to_owned(), 4_000_000);
        index.insert("b".to_owned(), 2_000_000);
        index.insert("a".to_owned(), 1_000_000);
        assert_eq!(
            index.stats(),
            CacheStats {
                entries: 2,
                bytes: 3_000_000
            },
            "une clé réinsérée remplace son entrée"
        );
        assert_eq!(index.remove("b").map(|entry| entry.bytes), Some(2_000_000));
        assert_eq!(index.remove("b"), None);
        assert_eq!(
            index.stats(),
            CacheStats {
                entries: 1,
                bytes: 1_000_000
            }
        );
    }

    #[test]
    fn json_opens_with_the_version_keys_the_entries_by_their_text_and_round_trips() -> TestResult {
        let mut index = Index::default();
        index.insert("0aad407564b2060f/proxy-540.mp4".to_owned(), 4_000_000);
        index.insert("0aad407564b2060f/thumb.webp".to_owned(), 12_345);
        assert!(index.touch("0aad407564b2060f/proxy-540.mp4"));
        let json = serde_json::to_string(&index)?;
        assert_eq!(
            json,
            concat!(
                r#"{"version":1,"clock":3,"entries":{"#,
                r#""0aad407564b2060f/proxy-540.mp4":{"bytes":4000000,"last_access":3},"#,
                r#""0aad407564b2060f/thumb.webp":{"bytes":12345,"last_access":2}}}"#
            )
        );
        assert_eq!(serde_json::from_str::<Index>(&json)?, index);
        Ok(())
    }

    #[test]
    fn json_refuses_an_unknown_field_on_the_index_and_on_an_entry() {
        let refused =
            serde_json::from_str::<Index>(r#"{"version":1,"clock":0,"entries":{},"root":"/tmp"}"#);
        assert!(
            refused.is_err_and(|error| error.to_string().starts_with("unknown field `root`")),
            "un champ inconnu n'est pas ignoré en silence"
        );
        let refused = serde_json::from_str::<Index>(
            r#"{"version":1,"clock":1,"entries":{"a":{"bytes":1,"last_access":1,"path":"a"}}}"#,
        );
        assert!(
            refused.is_err_and(|error| error.to_string().starts_with("unknown field `path`")),
            "la clé est le chemin, une entrée n'en porte pas un second"
        );
    }
}
