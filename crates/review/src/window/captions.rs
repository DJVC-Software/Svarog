//! La rangée des sous-titres, sous les pistes (SV-354) : à gauche, son nom
//! et la langue qu'on y tape, dont Entrée fait lire les sous-titres ; puis
//! chaque réplique des sous-titres lus, à son intervalle, son texte
//! lisible. Une réplique se choisit d'un clic, et l'inspecteur la montre et
//! la corrige (`inspector/cue.rs`).
//!
//! **La langue se tape** : rien de ce que le serveur publie ne dit
//! lesquelles le projet porte (`domain/subtitles.rs`). Le champ montre,
//! quand il n'a pas le clavier et que rien n'est en vol, la langue des
//! sous-titres lus, telle que le serveur l'écrit. Comme un champ de
//! l'inspecteur, il est grisé tant qu'un appel est en vol ou un geste tenu,
//! sauf s'il tient le clavier, et Entrée n'y valide rien jusque-là : il
//! garde ce qu'on y a tapé. Un champ vide ne fait rien lire.
//!
//! **Une réplique ne se tire pas** : ni glissé ni rognage, sa correction
//! passe par l'inspecteur. Elle porte le liseré d'un clip choisi.
//!
//! **Seul ce que la vue montre est dessiné**, comme sur une piste
//! (`timeline.rs`) ; la rangée ne défile pas avec les pistes, et reste sous
//! elles.

use egui::{
    Align2, Color32, Id, Key, KeyboardShortcut, Modifiers, Rangef, Rect, Sense, StrokeKind,
    TextEdit, Ui, UiBuilder, WidgetInfo, WidgetType, pos2, vec2,
};
use svarog_timeline::TrackKind;

use super::lanes::show_text;
use super::preview::{EDGE, INSET};
use super::tile::{CHOSEN, fill};
use super::timeline::{Canvas, PAD, font};
use crate::domain::{Cue, Subtitles};

/// Le nom de la rangée, dans la colonne des noms de piste.
pub(super) const NAME: &str = "Sous-titres";

/// Ce que le champ montre quand il est vide.
const LANGUAGE: &str = "Langue";

/// Entrée, qui valide la langue.
const ENTER: KeyboardShortcut = KeyboardShortcut::new(Modifiers::NONE, Key::Enter);

/// La langue tapée, gardée d'une image à l'autre.
#[derive(Debug, Default)]
pub(super) struct Captioner {
    language: String,
}

/// La rangée à dessiner : où, les sous-titres lus, la réplique choisie, et
/// si une lecture peut partir.
pub(super) struct Row<'a> {
    pub(super) canvas: &'a Canvas,
    pub(super) subtitles: Option<&'a Subtitles>,
    /// La langue et le rang de la réplique choisie.
    pub(super) chosen: Option<(&'a str, usize)>,
    /// Aucun appel en vol, aucun geste tenu.
    pub(super) free: bool,
}

/// Ce que la rangée demande.
pub(super) enum Captioned {
    /// La lecture des sous-titres de cette langue.
    Read(String),
    /// Le choix de la réplique de ce rang, dans ces sous-titres.
    Chose(Box<Subtitles>, usize),
}

/// La rangée de `row`, la langue tenue par `captioner` ; et ce qu'Entrée ou
/// un clic y demande.
pub(super) fn show(ui: &mut Ui, row: &Row<'_>, captioner: &mut Captioner) -> Option<Captioned> {
    let canvas = row.canvas;
    let band = canvas.captions;
    let whole = Rect::from_x_y_ranges(canvas.whole.x_range(), band);
    let mut row_ui = ui.new_child(UiBuilder::new().id_salt(NAME).max_rect(whole));
    let rule = row_ui.visuals().widgets.noninteractive.bg_stroke;
    row_ui.painter().hline(whole.x_range(), whole.top(), rule);
    let read = gutter(&mut row_ui, row, captioner);
    row_ui.shrink_clip_rect(canvas.area);
    let chose = cues(&row_ui, row);
    read.map(Captioned::Read).or(chose)
}

/// Le nom de la rangée, puis le champ de la langue, sous lui ; la langue
/// qu'Entrée vient de valider.
fn gutter(ui: &mut Ui, row: &Row<'_>, captioner: &mut Captioner) -> Option<String> {
    let canvas = row.canvas;
    let column = Rect::from_x_y_ranges(canvas.whole.left()..=canvas.area.left(), canvas.captions);
    let (upper, lower) = column.split_top_bottom_at_fraction(0.45);
    let (named, _) = show_text(ui, upper, NAME, ui.id().with("nom"));
    let id = Id::new(("sous-titres", "langue"));
    let typing = ui.memory(|memory| memory.has_focus(id));
    if let Some(subtitles) = row.subtitles
        && row.free
        && !typing
    {
        subtitles.language().clone_into(&mut captioner.language);
    }
    let field = TextEdit::singleline(&mut captioner.language)
        .id(id)
        .font(font())
        .hint_text(LANGUAGE)
        .return_key(row.free.then_some(ENTER));
    let at = lower.shrink2(vec2(PAD, 2.0));
    let enabled = row.free || typing;
    let response = ui
        .add_enabled_ui(enabled, |ui| ui.put(at, field))
        .inner
        .labelled_by(named.id);
    let validated = response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
    let language = captioner.language.trim();
    (validated && !language.is_empty()).then(|| language.to_owned())
}

/// Chaque réplique que la vue montre, et celle qu'un clic vient de choisir.
fn cues(ui: &Ui, row: &Row<'_>) -> Option<Captioned> {
    let (Some(subtitles), Some(visible)) = (row.subtitles, row.canvas.visible) else {
        return None;
    };
    let band = Rangef::new(
        row.canvas.captions.min + INSET,
        row.canvas.captions.max - INSET,
    );
    let mut chose = None;
    let shown = subtitles.cues().iter().enumerate();
    for (index, cue) in shown.filter(|(_, cue)| cue.span.overlaps(&visible)) {
        let chosen = row.chosen == Some((subtitles.language(), index));
        let rect = pave(ui, row.canvas, cue, Paving { band, chosen });
        let response = ui.interact(rect, ui.id().with(("réplique", index)), Sense::click());
        response.widget_info(|| WidgetInfo::selected(WidgetType::Label, true, chosen, &cue.text));
        if response.clicked() {
            chose = Some(Captioned::Chose(Box::new(subtitles.clone()), index));
        }
    }
    chose
}

/// Où et comment une réplique se pose.
#[derive(Clone, Copy)]
struct Paving {
    band: Rangef,
    chosen: bool,
}

/// Le pavé de `cue` et son texte, ses lignes l'une sous l'autre : rend son
/// rectangle.
fn pave(ui: &Ui, canvas: &Canvas, cue: &Cue, paving: Paving) -> Rect {
    let rect = canvas.over(cue.span, paving.band);
    let edge = if paving.chosen { CHOSEN } else { EDGE };
    let painter = ui.painter_at(rect.intersect(canvas.area));
    painter.rect(
        rect,
        3.0,
        fill(TrackKind::Subtitle),
        edge,
        StrokeKind::Inside,
    );
    // Une réplique commencée avant la vue garde son texte lisible, posé au
    // bord gauche de ce qui en est montré.
    let from = rect.left().max(canvas.area.left()) + PAD;
    painter.text(
        pos2(from, rect.center().y),
        Align2::LEFT_CENTER,
        &cue.text,
        font(),
        Color32::WHITE,
    );
    rect
}
