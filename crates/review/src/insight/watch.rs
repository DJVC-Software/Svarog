//! Ce que Buffer ne donne pas d'un post (SV-440) : combien de temps on
//! l'a regardé, jusqu'où, qui a choisi de le regarder, qui l'a revu, qui
//! s'est abonné, et d'où venaient les vues. Seuls les exports des réseaux
//! le disent (`export.rs`) ; un post l'apprend quand une ligne d'export
//! lui est reliée, et le garde dans l'archive.

use serde::{Deserialize, Serialize};

use super::engine::{Factor, Measure, Seen};

/// Les statistiques détaillées d'un post ; chaque champ est vide quand
/// l'export ne le donnait pas.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Watch {
    /// La durée moyenne vue, en secondes.
    pub seconds: Option<f64>,
    /// Le pourcentage moyen vu ; une boucle propre dépasse 100.
    pub percent: Option<f64>,
    /// La part, en pourcentage, de ceux à qui le post a été montré et qui
    /// ont choisi de le regarder (`YouTube` Shorts).
    pub chose: Option<f64>,
    /// La part, en pourcentage, des vues passées dans les trois premières
    /// secondes (le taux de saut d'Instagram).
    pub skip: Option<f64>,
    /// La part, en pourcentage, encore là à trois secondes.
    pub hold: Option<f64>,
    /// La part, en pourcentage, des vues allées jusqu'au bout.
    pub completion: Option<f64>,
    /// Les vues par spectateur : au-dessus de 1, on l'a revu.
    pub rewatch: Option<f64>,
    /// Les abonnés gagnés par ce post.
    pub followers: Option<f64>,
    /// Les sources de trafic et leur part des vues, en pourcentage.
    pub sources: Vec<(String, f64)>,
}

/// Un signal que les exports peuvent donner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Signal {
    Seconds,
    Percent,
    Chose,
    Skip,
    Hold,
    Completion,
    Rewatch,
    Followers,
    Sources,
}

impl Signal {
    pub(crate) const ALL: [Self; 9] = [
        Self::Seconds,
        Self::Percent,
        Self::Chose,
        Self::Skip,
        Self::Hold,
        Self::Completion,
        Self::Rewatch,
        Self::Followers,
        Self::Sources,
    ];

    /// Le nom du signal, tel que l'écran le dit.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Seconds => "Durée moyenne vue",
            Self::Percent => "Pourcentage moyen vu",
            Self::Chose => "A choisi de regarder",
            Self::Skip => "Taux de saut",
            Self::Hold => "Rétention à 3 s",
            Self::Completion => "Vue en entier",
            Self::Rewatch => "Vues par spectateur",
            Self::Followers => "Nouveaux abonnés",
            Self::Sources => "Sources de trafic",
        }
    }
}

/// Les signaux que l'export d'un réseau, tel que `export/columns.rs` le
/// connaît, peut donner ; rien pour un réseau dont Svarog ne lit pas
/// d'export.
pub(crate) const fn offered(network: &str) -> &'static [Signal] {
    match network.as_bytes() {
        b"youtube" => &[
            Signal::Seconds,
            Signal::Percent,
            Signal::Chose,
            Signal::Rewatch,
            Signal::Followers,
        ],
        b"tiktok" => &[
            Signal::Seconds,
            Signal::Completion,
            Signal::Followers,
            Signal::Sources,
        ],
        b"instagram" => &[Signal::Seconds, Signal::Skip, Signal::Followers],
        _ => &[],
    }
}

/// La mesure de la part restée après l'accroche que l'export d'un réseau
/// donne (SV-460) ; rien pour un réseau qui n'en donne pas. La rétention à
/// 3 s de `TikTok` n'est pas dans ses exports connus : elle se lit si une
/// colonne la nomme, sans que l'écran la promette.
pub(crate) const fn hook_measure(network: &str) -> Option<Measure> {
    match network.as_bytes() {
        b"youtube" => Some(Measure::Chose),
        b"instagram" => Some(Measure::Skip),
        _ => None,
    }
}

impl Watch {
    /// Vrai si l'export n'a rien donné.
    pub(crate) fn is_empty(&self) -> bool {
        Signal::ALL.iter().all(|signal| !self.has(*signal))
    }

    /// Vrai si le signal est connu.
    pub(crate) fn has(&self, signal: Signal) -> bool {
        match signal {
            Signal::Seconds => self.seconds.is_some(),
            Signal::Percent => self.percent.is_some(),
            Signal::Chose => self.chose.is_some(),
            Signal::Skip => self.skip.is_some(),
            Signal::Hold => self.hold.is_some(),
            Signal::Completion => self.completion.is_some(),
            Signal::Rewatch => self.rewatch.is_some(),
            Signal::Followers => self.followers.is_some(),
            Signal::Sources => !self.sources.is_empty(),
        }
    }

    /// Ajoute ce que `newer` sait : un export plus récent remplace ce
    /// qu'il redonne et laisse le reste, un export de `TikTok` n'efface pas
    /// ce qu'un autre fichier a dit.
    pub(crate) fn merge(&mut self, newer: Self) {
        let keep = |old: &mut Option<f64>, new: Option<f64>| {
            if new.is_some() {
                *old = new;
            }
        };
        keep(&mut self.seconds, newer.seconds);
        keep(&mut self.percent, newer.percent);
        keep(&mut self.chose, newer.chose);
        keep(&mut self.skip, newer.skip);
        keep(&mut self.hold, newer.hold);
        keep(&mut self.completion, newer.completion);
        keep(&mut self.rewatch, newer.rewatch);
        keep(&mut self.followers, newer.followers);
        if !newer.sources.is_empty() {
            self.sources = newer.sources;
        }
    }

    /// La source qui a apporté le plus de vues.
    pub(crate) fn main_source(&self) -> Option<&str> {
        self.sources
            .iter()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(name, _)| name.as_str())
    }
}

impl Watch {
    /// Ce que le moteur lit du post en nombres (SV-460), `length` la durée
    /// de sa vidéo quand il vient de Svarog. Sans elle, la durée se déduit
    /// de la durée moyenne vue et du % moyen vu ; sans % moyen vu, il se
    /// déduit de la durée moyenne vue et de la durée de la vidéo.
    pub(crate) fn seen(&self, length: Option<f64>) -> Seen {
        let positive = |value: Option<f64>| value.filter(|value| *value > 0.0);
        let (seconds, percent) = (positive(self.seconds), positive(self.percent));
        let length = positive(length).or_else(|| Some(seconds? * 100.0 / percent?));
        let percent = percent.or_else(|| Some(seconds? * 100.0 / length?));
        let hook = self
            .chose
            .map(|share| (Measure::Chose, share))
            .or_else(|| self.skip.map(|skip| (Measure::Skip, 100.0 - skip)))
            .or_else(|| self.hold.map(|share| (Measure::Hold, share)));
        Seen {
            percent,
            length,
            hook,
            ..Seen::default()
        }
    }

    /// Les niveaux que le moteur compare (SV-436), comme les autres
    /// facteurs ; `views` rapporte les abonnés gagnés aux vues du post.
    pub(crate) fn traits(&self, views: f64, put: &mut impl FnMut(Factor, String)) {
        let mut level = |factor, level: Option<&str>| {
            if let Some(level) = level {
                put(factor, level.to_owned());
            }
        };
        level(Factor::WatchTime, self.seconds.map(seconds));
        level(Factor::Retention, self.percent.map(percent));
        level(Factor::Chose, self.chose.map(chose));
        level(Factor::Completion, self.completion.map(completion));
        level(Factor::Rewatch, self.rewatch.map(rewatch));
        let per_thousand = |gained: f64| (views > 0.0).then(|| gained / views * 1_000.0);
        level(
            Factor::Followers,
            self.followers.and_then(per_thousand).map(followers),
        );
        level(Factor::Source, self.main_source());
    }
}

fn seconds(value: f64) -> &'static str {
    match value {
        v if v < 5.0 => "moins de 5 s",
        v if v < 10.0 => "5 à 10 s",
        v if v < 20.0 => "10 à 20 s",
        v if v < 40.0 => "20 à 40 s",
        _ => "40 s et plus",
    }
}

fn percent(value: f64) -> &'static str {
    match value {
        v if v < 30.0 => "moins de 30 %",
        v if v < 50.0 => "30 à 50 %",
        v if v < 80.0 => "50 à 80 %",
        v if v < 100.0 => "80 à 100 %",
        _ => "100 % et plus (boucle)",
    }
}

fn chose(value: f64) -> &'static str {
    match value {
        v if v < 60.0 => "moins de 60 %",
        v if v < 75.0 => "60 à 75 %",
        v if v < 90.0 => "75 à 90 %",
        _ => "90 % et plus",
    }
}

fn completion(value: f64) -> &'static str {
    match value {
        v if v < 10.0 => "moins de 10 %",
        v if v < 25.0 => "10 à 25 %",
        v if v < 50.0 => "25 à 50 %",
        _ => "50 % et plus",
    }
}

fn rewatch(value: f64) -> &'static str {
    match value {
        v if v < 1.1 => "moins de 1,1 vue par spectateur",
        v if v < 1.5 => "1,1 à 1,5 vue par spectateur",
        _ => "1,5 vue par spectateur et plus",
    }
}

fn followers(per_thousand: f64) -> &'static str {
    match per_thousand {
        v if v <= 0.0 => "aucun",
        v if v < 1.0 => "moins de 1 pour 1 000 vues",
        v if v < 5.0 => "1 à 5 pour 1 000 vues",
        _ => "5 et plus pour 1 000 vues",
    }
}
