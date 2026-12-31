//! Le fil de l'onglet Générer (SV-472), tel qu'il se garde avec le projet :
//! chaque demande, le fournisseur qui l'a reçue par son compte, et ce
//! qu'elle a rendu, par le nom de son fichier à côté du fil.
//!
//! **Aucune clé n'y entre** : le fil nomme un compte (`elevenlabs`,
//! `mcp:sons`), jamais ce que le trousseau garde pour lui.
//!
//! **Rien ne se refait à la relecture** : une demande encore en vol quand
//! le fil a été écrit se relit interrompue, et ne repart que d'un geste.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::domain::Styling;
use crate::provider::Capability;

/// Une demande, telle qu'elle est partie.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Request {
    /// Voix, bruitage ou musique.
    pub kind: Capability,
    /// Le compte du fournisseur.
    pub account: String,
    /// Son nom, tel que le choix le montrait.
    pub provider: String,
    /// La phrase à dire, ou la description du son.
    pub prompt: String,
    /// La durée demandée, en millisecondes.
    #[serde(default)]
    pub millis: Option<u32>,
    /// La voix demandée.
    #[serde(default)]
    pub voice: Option<String>,
    /// Le son d'exemple joint.
    #[serde(default)]
    pub reference: Option<PathBuf>,
    /// Ce qu'une demande de texte écrit (SV-473) : un texte, ou un
    /// préréglage de titre.
    #[serde(default, skip_serializing_if = "Writing::is_plain")]
    pub writing: Writing,
}

/// Ce qu'une demande de texte porte en plus de l'invite (SV-473) : la
/// chaîne dont les exemples partent avec elle, l'accroche du catalogue
/// d'où elle part, et vrai pour un style de titre plutôt qu'un texte.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Writing {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub style: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hook: Option<String>,
}

impl Writing {
    fn is_plain(&self) -> bool {
        *self == Self::default()
    }
}

/// Ce qu'une demande a rendu.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Outcome {
    /// Partie, sans réponse encore.
    Waiting,
    /// Le fichier rendu, par son nom, à côté du fil.
    Made {
        /// Son nom de fichier.
        file: String,
    },
    /// Le texte écrit (SV-473).
    Written(String),
    /// Le préréglage de titre écrit, jugé dans les limites du rendu.
    Styled(Styling),
    /// Ce qui l'a empêchée, en clair.
    Failed(String),
    /// La fenêtre s'est fermée pendant le vol.
    Interrupted,
}

/// Un tour du fil : la demande, son issue, et où son résultat a été rangé.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Turn {
    /// Son numéro, unique dans le fil.
    pub id: u32,
    pub request: Request,
    pub outcome: Outcome,
    /// La place dans la bibliothèque où il a été ajouté (`Bruitages/whoosh`).
    #[serde(default)]
    pub shelved: Option<String>,
}

/// Le fil entier.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Thread {
    #[serde(default)]
    pub turns: Vec<Turn>,
}

impl Thread {
    /// Ce que `bytes` portent ; un fil vide s'ils ne se lisent pas. Une
    /// demande en vol à l'écriture se relit interrompue.
    pub(crate) fn read(bytes: &[u8]) -> Self {
        let mut thread: Self = serde_json::from_slice(bytes).unwrap_or_default();
        for turn in &mut thread.turns {
            if turn.outcome == Outcome::Waiting {
                turn.outcome = Outcome::Interrupted;
            }
        }
        thread
    }

    /// Le fil, tel qu'il s'écrit.
    pub(crate) fn write(&self) -> serde_json::Result<Vec<u8>> {
        serde_json::to_vec_pretty(self)
    }

    /// Un tour neuf pour `request`, en vol ; son numéro.
    pub(crate) fn open(&mut self, request: Request) -> u32 {
        let id = self.turns.iter().map(|turn| turn.id + 1).max().unwrap_or(1);
        self.turns.push(Turn {
            id,
            request,
            outcome: Outcome::Waiting,
            shelved: None,
        });
        id
    }

    /// Le tour `id`.
    pub(crate) fn turn(&self, id: u32) -> Option<&Turn> {
        self.turns.iter().find(|turn| turn.id == id)
    }

    /// Le tour `id`, à changer.
    pub(crate) fn turn_mut(&mut self, id: u32) -> Option<&mut Turn> {
        self.turns.iter_mut().find(|turn| turn.id == id)
    }
}
