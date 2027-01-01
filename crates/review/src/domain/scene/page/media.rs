//! Une ligne du catalogue, telle que `media_list` et la ressource du
//! projet l'écrivent : jamais un chemin.

use serde::Deserialize;
use svarog_timeline::Timecode;

/// Un média, le nom du fichier où il a été vu pour la dernière fois,
/// `null` pour un chemin qui n'en a pas, et sa durée.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub(in crate::domain::scene) struct MediaRow {
    pub(in crate::domain::scene) id: String,
    pub(in crate::domain::scene) file_name: Option<String>,
    pub(in crate::domain::scene) duration: Timecode,
    /// La recette et l'état d'un média généré (SV-513) ; absente d'un
    /// autre média, et d'un serveur d'avant elle.
    #[serde(default)]
    pub(in crate::domain::scene) generated: Option<crate::domain::scene::Generation>,
    /// Ses analyses de stabilisation (SV-522) ; absentes sans clip
    /// stabilisé, et d'un serveur d'avant elles.
    #[serde(default)]
    pub(in crate::domain::scene) stabilization: Vec<crate::domain::scene::Analysis>,
    /// Le nom et l'état d'un bloc imbriqué (SV-525) ; absent d'un autre
    /// média, et d'un serveur d'avant lui.
    #[serde(default)]
    pub(in crate::domain::scene) nested: Option<Nesting>,
}

/// Ce que `media_list` dit d'un bloc imbriqué ; son nom est déjà en
/// `file_name`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub(in crate::domain::scene) struct Nesting {
    pub(in crate::domain::scene) state: String,
    /// La part rendue, de 0 à 1, pendant un pré-rendu.
    #[serde(default, deserialize_with = "fraction")]
    pub(in crate::domain::scene) progress: Option<u8>,
    /// Le contenu, que la ressource du projet porte, et `media_list` sous
    /// `nested_content` (SV-526).
    #[serde(default)]
    pub(in crate::domain::scene) content: Option<svarog_timeline::Nest>,
}

/// Une part de 0 à 1 lue en pour cent ; le serveur l'écrit en flottant,
/// que la scène, comparée d'une relecture à l'autre, ne garde pas.
fn fraction<'de, D: serde::Deserializer<'de>>(reader: D) -> Result<Option<u8>, D::Error> {
    let read = Option::<f64>::deserialize(reader)?;
    // Bornée à [0, 100] avant la conversion : aucune troncature ne perd
    // plus que la décimale qu'on jette.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "borné à [0, 100]"
    )]
    Ok(read.map(|part| (part * 100.0).round().clamp(0.0, 100.0) as u8))
}
