//! Le dessin de la scène : la règle (`ruler.rs`), une rangée par piste
//! (`lanes.rs`), la rangée des sous-titres sous elles (`captions.rs`,
//! SV-354), puis les marqueurs et la tête de lecture (`marks.rs`), chaque
//! élément à l'abscisse que la vue donne à son instant (SV-242).
//!
//! **Libellés et données seulement.** Une piste porte son nom, un clip le
//! nom de son média, un calque son texte, un marqueur son libellé, un
//! repère de la règle son instant ; un fondu, la tête de lecture et la
//! barre des pistes ne portent rien. Chaque élément est aussi un nœud de
//! l'arbre d'accessibilité, à ses bornes non rognées : les épreuves y
//! lisent ce que la vue montre et où, sans carte graphique ni police.
//!
//! **Seul ce que la vue montre est dessiné.** Chaque rangée se lit par
//! `Row::within` sur l'intervalle visible, les marqueurs par
//! `Scene::markers` : une image qui soumettrait les mille clips de
//! `fixtures::large(1_000)` les paierait tous pour en montrer une poignée.
//!
//! **La vue ne prend que la hauteur qui lui reste.** Allouée à la hauteur
//! de toutes ses pistes, elle débordait du panneau, qui coupait les
//! dernières sans recours. La bande des pistes défile donc d'elle-même
//! (`lanes.rs`), la règle et les marqueurs restant en haut, la rangée des
//! sous-titres en bas.
//!
//! **Le temps devient pixel ici, et seulement par `Viewport::x_of`.** Le
//! bord gauche du temps tombe sur un pixel entier, pour qu'un instant rond
//! y tombe exactement ; l'abscisse que `x_of` rend n'est pas arrondie une
//! seconde fois, et une trame à 25 i/s, 1,6 pixel à 40 pixels par seconde,
//! ne se dessine pas à 2. Dans l'autre sens, un pointeur devient un écart
//! en pixels entiers depuis ce bord, puis un instant exact par
//! `Viewport::time_at` : jamais un flottant rendu en temps.
//!
//! **Les poignées** (`grip.rs`). Le geste en cours suit le pointeur avant
//! que la bande ne se dessine, pour que l'aperçu de l'image soit celui de
//! sa position ; un appui que egui vient de décider glissé le commence
//! après, sur ce que la bande a dessiné. Un média porté de la liste suit
//! le pointeur de même, et se dépose ici (SV-350, `grip/carry.rs`). Un
//! clic ou un glissé dans la règle pose la tête de lecture sur la trame la
//! plus proche, sans un appel.

mod bubble;
mod drop;
mod hint;
mod joint;
mod pixels;
mod sight;
#[cfg(test)]
mod tests;

use std::sync::Arc;

pub(super) use self::pixels::{offset, whole_pixels};
pub(super) use self::sight::Sight;

use egui::{FontId, Id, Rangef, Rect, Response, Sense, Ui, WidgetInfo, WidgetType, vec2};
use svarog_timeline::{TimeRange, Timecode};

use super::Ask;
use super::captions::{self, Captioned, Captioner, Row};
use super::grip::Hand;
use super::input;
use super::lanes::{self, Look};
use super::{beats, points, rack, retention, ruler, sweep};
use crate::album::Album;
use crate::domain::{Edit, Hushed, Magnet, Scene, Stage, Subtitles, Viewport};
use crate::insight::curves::Overlay;

/// La colonne des noms de piste, à gauche du temps.
pub(super) const GUTTER: f32 = 208.0;
/// La bande de la règle, en haut.
pub(super) const RULER: f32 = 24.0;
/// La bande des marqueurs, sous la règle.
pub(super) const MARKS: f32 = 20.0;
/// La hauteur d'une piste.
pub(super) const ROW: f32 = 48.0;
/// La plus grande hauteur d'une piste, quand la timeline a l'écran pour
/// elle et que toutes ses pistes y tiennent (SV-467).
pub(super) const TALL: f32 = 160.0;
/// La hauteur de la rangée des sous-titres : son nom, et le champ de sa
/// langue sous lui.
pub(super) const CAPTIONS: f32 = 44.0;
/// Le retrait d'un texte depuis le bord de ce qu'il nomme.
pub(super) const PAD: f32 = 5.0;

/// Où le temps se dessine, pour une image.
pub(super) struct Canvas {
    /// Tout ce que la vue occupe, noms compris.
    pub(super) whole: Rect,
    /// La part où le temps se dessine, à droite des noms : son bord gauche
    /// est celui de la vue.
    pub(super) area: Rect,
    /// La bande des pistes, sous la règle et les marqueurs, noms compris.
    pub(super) lanes: Rect,
    /// La bande de la rangée des sous-titres, en bas.
    pub(super) captions: Rangef,
    /// Les points dont la bande des pistes a défilé depuis la première.
    pub(super) top: f32,
    /// La hauteur d'une piste : [`ROW`], ou plus quand elles tiennent
    /// toutes dans une timeline pleine hauteur.
    pub(super) row: f32,
    pub(super) view: Viewport,
    /// L'intervalle que la vue montre ; `None` sur une largeur nulle.
    pub(super) visible: Option<TimeRange>,
    /// La tête de lecture au début de l'image, qui aimante un dépôt.
    pub(super) playhead: Timecode,
    /// Les cibles de l'aimant dans les musiques, temps ou temps forts
    /// selon Réglages, en temps de piste (SV-432, SV-452).
    pub(super) beats: Arc<[Timecode]>,
}

impl Canvas {
    /// L'abscisse de `at` à l'écran.
    pub(super) fn x(&self, at: Timecode) -> f32 {
        self.area.left() + self.view.x_of(at)
    }

    /// Le rectangle de `span` dans la bande verticale `band`.
    pub(super) fn over(&self, span: TimeRange, band: Rangef) -> Rect {
        Rect::from_x_y_ranges(self.x(span.start())..=self.x(span.end()), band)
    }
}

/// Ce qu'une image de la vue lit et tient de la fenêtre.
pub(super) struct View<'a> {
    pub(super) scene: &'a Scene,
    /// Les derniers sous-titres lus (SV-354).
    pub(super) subtitles: Option<&'a Subtitles>,
    /// Les silences du dernier clip demandé, ses coupes en rouge (SV-429).
    pub(super) hushed: Option<&'a Hushed>,
    /// Vrai si un appel peut partir : aucun en vol, aucun geste tenu.
    pub(super) free: bool,
    pub(super) sight: &'a mut Sight,
    pub(super) hand: &'a mut Hand,
    pub(super) captioner: &'a mut Captioner,
    /// Les images et les pics que les clips montrent (SV-395).
    pub(super) album: &'a Album,
    pub(super) listening: Option<Timecode>,
    /// Vrai quand la timeline tient le centre ou sa fenêtre (SV-467) :
    /// elle prend toute la hauteur, et ses pistes grandissent si elles y
    /// tiennent toutes.
    pub(super) fill: bool,
    /// Les courbes de rétention du projet, au-dessus de la règle (SV-464).
    pub(super) curves: &'a [Overlay],
}

/// Dessine la scène de `view` telle que sa vue la montre, sur toute la
/// largeur et au plus toute la hauteur qu'il reste à `ui`, après ce que la
/// molette y a fait pendant l'image ; et rend l'opération qu'un geste de sa
/// main vient de proposer, ou la lecture que la rangée des sous-titres
/// demande.
pub(super) fn show(ui: &mut Ui, view: View<'_>) -> Option<Ask> {
    let (scene, sight, hand) = (view.scene, view.sight, view.hand);
    retention::band(ui, view.curves, (scene, view.free), sight);
    let canvas = lay_out(ui, scene, (view.album, view.fill), sight);
    let released = hand
        .follow(ui, scene, &canvas)
        .or_else(|| hand.carried(ui, scene, &canvas));
    ui.painter_at(canvas.area)
        .rect_filled(canvas.area, 0.0, ui.visuals().extreme_bg_color);
    ruler::scrub(ui, &canvas, scene, sight);
    if let Some(swept) = sweep::show(ui, &canvas, scene) {
        hand.swept(swept);
    }
    let look = Look {
        scene,
        preview: hand.shown(),
        selected: &hand.chosen(),
        cut: hand.transition(),
        free: view.free,
        album: view.album,
        listening: view.listening,
    };
    let (touch, commanded) = lanes::show(ui, &canvas, &look);
    guides(ui, &canvas, scene, hand);
    let added = rack::add(ui, corner(&canvas), scene, view.free)
        .inspect(|_| sight.added = Some(scene.lanes().len()));
    let row = Row {
        canvas: &canvas,
        subtitles: view.subtitles,
        chosen: hand.cue(),
        free: view.free,
    };
    let asked = captions::show(ui, &row, view.captioner);
    let offer = (view.hushed, view.subtitles);
    hint::overlay(ui, &canvas, scene, (sight.playhead, offer));
    let stage = sight.stage(&canvas.beats);
    let menu = hand.touched(scene, &stage, touch);
    let read = captioned(hand, asked).or_else(|| drop::show(ui, scene, &canvas));
    let edit = released.or(commanded).or(added).or(menu);
    let edit = edit.or_else(|| typed(ui, scene, (hand, sight, &stage), view.free));
    edit.map(Ask::Write).or(read)
}

/// Ce qui accompagne un geste tenu : les guides de l'aimant (SV-432) et
/// la bulle de l'instant (SV-466).
fn guides(ui: &Ui, canvas: &Canvas, scene: &Scene, hand: &Hand) {
    beats::guides(ui, canvas, hand.holding());
    bubble::show(ui, canvas, scene, hand);
}

/// L'écriture qu'une touche demande : celles de la main, puis celles des
/// points d'entrée et de sortie (SV-466), si `free`.
fn typed(
    ui: &Ui,
    scene: &Scene,
    (hand, sight, stage): (&mut Hand, &mut Sight, &Stage),
    free: bool,
) -> Option<Edit> {
    hand.keyed(ui, scene, stage)
        .or_else(|| points::keyed(ui, scene, sight, free))
}

/// Ce que la rangée des sous-titres demande : la réplique qu'un clic y a
/// choisie passe à la main ; la lecture qu'Entrée y demande est rendue.
fn captioned(hand: &mut Hand, asked: Option<Captioned>) -> Option<Ask> {
    match asked? {
        Captioned::Read(language) => Some(Ask::Caption(language)),
        Captioned::Chose(subtitles, index) => {
            hand.choose_cue(*subtitles, index);
            None
        }
    }
}

/// Le coin au-dessus des noms de piste, à gauche de la règle et des
/// marqueurs, où se tient `+ Piste` (SV-364).
fn corner(canvas: &Canvas) -> Rect {
    Rect::from_x_y_ranges(
        canvas.whole.left()..=canvas.area.left(),
        canvas.whole.top()..=canvas.lanes.top(),
    )
}

/// Où le temps se dessine pour cette image, après ce que la molette a fait
/// à `sight`, avec les temps forts que `album` tient ; toute la hauteur
/// qui reste si `fill`.
fn lay_out(ui: &mut Ui, scene: &Scene, (album, fill): (&Album, bool), sight: &mut Sight) -> Canvas {
    let room = ui.available_height().max(RULER + MARKS + CAPTIONS);
    let row = if fill {
        lanes::row(scene.lanes(), room - RULER - MARKS - CAPTIONS)
    } else {
        ROW
    };
    let rows = lanes::height(scene.lanes(), row);
    let natural = (RULER + MARKS + rows + CAPTIONS).min(room);
    let height = if fill { room } else { natural };
    let (whole, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let left = (whole.left() + GUTTER).round();
    let area = Rect::from_x_y_ranges(left..=whole.right().max(left), whole.y_range());
    // La molette d'egui est celle de toute la fenêtre : elle n'agit que sur
    // la vue qu'elle survole, noms compris.
    if ui.rect_contains_pointer(whole) {
        input::steer(ui, sight, area, scene.extent());
    }
    input::zoom_keys(ui, sight, area, scene.extent());
    let band = Rect::from_x_y_ranges(
        whole.x_range(),
        whole.top() + RULER + MARKS..=whole.bottom() - CAPTIONS,
    );
    sight.top = sight.top.clamp(0.0, (rows - band.height()).max(0.0));
    Canvas {
        whole,
        area,
        lanes: band,
        captions: Rangef::new(band.bottom(), whole.bottom()),
        top: sight.top,
        row,
        view: sight.view,
        visible: sight.view.visible(whole_pixels(area.width())),
        playhead: sight.playhead,
        beats: beats::instants(ui.ctx(), scene, album),
    }
}

/// La trame la plus proche de l'instant qui tombe `x` pixels après le bord
/// gauche de la vue de `canvas`, ou le temps fort à portée de l'aimant
/// (SV-432), à la cadence de `scene`.
pub(super) fn on_frame(scene: &Scene, canvas: &Canvas, x: i32) -> Option<Timecode> {
    let raw = canvas.view.time_at(x)?;
    let magnet = Magnet::new(scene.frame_rate(), canvas.view);
    magnet.snap(raw, &canvas.beats).ok()
}

/// Un nœud de l'arbre qui porte `label`, aux bornes de `rect`.
pub(super) fn labeled(ui: &Ui, id: Id, rect: Rect, label: &str) -> Response {
    let response = ui.interact(rect, id, Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, label));
    response
}

/// Un nœud de l'arbre sans libellé, que sa nature distingue.
pub(super) fn unlabeled(ui: &Ui, id: Id, rect: Rect, typ: WidgetType) {
    ui.interact(rect, id, Sense::hover())
        .widget_info(|| WidgetInfo::new(typ));
}

pub(super) fn font() -> FontId {
    FontId::proportional(12.0)
}
