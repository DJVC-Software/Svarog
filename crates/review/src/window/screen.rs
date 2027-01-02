//! La disposition de l'écran de montage (SV-349, SV-357) : la barre du
//! projet en haut ; sur une scène montrée et une fenêtre assez large, les
//! médias à gauche, l'inspecteur à droite, le moniteur au centre et la
//! timeline en bas. Plus étroite que [`WIDE`], la fenêtre ne garde que la
//! barre et la timeline : elle n'aurait plus la place de ses clips, et
//! aucune image n'y est demandée. Le panneau d'export flotte au-dessus, sur
//! l'un comme sur l'autre (SV-352). La rangée des sous-titres est sous les
//! pistes sur l'un comme sur l'autre ; une réplique ne se corrige que sur
//! l'écran large, où est l'inspecteur (SV-354).

use std::path::PathBuf;

use egui::{CentralPanel, Panel, Ui};
use svarog_timeline::{MixThresholds, TextPreset, Timecode};

use super::captions::Captioner;
use super::checks::Checks;
use super::export::Exporter;
use super::extensions::Lab;
use super::grip::Hand;
use super::inspector::Sheets;
use super::monitor::{Screen, Tape};
use super::timeline::{self, Sight, View};
use super::{Window, bar, help, keys, panes, style};
use crate::album::Album;
use crate::domain::{Desk, Edit, Export, Hush, Order, Phase, Reading, Shelf, Subtitles, TrackId};
use crate::extension::Offers;
use crate::insight::curves::Overlay;
use crate::shelf::Shelves;
use crate::split::Pane;

/// La largeur, en points, à partir de laquelle l'écran montre les médias,
/// l'inspecteur et le moniteur autour de la timeline.
const WIDE: f32 = 1_100.0;

/// Ce qu'une image demande au modèle.
pub(super) enum Ask {
    /// L'opération d'un geste, d'un bouton de l'historique, ou d'un calque
    /// changé dans l'inspecteur.
    Write(Edit),
    /// La relecture du projet.
    Reread,
    /// La description d'un média que le propriétaire vient de choisir.
    Describe(String),
    /// Les silences de la voix d'un clip, pour « Couper les silences »
    /// (SV-429).
    Hush(Hush),
    /// La lecture des sous-titres de la langue que le propriétaire vient
    /// de valider (SV-354).
    Caption(String),
    /// `Titre` : un calque à la tête de lecture, que la fenêtre compose
    /// avec sa police (SV-351).
    Title,
    /// Le panneau d'export ouvert, ou refermé (SV-352).
    Exporter,
    /// L'export que le panneau lance.
    Launch(Order),
    /// L'arrêt de l'export en cours.
    Halt,
    /// Le bouton du moniteur : la lecture lancée depuis la tête de
    /// lecture, ou arrêtée (SV-384).
    Play,
    /// Le bouton Boucle du moniteur, ou l'entrée du menu Montage : la
    /// boucle entre l'entrée et la sortie mise, ou ôtée (SV-481).
    Loop,
    /// Un bouton du transport du moniteur : la tête de lecture menée à cet
    /// instant (SV-410).
    Seek(Timecode),
    /// `Importer…` du panneau des médias : le sélecteur ouvert (SV-387).
    Import,
    /// Un fichier de la bibliothèque, de sa catégorie, à faire entrer au
    /// projet puis à poser à la tête de lecture (SV-390), ou sur la piste
    /// et à l'instant où il a été lâché (SV-393).
    Shelve(PathBuf, Shelf, Option<(TrackId, Timecode)>),
    /// Un dossier de la bibliothèque à montrer.
    Reveal(PathBuf),
    /// Un texte du modèle choisi au panneau « Texte » (SV-426), à la tête
    /// de lecture ou à l'instant où sa vignette a été lâchée.
    Letter(TextPreset, Option<Timecode>),
    /// « Enregistrer l'image… » : le sélecteur ouvert, puis l'image de la
    /// tête de lecture écrite au fichier choisi (SV-448).
    SaveStill,
    /// « Copier les chapitres » : la liste dans le presse-papiers.
    CopyChapters,
    /// « Contrôler » : le mix sous ces seuils (SV-450), les conseils (SV-439).
    Check(MixThresholds, Option<crate::domain::Aim>),
    /// Le clic d'une alerte : la tête de lecture ici, ces clips choisis.
    Spot(Timecode, Vec<crate::domain::ItemId>),
    /// Un texte du fil Générer posé comme titre à la tête de lecture
    /// (SV-473).
    Words(String),
    /// Un préréglage écrit par un fournisseur, posé sur les titres choisis
    /// (SV-473).
    Restyle(Box<crate::domain::Styling>),
}

/// Ce qu'une image de l'écran lit et tient de la fenêtre.
pub(super) struct Parts<'a> {
    pub(super) title: &'a str,
    pub(super) phase: &'a Phase,
    pub(super) sight: &'a mut Sight,
    pub(super) hand: &'a mut Hand,
    pub(super) chosen: Option<&'a str>,
    pub(super) screen: &'a mut Screen,
    /// Les champs de l'inspecteur.
    pub(super) sheets: &'a mut Sheets,
    /// La langue tapée sous les pistes.
    pub(super) captioner: &'a mut Captioner,
    /// Les images et les pics de la timeline (SV-395).
    pub(super) album: &'a Album,
    /// Le panneau d'export, les préréglages que le serveur publie, et
    /// l'export lancé.
    pub(super) exporter: &'a mut Exporter,
    pub(super) presets: &'a [String],
    pub(super) export: &'a Export,
    /// Ce que la lecture donne au moniteur (SV-366).
    pub(super) tape: Tape<'a>,
    /// La bibliothèque, si le binaire en a donné une (SV-390).
    pub(super) shelves: Option<&'a mut Shelves>,
    /// Les extensions du projet, si le binaire en a lancé (SV-408).
    pub(super) extensions: Option<&'a mut Lab>,
    /// Les effets que ces extensions offrent aux clips (SV-510).
    pub(super) offers: &'a Offers,
    /// Vrai si l'onglet « Texte » est ouvert (SV-426).
    pub(super) lettered: &'a mut bool,
    /// Vrai si l'onglet « Transitions » est ouvert (SV-444).
    pub(super) shaped: &'a mut bool,
    /// L'onglet « Contrôle » et ses seuils (SV-450).
    pub(super) checks: &'a mut Checks,
    /// L'onglet « Générer », si les fournisseurs sont prêtés (SV-472).
    pub(super) forge: Option<&'a mut crate::forge::Forge>,
    /// Les courbes de rétention du projet (SV-464).
    pub(super) curves: &'a [Overlay],
    /// Le bloc ouvert dans la timeline (SV-526).
    pub(super) inside: &'a super::inside::Inside,
}

impl Window {
    /// Ce que l'écran lit et tient de la fenêtre, pour une image.
    pub(super) fn parts(&mut self) -> Parts<'_> {
        Parts {
            title: self.review.title(),
            phase: self.review.phase(),
            sight: &mut self.sight,
            hand: &mut self.hand,
            chosen: self.chosen.as_deref(),
            screen: &mut self.screen,
            sheets: &mut self.sheets,
            captioner: &mut self.captioner,
            exporter: &mut self.exporter,
            presets: self.review.presets(),
            export: self.review.export(),
            tape: Tape {
                still: self.deck.still(),
                reading: self.review.playback().reading(),
                trouble: self.deck.trouble(),
                shuttle: self.deck.shuttle(),
                looping: self.deck.looping,
                waiting: self.deck.waiting(),
            },
            shelves: self.shelves.as_mut(),
            extensions: self.extensions.as_mut(),
            offers: &self.offers,
            album: &self.album,
            lettered: &mut self.letters.open,
            shaped: &mut self.shapes.open,
            checks: &mut self.checks,
            forge: self.forge.as_mut(),
            curves: &self.retention.shown,
            inside: &self.inside,
        }
    }
}

/// L'écran, et ce que l'image demande ; vrai en second si le moniteur est
/// montré, et qu'une image de la tête de lecture peut donc être visée.
pub(super) fn show(ui: &mut Ui, mut parts: Parts<'_>) -> (Option<Ask>, bool) {
    let phase = parts.phase;
    let bar = Panel::top("barre")
        .frame(style::bar())
        .show(ui, |ui| {
            bar::show(ui, parts.title, phase, parts.hand.holding())
        })
        .inner;
    let Phase::Attached(desk) = phase else {
        CentralPanel::default().show(ui, |_| {});
        return (bar, false);
    };
    parts.exporter.master.read(desk.scene().facts().master);
    parts.exporter.sound.read(desk.scene().lanes());
    let lent = (parts.screen.shown(), parts.screen.fonts());
    let frame = desk.scene().facts().resolution;
    parts.exporter.cover.read(parts.sight.playhead, frame, lent);
    let exported = parts.exporter.show(ui.ctx(), parts.presets, parts.export);
    help::show(ui.ctx());
    let bar = bar.or(exported);
    keys::steer(
        ui,
        parts.inside.scene().unwrap_or(desk.scene()),
        parts.sight,
    );
    parts.hand.settle(desk.busy());
    parts.hand.recue(desk.subtitles());
    let away = panes::Away::read(ui.ctx());
    if ui.available_width() < away.wide_from(WIDE) {
        let edit = narrow(ui, desk, &mut parts, &away);
        return (edit.or(bar), !away.home(Pane::Monitor));
    }
    let asked = panes::wide(ui, desk, &mut parts, &away);
    (asked.or(bar), true)
}

/// L'écran étroit : la timeline seule, si elle n'a pas sa fenêtre ; et la
/// fenêtre des panneaux partis, qui ont la place d'être eux-mêmes.
fn narrow(ui: &mut Ui, desk: &Desk, parts: &mut Parts<'_>, away: &panes::Away) -> Option<Ask> {
    let edit = CentralPanel::default()
        .show(ui, |ui| {
            if !away.home(Pane::Timeline) {
                return None;
            }
            away.header(ui, Pane::Timeline);
            timeline::show(ui, view(desk, parts))
        })
        .inner;
    edit.or(panes::windows(ui, desk, parts, away))
}

/// Ce que la vue de la timeline lit de `desk` et tient de `parts`.
pub(super) fn view<'a>(desk: &'a Desk, parts: &'a mut Parts<'_>) -> View<'a> {
    let listening = listening(parts);
    View {
        scene: parts.inside.scene().unwrap_or(desk.scene()),
        subtitles: desk.subtitles(),
        hushed: desk.hushed(),
        free: !desk.busy() && !parts.hand.holding(),
        sight: parts.sight,
        hand: parts.hand,
        captioner: parts.captioner,
        album: parts.album,
        listening,
        fill: false,
        curves: parts.curves,
        inside: parts.inside,
    }
}

/// La tête de lecture pendant une lecture, que les vumètres lisent
/// (SV-413) ; `None` à l'arrêt.
pub(super) fn listening(parts: &Parts<'_>) -> Option<Timecode> {
    let rolling = matches!(parts.tape.reading, Reading::Rolling { .. });
    rolling.then_some(parts.sight.playhead)
}

/// La réplique que la main a choisie, et les sous-titres lus de `desk` qui
/// la portent ; `None` si ceux-ci sont d'une autre langue.
pub(super) fn cue<'a>(desk: &'a Desk, hand: &Hand) -> Option<(&'a Subtitles, usize)> {
    let (language, index) = hand.cue()?;
    let subtitles = desk
        .subtitles()
        .filter(|read| read.language() == language)?;
    Some((subtitles, index))
}
