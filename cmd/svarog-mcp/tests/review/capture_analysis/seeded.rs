//! L'histoire des posts de la capture de l'Analyse (SV-459) : une
//! première fenêtre relève le faux Buffer et écrit le fichier de
//! Diffusion ; on y ajoute à chaque post les relevés qu'une relève
//! régulière aurait gardés (toutes les heures pendant deux jours, puis
//! tous les jours), et la fenêtre de la capture le relit. La prévision
//! précoce a ainsi une histoire à rejouer.

use std::io;
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::{Value, json};

use super::rich::seen;

const HOUR: i64 = 3_600;
const DAY: i64 = 24 * HOUR;

/// Le fichier de Diffusion, en mémoire, partagé entre les deux fenêtres.
#[derive(Clone, Debug, Default)]
pub(super) struct Jar(Arc<Mutex<Vec<u8>>>);

impl Jar {
    fn bytes(&self) -> Vec<u8> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn set(&self, bytes: Vec<u8>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = bytes;
    }

    /// Ajoute à chaque post du fichier son histoire jusqu'à `until`.
    pub(super) fn lived(&self, until: i64) -> Result<(), Box<dyn std::error::Error>> {
        let mut file: Value = serde_json::from_slice(&self.bytes())?;
        let entries = file["archive"]["entries"]
            .as_array_mut()
            .ok_or("pas d'histoire")?;
        for entry in entries {
            let id = entry["key"].as_str().unwrap_or_default().to_owned();
            let sent = entry["post"]["at"].as_i64().ok_or("pas de date")?;
            let mut ages: Vec<i64> = (1..=48).map(|hours| hours * HOUR).collect();
            ages.extend((3..90).map(|days| days * DAY));
            let mut points: Vec<Value> = ages
                .into_iter()
                .filter(|age| sent + age < until)
                .filter_map(|age| {
                    let views = seen(&id, sent, sent + age)?;
                    Some(json!({ "t": sent + age, "v": views, "e": (views * 0.05).round() }))
                })
                .collect();
            if let Some(kept) = entry["points"].as_array() {
                points.extend(kept.iter().cloned());
            }
            entry["points"] = json!(points);
        }
        self.set(serde_json::to_vec(&file)?);
        Ok(())
    }
}

impl svarog_review::Stash for Jar {
    fn read(&self) -> Vec<u8> {
        self.bytes()
    }

    fn write(&self, bytes: &[u8]) -> io::Result<()> {
        self.set(bytes.to_vec());
        Ok(())
    }
}
