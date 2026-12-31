//! Ce qu'on demande à un fournisseur, et ce qu'il rend, par sorte : du
//! texte, un son (voix, bruitage, musique), une image. Une demande ne porte
//! jamais la clé : l'adaptateur la tient.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Ce qu'un fournisseur sait faire.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Capability {
    /// Écrire : scripts, titres, légendes, styles de texte.
    Text,
    /// Dire un texte.
    Voice,
    /// Un bruitage.
    Effect,
    /// Une musique.
    Music,
    /// Une image.
    Image,
}

impl Capability {
    /// Toutes, dans l'ordre où les cartes les montrent.
    pub const ALL: [Self; 5] = [
        Self::Text,
        Self::Voice,
        Self::Effect,
        Self::Music,
        Self::Image,
    ];

    /// Le nom montré sur une carte.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Text => "Texte",
            Self::Voice => "Voix",
            Self::Effect => "Bruitage",
            Self::Music => "Musique",
            Self::Image => "Image",
        }
    }
}

/// Une demande de texte.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextAsk {
    /// Ce qu'on demande.
    pub prompt: String,
    /// Le ton, les exemples, les consignes ; vide s'il n'y en a pas.
    pub system: String,
    /// Le modèle ; celui que l'adaptateur choisit s'il n'y en a pas.
    pub model: Option<String>,
    /// Le schéma JSON que la réponse doit suivre à la lettre (SV-473) :
    /// la sortie structurée du service ; aucun pour du texte libre.
    pub schema: Option<serde_json::Value>,
}

/// Une demande de son : sa sorte dit l'appel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SoundAsk {
    /// Voix, bruitage ou musique ; toute autre capacité est refusée.
    pub kind: Capability,
    /// La phrase à dire, ou la description du son.
    pub prompt: String,
    /// La voix, telle que le fournisseur la nomme.
    pub voice: Option<String>,
    /// La durée voulue, en millisecondes, si le fournisseur l'accepte.
    pub millis: Option<u32>,
    /// Un son d'exemple (voix à imiter, ambiance à suivre), si le
    /// fournisseur en prend un (SV-472) : un fichier du poste.
    pub reference: Option<PathBuf>,
}

/// Une demande d'image.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImageAsk {
    /// Ce que l'image montre.
    pub prompt: String,
}

/// Une demande, quelle qu'en soit la sorte.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Du texte.
    Text(TextAsk),
    /// Un son.
    Sound(SoundAsk),
    /// Une image.
    Image(ImageAsk),
}

/// Un fichier rendu : ses octets et leur type MIME.
#[derive(Clone, PartialEq, Eq)]
pub struct Media {
    /// Le fichier.
    pub bytes: Vec<u8>,
    /// Son type MIME, tel que le fournisseur le dit.
    pub mime: String,
}

impl std::fmt::Debug for Media {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Media")
            .field("bytes", &self.bytes.len())
            .field("mime", &self.mime)
            .finish()
    }
}

/// Ce qu'une demande rend.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Made {
    /// Le texte écrit.
    Text(String),
    /// Le son rendu.
    Sound(Media),
    /// L'image rendue.
    Image(Media),
}
