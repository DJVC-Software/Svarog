//! Ce que le moteur compare (SV-436) : un post réduit à son compte, son
//! réseau, sa niche, son instant, sa performance relative et ses facteurs.
//! Le moteur ne connaît que des facteurs et des niveaux : rien n'y est
//! propre à une niche, la niche n'est qu'un découpage de plus.

use serde::{Deserialize, Serialize};

use super::age::{Maturity, Reading};
use super::drops::Trace;
use super::early::Forecast;
use super::retention::Seen;

/// Ce qui distingue des posts ; un essai déclaré (SV-462) garde le sien
/// dans le cache de l'analyse.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) enum Factor {
    Weekday,
    Hour,
    /// Le jour et la tranche horaire ensemble : un créneau.
    Slot,
    Duration,
    Cuts,
    Subtitles,
    Music,
    Media,
    Length,
    HashtagCount,
    Hashtag,
    Word,
    Series,
    /// L'ouverture du montage (SV-460) : un texte, une parole, une coupe
    /// dans les trois premières secondes.
    OpeningText,
    OpeningVoice,
    OpeningCut,
    Hook,
    Format,
    Tone,
    Cta,
    Structure,
    Topic,
    /// Les statistiques des exports des réseaux (SV-440) : ce que les
    /// spectateurs ont fait du post, et non ce qu'on y a mis.
    WatchTime,
    Retention,
    Chose,
    Completion,
    Rewatch,
    Followers,
    Source,
    /// Le pourcentage vu rapporté à celui des posts du compte de durée
    /// comparable, et la part restée après l'accroche rapportée à
    /// l'ordinaire du compte (SV-460).
    RelativeRetention,
    Held,
}

impl Factor {
    /// Le nom du facteur, tel que l'écran et le rapport le disent.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Weekday => "Jour de publication",
            Self::Hour => "Heure de publication",
            Self::Slot => "Créneau",
            Self::Duration => "Durée",
            Self::Cuts => "Cadence des coupes",
            Self::Subtitles => "Sous-titres",
            Self::Music => "Musique",
            Self::Media => "Média",
            Self::Length => "Longueur du texte",
            Self::HashtagCount => "Nombre de hashtags",
            Self::Hashtag => "Hashtag",
            Self::Word => "Mot du texte",
            Self::Series => "Série",
            Self::OpeningText => "Texte avant 3 s",
            Self::OpeningVoice => "Parole avant 3 s",
            Self::OpeningCut => "Coupe avant 3 s",
            Self::Hook => "Accroche",
            Self::Format => "Format",
            Self::Tone => "Ton",
            Self::Cta => "Appel à l'action",
            Self::Structure => "Structure",
            Self::Topic => "Sujet",
            Self::WatchTime => "Durée moyenne vue",
            Self::Retention => "Pourcentage moyen vu",
            Self::Chose => "A choisi de regarder",
            Self::Completion => "Vue en entier",
            Self::Rewatch => "Revisionnages",
            Self::Followers => "Nouveaux abonnés",
            Self::Source => "Source principale",
            Self::RelativeRetention => "Pourcentage vu, à durée égale",
            Self::Held => "Restés après l'accroche",
        }
    }

    /// Vrai pour ce que les spectateurs ont fait du post (SV-440) : un
    /// constat le dit, mais on ne peut le « refaire » ; aucune suggestion
    /// n'en sort.
    pub(crate) const fn outcome(self) -> bool {
        matches!(
            self,
            Self::WatchTime
                | Self::Retention
                | Self::Chose
                | Self::Completion
                | Self::Rewatch
                | Self::Followers
                | Self::Source
                | Self::RelativeRetention
                | Self::Held
        )
    }

    /// Vrai si un post porte plusieurs niveaux du facteur à la fois : on
    /// compare alors les posts qui ont le niveau à ceux qui ne l'ont pas,
    /// et non à ceux d'un autre niveau.
    pub(crate) const fn many(self) -> bool {
        matches!(self, Self::Hashtag | Self::Word)
    }
}

/// Un facteur et son niveau sur un post : `(Hour, "18–21 h")`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct Trait {
    pub factor: Factor,
    pub level: String,
}

/// Un post tel que le moteur le compare.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Sample {
    pub key: String,
    pub account: String,
    pub network: String,
    pub niche: Option<String>,
    pub at: i64,
    /// Les vues au dernier relevé.
    pub views: f64,
    /// Les relevés de ses vues (SV-435), dans l'ordre.
    pub readings: Vec<Reading>,
    /// Ses vues à J+7 (SV-457), posées par le moteur ; rien pour un post
    /// trop récent.
    pub week: Option<f64>,
    pub maturity: Maturity,
    /// Ses vues à J+7 prévues (SV-459), d'une heure à sept jours.
    pub forecast: Option<Forecast>,
    /// L'engagement, en pourcentage des vues.
    pub engagement: f64,
    /// Les vues à J+7 rapportées à la médiane glissante du compte ; rien
    /// tant que le compte n'a pas assez de posts avant celui-ci, ni pour un
    /// post trop récent.
    pub relative: Option<f64>,
    /// Comment il a été regardé, en nombres (SV-460) : ce que les
    /// exports en disent, et ce que le moteur en tire.
    pub seen: Seen,
    /// Sa courbe de rétention seconde par seconde et les gestes de son
    /// montage, quand une courbe a été importée (SV-464).
    pub trace: Option<Trace>,
    pub traits: Vec<Trait>,
}

impl Sample {
    /// Le niveau de `factor`, s'il n'en porte qu'un.
    pub(crate) fn level(&self, factor: Factor) -> Option<&str> {
        self.traits
            .iter()
            .find(|found| found.factor == factor)
            .map(|found| found.level.as_str())
    }

    /// Vrai s'il porte `factor` au niveau `level`.
    pub(crate) fn has(&self, factor: Factor, level: &str) -> bool {
        self.traits
            .iter()
            .any(|found| found.factor == factor && found.level == level)
    }

    /// Vrai s'il porte un niveau de `factor`.
    pub(crate) fn knows(&self, factor: Factor) -> bool {
        self.traits.iter().any(|found| found.factor == factor)
    }
}
