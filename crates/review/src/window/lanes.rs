//! La bande des pistes : une rangée par piste, son nom dans la colonne de
//! gauche, puis ce qu'elle porte (`preview.rs`).
//!
//! **La bande défile de haut en bas.** Elle ne tient que la hauteur qui
//! reste à la vue ; la molette sur les noms la fait défiler
//! (`input.rs`), et une barre au bord droit dit quelle part des pistes est
//! montrée, quand toutes n'y tiennent pas. Une piste hors de la bande n'est
//! pas dessinée, et celle qui en dépasse est coupée à son bord.
//!
//! **Un nom plus large que sa colonne finit par « … », et se lit entier au
//! survol.** Coupé net, il ne disait pas qu'il l'était, et deux pistes dont
//! les noms ne diffèrent qu'au-delà de la coupure se montraient sous le
//! même. Le nœud de l'arbre porte le nom entier, coupé ou non.
//!
//! **Sous son nom, ses commandes** (SV-364, `rack.rs`) : la taire, la
//! verrouiller, la retirer. Le cadenas allumé dit aussi qu'elle est
//! verrouillée : le serveur y refuse toute écriture, et aucun geste n'y
//! part (`domain/edit/party.rs`) ; sans la donnée à l'écran, un glissé qui
//! ne fait rien ne dirait pas pourquoi.
//!
//! **Les rangées vont dans l'ordre de l'image** (SV-442,
//! `Scene::rows`) : la piste vidéo qui passe devant en haut, puis les
//! titres, puis le son ; le serveur garde le sien.
//!
//! **La piste sous le pointeur se lit comme la bande se dessine**
//! ([`under`]) : le même ordre, la même somme de rangées depuis le haut
//! défilé. Une piste
//! visée d'après un autre calcul tomberait, à la frontière de deux rangées,
//! sur celle qui n'est pas sous le pointeur.
//!
//! Piège : une rangée est un `Ui` enfant. Ses éléments ont ainsi pour
//! parent, dans l'arbre, le nœud de leur piste ; posés sur le `Ui` de la
//! vue, ils n'auraient que leur hauteur pour dire à quelle piste ils
//! appartiennent.

use egui::text::{LayoutJob, TextWrapping};
use egui::{Id, Rangef, Rect, Response, Ui, UiBuilder, WidgetType, vec2};

use super::grip::Touch;
use super::preview::{self, Strip};
use super::timeline::{Canvas, PAD, ROW, TALL, font, labeled, unlabeled};
use super::{badge, meter, rack, tile};
use crate::album::Album;
use crate::domain::{Edit, ItemId, Lane, Preview, Scene, TrackId};
use svarog_timeline::{Timecode, TrackKind};

/// La largeur de la barre des pistes.
const BAR: f32 = 4.0;
/// La largeur du vumètre d'une piste.
const METER: f32 = 6.0;

/// Ce que la bande montre : la scène, l'aperçu du geste en cours ou en
/// attente de sa réponse, et le clip choisi ; et si une écriture peut
/// partir des commandes d'une piste.
pub(super) struct Look<'a> {
    pub(super) scene: &'a Scene,
    pub(super) preview: Option<&'a Preview>,
    /// Les clips et calques choisis (SV-399).
    pub(super) selected: &'a [ItemId],
    /// La transition choisie : sa piste et sa coupe (SV-444).
    pub(super) cut: Option<(&'a TrackId, Timecode)>,
    pub(super) free: bool,
    /// Ce que les clips montrent de leurs médias (SV-395).
    pub(super) album: &'a Album,
    /// La tête de lecture pendant une lecture, que les vumètres lisent
    /// (SV-413) ; `None` à l'arrêt.
    pub(super) listening: Option<Timecode>,
}

/// La hauteur de toutes les pistes de `lanes`, une rangée de `row`
/// chacune.
pub(super) fn height(lanes: &[Lane], row: f32) -> f32 {
    lanes.iter().fold(0.0, |height, _| height + row)
}

/// La hauteur d'une piste de `lanes` dans une bande de `band` points qui
/// a toute la hauteur (SV-467) : [`ROW`] si elles n'y tiennent pas toutes,
/// et le défilement montre les autres ; sinon agrandie pour la remplir,
/// jusqu'à [`TALL`].
pub(super) fn row(lanes: &[Lane], band: f32) -> f32 {
    let natural = height(lanes, ROW);
    if natural <= 0.0 || natural >= band {
        return ROW;
    }
    (ROW * band / natural).min(TALL)
}

/// Les pistes que la bande montre, la première `canvas.top` points
/// au-dessus de son haut, puis la barre si toutes n'y tiennent pas ; et ce
/// que le pointeur a fait à leurs clips, et l'écriture que demande la
/// commande d'une piste.
pub(super) fn show(ui: &mut Ui, canvas: &Canvas, look: &Look<'_>) -> (Touch, Option<Edit>) {
    let band = canvas.lanes;
    let lanes = look.scene.rows();
    let mut touch = Touch::default();
    let mut asked = None;
    let mut at = band.top() - canvas.top;
    for lane in lanes {
        let row = Rangef::new(at, at + canvas.row);
        if row.max > band.top() && row.min < band.bottom() {
            let strip = Strip {
                canvas,
                look,
                lane,
                band: row,
            };
            let (touched, commanded) = show_lane(ui, &strip);
            touch.merge(touched);
            asked = asked.or(commanded);
        }
        at += canvas.row;
    }
    show_bar(ui, band, height(look.scene.lanes(), canvas.row), canvas.top);
    (touch, asked)
}

/// La piste dont la rangée passe à la hauteur `y` ; `None` hors de la
/// bande des pistes, ou sous la dernière.
pub(super) fn under<'s>(canvas: &Canvas, scene: &'s Scene, y: f32) -> Option<&'s TrackId> {
    if !canvas.lanes.y_range().contains(y) {
        return None;
    }
    let mut at = canvas.lanes.top() - canvas.top;
    for lane in scene.rows() {
        if (at..at + canvas.row).contains(&y) {
            return Some(&lane.track_id);
        }
        at += canvas.row;
    }
    None
}

/// La barre au bord droit de la bande : sa hauteur est la part des pistes
/// montrée, sa place celle du défilement. Rien quand toutes y tiennent.
fn show_bar(ui: &Ui, band: Rect, rows: f32, top: f32) {
    if rows <= band.height() {
        return;
    }
    let from = band.top() + band.height() * top / rows;
    let span = band.height() * band.height() / rows;
    let thumb = Rect::from_x_y_ranges(band.right() - BAR..=band.right(), from..=from + span);
    let fill = ui.visuals().widgets.inactive.bg_fill;
    ui.painter_at(band).rect_filled(thumb, BAR / 2.0, fill);
    unlabeled(ui, ui.id().with("lanes"), thumb, WidgetType::ScrollBar);
}

/// La piste de `strip` sur sa bande verticale : son nom et ses commandes,
/// puis ce qu'elle porte de visible, coupé au bord de la bande des pistes.
fn show_lane(ui: &mut Ui, strip: &Strip<'_>) -> (Touch, Option<Edit>) {
    let (canvas, lane) = (strip.canvas, strip.lane);
    let row = Rect::from_x_y_ranges(canvas.whole.x_range(), strip.band);
    let mut lane_ui = ui.new_child(
        UiBuilder::new()
            .id_salt(("lane", &lane.track_id))
            .max_rect(row),
    );
    lane_ui.shrink_clip_rect(canvas.lanes);
    let asked = show_head(&lane_ui, strip);
    let rule = lane_ui.visuals().widgets.noninteractive.bg_stroke;
    lane_ui.painter().hline(row.x_range(), row.bottom(), rule);
    // Un pavé ne prend le pointeur que sur le temps : commencé avant la
    // vue, il passe sous les noms, qui ne doivent pas l'attraper.
    lane_ui.shrink_clip_rect(canvas.area);
    // Un voile de la teinte de la piste sur son temps : on suit sa rangée
    // d'un bout à l'autre sans regarder la colonne des noms.
    // Une piste guide (SV-485) a sa teinte et son étiquette : entendue,
    // jamais exportée.
    let hue = if lane.guide {
        rack::GUIDE_TINT
    } else {
        tile::fill(lane.kind)
    };
    let time = row.intersect(canvas.area);
    lane_ui
        .painter()
        .rect_filled(time, 0.0, hue.gamma_multiply(0.12));
    let touched = preview::show(&lane_ui, strip);
    if lane.guide {
        rack::guide_mark(&lane_ui, time);
    }
    (touched, asked)
}

/// Le nom de la piste de `strip` dans la colonne de gauche, fini par « … »
/// s'il n'y tient pas, et alors montré entier au survol ; sous lui, ses
/// commandes. Une piste qui sonne a de plus son panoramique à droite du
/// nom, son volume à droite des commandes, et son vumètre au bord droit
/// (SV-413). Rend l'écriture que l'un d'eux demande.
fn show_head(ui: &Ui, strip: &Strip<'_>) -> Option<Edit> {
    let (canvas, lane) = (strip.canvas, strip.lane);
    let mut column = Rect::from_x_y_ranges(canvas.whole.left()..=canvas.area.left(), strip.band);
    let sounds = rack::sounds(lane);
    if sounds {
        column = show_meter(ui, strip, column);
    }
    let (mut name, mut commands) = column.split_top_bottom_at_fraction(0.5);
    let (icon, named) = name.split_left_right_at_x(name.left() + badge::WIDTH);
    badge::show(&ui.painter_at(column), column, icon, lane.kind);
    name = named;
    let look = (strip.look.scene, lane);
    let free = strip.look.free;
    let mut asked = None;
    if sounds {
        let (left, right) = name.split_left_right_at_x(name.right() - rack::PAN_WIDTH);
        name = left;
        asked = rack::pan(ui, knob(right), look, free);
        if lane.kind == TrackKind::Audio {
            let (left, right) = name.split_left_right_at_x(name.right() - rack::GUIDE_WIDTH);
            name = left;
            asked = asked.or(rack::guide(ui, right, look, free));
        }
        let (left, right) = commands.split_left_right_at_x(commands.right() - rack::VOLUME_WIDTH);
        commands = left;
        asked = asked.or(rack::volume(ui, knob(right), look, free));
    }
    let (said, elided) = show_text(ui, name, &lane.name, ui.id().with("name"));
    if elided {
        said.on_hover_text(&lane.name);
    }
    let commanded = rack::show(ui, commands, look, free);
    asked.or(commanded)
}

/// La place d'un réglage dans sa demi-rangée `half` : la hauteur d'une
/// cible, centrée.
fn knob(half: Rect) -> Rect {
    Rect::from_center_size(half.center(), egui::vec2(half.width(), 20.0))
}

/// Le vumètre de la piste de `strip` au bord droit de `column`, et la part
/// de la colonne qui reste à son nom et à ses commandes.
fn show_meter(ui: &Ui, strip: &Strip<'_>, column: Rect) -> Rect {
    let lane = strip.lane;
    let (rest, edge) = column.split_left_right_at_x(column.right() - METER - 2.0 * PAD);
    let bar = Rect::from_x_y_ranges(
        edge.left() + PAD..=edge.right() - PAD,
        edge.top() + 6.0..=edge.bottom() - 6.0,
    );
    let level = strip
        .look
        .listening
        .and_then(|at| meter::sounding(ui, (strip.look.scene, strip.look.album), lane, at));
    let id = ui.id().with(("vumètre", &lane.track_id));
    meter::track(
        ui,
        bar,
        (id, &lane.name),
        level.map(|sounding| sounding.own),
    );
    rest
}

/// `text` sur une ligne, centré dans la hauteur de `rect`, fini par « … »
/// s'il n'y tient pas, et son nœud `id` : rend le nœud, et vrai si le
/// texte a été coupé. Le nom de la rangée des sous-titres aussi
/// (`captions.rs`).
pub(super) fn show_text(ui: &Ui, rect: Rect, text: &str, id: Id) -> (Response, bool) {
    let color = ui.visuals().text_color();
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font(), color);
    job.wrap = TextWrapping::truncate_at_width((rect.width() - 2.0 * PAD).max(0.0));
    let galley = ui.ctx().fonts_mut(|fonts| fonts.layout_job(job));
    let elided = galley.elided;
    let at = rect.left_center() + vec2(PAD, -galley.size().y / 2.0);
    ui.painter_at(rect).galley(at, galley, color);
    (labeled(ui, id, rect, text), elided)
}
