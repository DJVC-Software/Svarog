//! Ce qu'un fournisseur accepte pour un son (SV-472) : une durée et ses
//! bornes, une voix, un son d'exemple ; et ce qu'il annonce de son coût.
//! La fenêtre ne propose que ce qu'il prend, et dit ce qu'il ne prend pas.
//!
//! **Le coût n'est dit que s'il se compte sans deviner** : `ElevenLabs`
//! décompte la voix de `eleven_multilingual_v2` au caractère, la voix
//! locale ne coûte rien. Le prix d'un bruitage, d'une musique ou de la
//! voix d'`OpenAI` (facturée en jetons) dépend du tarif du compte, que
//! l'API ne dit pas avant l'appel : Svarog dit alors qu'il ne le connaît
//! pas, plutôt qu'un chiffre faux.

use super::catalog::Known;
use super::kind::Capability;
use super::port::Takes;

/// Les bornes d'un bruitage `ElevenLabs`, en millisecondes.
const EFFECT_MILLIS: (u32, u32) = (500, 30_000);
/// Les bornes d'une musique `ElevenLabs`, en millisecondes.
const MUSIC_MILLIS: (u32, u32) = (3_000, 600_000);
/// Les bornes d'une durée qu'un outil MCP prend sans les dire.
const ANY_MILLIS: (u32, u32) = (500, 600_000);
/// Les voix du modèle de synthèse d'`OpenAI`.
const OPENAI_VOICES: &[&str] = &[
    "alloy", "ash", "ballad", "coral", "echo", "fable", "nova", "onyx", "sage", "shimmer", "verse",
];

/// La voix d'`ElevenLabs` : son identifiant, sans défaut.
const ELEVENLABS_VOICE: VoiceTerm = VoiceTerm {
    required: true,
    hint: "l'identifiant d'une voix ElevenLabs",
    choices: &[],
};
/// La voix d'`OpenAI` : un nom de la liste, `alloy` par défaut.
const OPENAI_VOICE: VoiceTerm = VoiceTerm {
    required: false,
    hint: "une voix d'OpenAI",
    choices: OPENAI_VOICES,
};
/// La voix locale : le fichier `.onnx` de Piper.
const LOCAL_VOICE: VoiceTerm = VoiceTerm {
    required: true,
    hint: "le chemin du fichier .onnx de la voix",
    choices: &[],
};

/// La voix qu'un fournisseur prend.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VoiceTerm {
    /// Vrai s'il n'en a pas par défaut : sans elle, rien ne part.
    pub required: bool,
    /// Ce que le champ attend, en clair.
    pub hint: &'static str,
    /// Les voix à proposer ; aucune pour un champ libre.
    pub choices: &'static [&'static str],
}

/// Comment un fournisseur compte ce qu'il fait payer, quand il le dit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Billing {
    /// Au caractère de la phrase dite.
    Characters,
    /// Rien : le poste fait le travail.
    Free,
}

/// Ce qu'un fournisseur accepte pour une sorte de son.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Terms {
    /// Les bornes de la durée, en millisecondes, s'il en prend une.
    pub millis: Option<(u32, u32)>,
    /// La voix, s'il en prend une.
    pub voice: Option<VoiceTerm>,
    /// Vrai s'il prend un son d'exemple.
    pub reference: bool,
    /// Ce qu'il annonce du coût.
    pub billing: Option<Billing>,
}

impl Terms {
    /// Le coût d'une demande de `prompt`, en clair, avant l'envoi.
    #[must_use]
    pub fn cost(&self, prompt: &str) -> String {
        match self.billing {
            Some(Billing::Characters) => {
                let count = prompt.chars().count();
                format!("Coût : {count} caractères décomptés du crédit")
            }
            Some(Billing::Free) => "Coût : rien, sur le poste".to_owned(),
            None => "Coût : non annoncé par le fournisseur".to_owned(),
        }
    }

    /// Ce qu'un outil MCP prend, d'après son schéma.
    pub(crate) fn offered(takes: Takes) -> Self {
        Self {
            millis: takes.duration.then_some(ANY_MILLIS),
            voice: takes.voice.then_some(VoiceTerm {
                required: false,
                hint: "la voix, telle que le serveur la nomme",
                choices: &[],
            }),
            reference: takes.reference,
            billing: None,
        }
    }
}

impl Known {
    /// Ce qu'il accepte pour `kind` ; rien s'il ne la fait pas.
    #[must_use]
    pub const fn terms(self, kind: Capability) -> Terms {
        let none = Terms {
            millis: None,
            voice: None,
            reference: false,
            billing: None,
        };
        match (self, kind) {
            (Self::ElevenLabs, Capability::Voice) => Terms {
                voice: Some(ELEVENLABS_VOICE),
                billing: Some(Billing::Characters),
                ..none
            },
            (Self::ElevenLabs, Capability::Effect) => Terms {
                millis: Some(EFFECT_MILLIS),
                ..none
            },
            (Self::ElevenLabs, Capability::Music) => Terms {
                millis: Some(MUSIC_MILLIS),
                ..none
            },
            (Self::OpenAi, Capability::Voice) => Terms {
                voice: Some(OPENAI_VOICE),
                ..none
            },
            (Self::LocalVoice, Capability::Voice) => Terms {
                voice: Some(LOCAL_VOICE),
                billing: Some(Billing::Free),
                ..none
            },
            _ => none,
        }
    }
}
