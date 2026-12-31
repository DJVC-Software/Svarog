//! Le contrôle du mix (SV-450) : les alertes que le serveur trouve
//! (`timeline_inspect` avec `checks`), sous les seuils que le panneau
//! « Contrôle » règle.
//!
//! **Une demande du bureau, comme les silences** : le serveur rend le son
//! du montage s'il ne l'est pas, puis le mesure, une ou deux secondes ;
//! rien d'autre ne part pendant ce temps.
//!
//! **Les alertes restent après une écriture** : la pastille d'Exporter
//! les compte encore, et le panneau dit qu'elles datent d'une scène
//! d'avant ([`Checked::stale`]). Les effacer à chaque geste ferait
//! disparaître le constat au premier clic, sans qu'il soit corrigé.

use svarog_timeline::{MixThresholds, TimeRange, Timecode};

use super::advice::{Aim, Tip};
use super::desk::Flight;
use super::outlook::Forecast;
use super::{Call, Desk, ItemId, Phase, Review, TrackId};

/// Ce qu'une alerte reproche, tel que le serveur le code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Concern {
    /// Deux voix en même temps.
    VoiceOverlap,
    /// Un blanc trop long dans le dialogue.
    DialogueGap,
    /// La musique ne baisse pas assez sous la voix, de tant de dB.
    MusicNotDucked(i32),
    /// Un bruitage loin de son marqueur, de tant (début moins marqueur).
    EffectOffMarker(Timecode),
    /// La sonie intégrée du mix, en dixièmes de LUFS.
    Loudness(i32),
    /// La crête vraie du passage, en dixièmes de dBTP.
    TruePeak(i32),
}

/// Une alerte : ce qu'elle reproche, le passage, ce qu'elle nomme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flag {
    /// Ce qu'elle reproche.
    pub concern: Concern,
    /// Le passage en cause.
    pub span: TimeRange,
    /// Les pistes en cause.
    pub tracks: Vec<TrackId>,
    /// Les clips en cause.
    pub clips: Vec<ItemId>,
}

/// Ce que le contrôle a rendu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    /// Les alertes, par début ; au plus ce que la réponse porte.
    pub flags: Vec<Flag>,
    /// Combien il y en a en tout.
    pub count: usize,
    /// La sonie intégrée mesurée, en dixièmes de LUFS ; `None` sur une
    /// timeline vide.
    pub integrated: Option<i32>,
    /// La crête vraie mesurée, en dixièmes de dBTP ; `None` sans son.
    pub true_peak: Option<i32>,
    /// Le réseau des conseils, `None` sans réseau visé (SV-439).
    pub network: Option<String>,
    /// Les conseils avant de publier pour ce réseau.
    pub tips: Vec<Tip>,
    /// La prévision du brouillon pour ce réseau (SV-463).
    pub forecast: Option<Forecast>,
    /// La scène sur laquelle il a été fait (`Desk::generation`).
    pub(super) generation: u64,
}

impl Checked {
    /// Ce que l'adaptateur a lu, sur une scène encore à dater.
    #[must_use]
    pub const fn new(flags: Vec<Flag>, count: usize, levels: (Option<i32>, Option<i32>)) -> Self {
        Self {
            flags,
            count,
            integrated: levels.0,
            true_peak: levels.1,
            network: None,
            tips: Vec::new(),
            forecast: None,
            generation: 0,
        }
    }

    /// Le même contrôle, avec les conseils `tips` pour `network`.
    #[must_use]
    pub fn advised(mut self, network: String, tips: Vec<Tip>) -> Self {
        self.network = Some(network);
        self.tips = tips;
        self
    }

    /// Le même contrôle, avec la prévision `forecast`.
    #[must_use]
    pub fn foreseen(mut self, forecast: Option<Forecast>) -> Self {
        self.forecast = forecast;
        self
    }

    /// Vrai si une autre scène a remplacé celle du contrôle.
    #[must_use]
    pub fn stale(&self, desk: &Desk) -> bool {
        self.generation != desk.generation
    }
}

impl Desk {
    /// Le dernier contrôle du mix, `None` avant le premier.
    #[must_use]
    pub fn checked(&self) -> Option<&Checked> {
        self.aside.checked.as_ref()
    }

    /// `checked`, daté de la scène montrée.
    pub(super) fn keep_checked(&mut self, mut checked: Checked) {
        checked.generation = self.generation;
        self.aside.checked = Some(checked);
    }
}

impl Review {
    /// Fait contrôler le mix sous `thresholds`, et conseiller pour le
    /// réseau d'`aim` s'il y en a un : rend `timeline_inspect` à envoyer,
    /// que la fenêtre tient désormais pour en vol.
    ///
    /// `None` sans scène montrée, ou tant qu'un appel attend sa réponse.
    #[must_use]
    pub fn check(&mut self, thresholds: MixThresholds, aim: Option<Aim>) -> Option<Call> {
        let Phase::Attached(desk) = &mut self.phase else {
            return None;
        };
        let call = desk
            .start(Flight::Checking)
            .then_some(Call::Check(thresholds, aim));
        self.follow.sent(call)
    }
}
