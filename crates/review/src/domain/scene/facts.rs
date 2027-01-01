//! Ce que la scène porte du projet à côté de ses pistes (SV-349) : sa
//! durée, sa cadence, sa résolution, ses médias, et ce que son historique
//! peut défaire ou refaire. C'est ce que la barre du projet et le panneau
//! des médias montrent.
//!
//! Lu là où la scène l'est, sans aucun appel de plus : du résumé de la
//! première page de `timeline_inspect` et des pages de `media_list`, ou de
//! la ressource du projet sur le serveur partagé (`current.rs`).

use serde::{Deserialize, Deserializer};
use svarog_timeline::{FrameRate, Master, Timecode};

use super::Scene;

impl Scene {
    /// Le projet à côté de ses pistes, tel que la lecture l'a rendu.
    #[must_use]
    pub const fn facts(&self) -> &Facts {
        &self.facts
    }
}

/// Le cadre du projet, en pixels, fixé à sa création.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Resolution {
    /// Sa largeur.
    pub width: u32,
    /// Sa hauteur.
    pub height: u32,
}

/// Un média du projet, tel que `media_list` le nomme : jamais son chemin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Medium {
    /// L'identifiant que le serveur lui donne.
    pub id: String,
    /// Le nom du fichier où il a été vu pour la dernière fois ; `None`
    /// pour un chemin qui n'en a pas.
    pub name: Option<String>,
    /// Sa durée.
    pub duration: Timecode,
    /// Sa recette et son état, s'il est généré (SV-513).
    pub generated: Option<super::Generation>,
    /// Ses analyses de stabilisation, une par force que ses clips
    /// demandent (SV-522) ; vide sans clip stabilisé.
    pub steadying: Vec<super::Analysis>,
    /// L'état du pré-rendu d'un bloc imbriqué (SV-525) : `ready`,
    /// `rendering`, `waiting` ou `failed` ; `None` pour un autre média.
    pub nested: Option<String>,
    /// Où en est le pré-rendu d'un bloc qui se rend, en pour cent
    /// (SV-526) ; `None` sans rendu en cours.
    pub progress: Option<u8>,
    /// Le contenu d'un bloc imbriqué (SV-526), ce que la timeline montre
    /// quand on l'ouvre ; `None` pour un autre média, ou si le serveur ne
    /// l'a pas écrit.
    pub content: Option<svarog_timeline::Nest>,
}

/// Ce que l'historique du projet peut défaire et refaire : le nom de
/// l'opération qu'une annulation défait, celle qu'un rétablissement
/// refait, `None` du côté vide.
///
/// En attache enfant, chaque échange rouvre le projet, dont l'historique
/// naît vide : les deux côtés y sont toujours vides. Seul le serveur
/// partagé tient l'historique de l'agent d'un appel à l'autre.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct History {
    /// La prochaine opération défaite.
    pub undo: Option<String>,
    /// La prochaine opération refaite.
    pub redo: Option<String>,
}

/// Le projet à côté de ses pistes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    /// La durée de la timeline, que le serveur calcule.
    pub duration: Timecode,
    /// La cadence du projet, fixée à sa création.
    pub frame_rate: FrameRate,
    /// Le cadre du projet.
    pub resolution: Resolution,
    /// Ses médias, dans l'ordre du catalogue.
    pub media: Vec<Medium>,
    /// Ce que son historique peut défaire et refaire.
    pub history: History,
    /// Sa cible de sonie et son plafond de crête (SV-475), que la lecture
    /// fait entendre et que la carte Master règle.
    pub master: Master,
}

/// Le master tel que `timeline_inspect` l'écrit, en LUFS et en dBTP.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MasterWire {
    lufs: Option<f64>,
    true_peak: Option<f64>,
}

/// Le master d'une page, ramené aux dixièmes du domaine.
pub(super) fn master<'de, D: Deserializer<'de>>(read: D) -> Result<Master, D::Error> {
    let wire = MasterWire::deserialize(read)?;
    // Écrits au dixième par le serveur : l'arrondi ne fait que relire.
    #[expect(clippy::cast_possible_truncation, reason = "dixièmes bornés")]
    let tenths = |value: f64| (value * 10.0).round() as i32;
    Master::new(wire.lufs.map(tenths), wire.true_peak.map(tenths)).map_err(serde::de::Error::custom)
}
