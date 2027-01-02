//! Le lecteur de la fenêtre (SV-366) : Espace demande la lecture du
//! montage depuis la tête de lecture, ou l'arrête ; les morceaux que le
//! serveur a rendus se lisent par le [`Player`] que le binaire donne
//! (`feed.rs`), et la tête de lecture avance avec lui (`roll.rs`).
//!
//! **Les morceaux deviennent prêts pendant la lecture** (SV-454) : chaque
//! réponse du suivi passe au lecteur ce qui est prêt. Un montage changé
//! pendant la lecture — un autre jeu de fichiers — relance le lecteur là
//! où la lecture en est, la dernière image gardée au moniteur.
//!
//! **Le son se mixe dans la fenêtre** (SV-469) : la scène montrée passe
//! au lecteur à chaque image, et un geste relu du serveur s'entend sans
//! que rien ne s'arrête ni ne se rende.
//!
//! **Le sens, la vitesse et la boucle sont à la fenêtre** (SV-481,
//! `drive.rs`) : J, K, L et Ctrl+L les mènent, et chaque lancement les
//! donne au lecteur ([`Course`]). Les changer pendant la lecture la
//! relance là où elle en est. La boucle va de l'entrée à la sortie quand
//! les deux sont posées ; une lecture partie hors d'elles part de son
//! bord d'entrée.
//!
//! **La timeline reste à la main** : une tête de lecture déplacée pendant
//! la lecture, au clic, à la règle ou au clavier, l'arrête là où on l'a
//! posée. Rien de ce que la lecture fait ne bloque le fil de la fenêtre :
//! le lecteur décode sur ses fils, et l'image tirée d'une file ne
//! s'attend pas.

use std::sync::Arc;
use std::time::Duration;

use egui::Context;
use svarog_timeline::{FrameRate, Timecode};

use super::points::Points;
use super::timeline::Sight;
use super::{Window, keys};
use crate::domain::{Phase, Reading, Reel, Review, Scene, Shot, Shuttle};

pub use self::feed::{Course, Feed, Player, Ranked, Tape};
use self::roll::Roll;

mod drive;
mod feed;
mod roll;

/// Le lecteur de la fenêtre, et la lecture en cours.
#[derive(Debug)]
pub(super) struct Deck {
    player: Arc<dyn Player>,
    roll: Option<Roll>,
    /// Le rang de la dernière image montrée : le moniteur ne recharge sa
    /// texture qu'à son changement.
    rank: u64,
    /// Ce que le dernier lancement du lecteur laisse à dire.
    trouble: Option<&'static str>,
    /// Le sens et la vitesse de la lecture demandée.
    shuttle: Shuttle,
    /// La boucle entre l'entrée et la sortie est mise.
    pub(super) looping: bool,
}

impl Deck {
    /// Le lecteur `player`, rien ne se lit.
    pub(super) const fn new(player: Arc<dyn Player>) -> Self {
        Self {
            player,
            roll: None,
            rank: 0,
            trouble: None,
            shuttle: Shuttle::FORWARD,
            looping: false,
        }
    }

    /// Comment lire à la cadence `rate`, la boucle prise entre `points`
    /// si elle est mise et qu'ils sont posés.
    fn course(&self, rate: FrameRate, points: Points) -> Course {
        Course {
            rate,
            shuttle: self.shuttle,
            span: points.span().filter(|_| self.looping),
        }
    }

    /// L'instant du morceau en rendu que la lecture attend, s'il y en a un.
    pub(super) fn waiting(&self) -> Option<Timecode> {
        self.roll.as_ref()?.waiting
    }

    /// Le sens et la vitesse de la lecture qui défile.
    pub(super) fn shuttle(&self) -> Option<Shuttle> {
        self.roll.as_ref().map(|roll| roll.course.shuttle)
    }

    /// L'image que la lecture montre, et son rang.
    pub(super) fn still(&self) -> Option<(&Shot, u64)> {
        let shot = self.roll.as_ref()?.shown.as_ref()?;
        Some((shot, self.rank))
    }

    /// Ce que le dernier lancement du lecteur laisse à dire.
    pub(super) const fn trouble(&self) -> Option<&'static str> {
        self.trouble
    }

    /// La lecture menée à l'instant `now` : lancée si le modèle a ses
    /// morceaux, relancée si le montage ou la façon de lire a changé,
    /// arrêtée s'il ne lit plus, et la tête de lecture de `sight` avancée ;
    /// arrêtée au bout du chemin.
    pub(super) fn run(
        &mut self,
        review: &mut Review,
        sight: &mut Sight,
        (now, inside): (Duration, Option<&Scene>),
    ) {
        let (Reading::Rolling { reel, from }, Some(rate)) =
            (review.playback().reading(), rate_of(review))
        else {
            self.roll = None;
            return;
        };
        let (reel, from) = (reel.clone(), *from);
        let course = self.course(rate, sight.points);
        if let Some(at) = self.due((&reel, from), course)
            && !self.launch((&reel, at), course, now)
        {
            review.stop();
            return;
        }
        let Some(roll) = &mut self.roll else {
            return;
        };
        // Bloc ouvert, c'est son contenu qui se lit et s'entend (SV-551).
        if let Phase::Attached(desk) = review.phase() {
            roll.mix(inside.unwrap_or(desk.scene()));
        }
        if roll.advance(now, &mut self.rank) {
            sight.playhead = roll.steered;
        } else {
            sight.playhead = roll.finish();
            self.roll = None;
            review.stop();
        }
    }

    /// L'instant d'où lancer le lecteur sur `reel`, comme `course` le
    /// dit : `from` sans lecture, là où elle en est si le montage ou la
    /// façon de lire a changé ; `None` s'il suit, `reel` lui étant passé.
    fn due(&mut self, (reel, from): (&Reel, Timecode), course: Course) -> Option<Timecode> {
        match &mut self.roll {
            None => Some(from),
            Some(roll) if !roll.reel.same_take(reel) || roll.course != course => Some(roll.steered),
            Some(roll) => {
                if roll.reel != *reel {
                    roll.ready(reel);
                }
                None
            }
        }
    }

    /// Le lecteur lancé sur `reel` depuis `at` — son bord d'entrée, s'il
    /// est hors de la boucle —, comme `course` le dit, l'image montrée
    /// gardée d'une lecture qu'il remplace ; faux s'il ne part pas.
    fn launch(&mut self, (reel, at): (&Reel, Timecode), course: Course, now: Duration) -> bool {
        let entry = course.frames(reel, at).map(|route| route.from());
        let Some(from) = entry.and_then(|frame| Timecode::from_frames(frame, course.rate).ok())
        else {
            self.roll = None;
            return false;
        };
        // Ce qui a manqué n'a pas de journal où s'écrire : la fenêtre le
        // dit au moniteur, et nomme ce qu'il faut installer quand c'est
        // un programme absent, le cas ordinaire.
        let feed = match self.player.play(reel, from, course) {
            Ok(feed) => feed,
            Err(error) => {
                self.trouble = Some(trouble_of(&error));
                self.roll = None;
                return false;
            }
        };
        let shown = self.roll.take().and_then(|roll| roll.shown);
        self.roll = Roll::new(feed, (reel, from), course, now).map(|mut roll| {
            roll.shown = shown;
            roll
        });
        self.trouble = None;
        self.roll.is_some()
    }

    /// La tête de lecture `playhead` après l'image : déplacée par la main,
    /// pendant la lecture ou pendant le rendu qui la précède, elle arrête
    /// la lecture là où elle est.
    pub(super) fn settle(&mut self, review: &mut Review, playhead: Timecode) {
        let preparing = matches!(review.playback().reading(), Reading::Preparing(_));
        let moved = self.roll.as_ref().map_or_else(
            || preparing && review.playback().from() != playhead,
            |roll| roll.steered != playhead,
        );
        if moved {
            self.roll = None;
            review.stop();
        }
    }
}

/// La cadence de la scène montrée ; `None` sans scène.
fn rate_of(review: &Review) -> Option<FrameRate> {
    match review.phase() {
        Phase::Attached(desk) => Some(desk.scene().frame_rate()),
        _ => None,
    }
}

impl Window {
    /// Espace, J, K, L et Ctrl+L (`keys.rs`, `drive.rs`), puis la lecture
    /// menée à l'instant `now`. Une lecture qui avance redemande une image
    /// aussitôt : la suivante est déjà due.
    pub(super) fn roll(&mut self, ctx: &Context, now: Duration) {
        if let Some(drive) = keys::drive(ctx)
            && let Some(call) = self.drive(drive)
        {
            self.link.send(call);
        }
        let inside = self.inside.scene();
        self.deck
            .run(&mut self.review, &mut self.sight, (now, inside));
        if matches!(self.review.playback().reading(), Reading::Rolling { .. }) {
            ctx.request_repaint();
        }
    }
}

/// Ce que le moniteur dit d'une lecture qui n'a pas pu partir (SV-375).
fn trouble_of(error: &std::io::Error) -> &'static str {
    if error.kind() == std::io::ErrorKind::NotFound {
        "lecture impossible : ffmpeg ou ffplay manque (paquet ffmpeg)"
    } else {
        "lecture impossible"
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Error, ErrorKind};

    use super::trouble_of;

    #[test]
    fn a_missing_program_is_named_on_the_monitor() {
        assert!(trouble_of(&Error::from(ErrorKind::NotFound)).contains("ffplay"));
        assert_eq!(trouble_of(&Error::other("tube")), "lecture impossible");
    }
}
