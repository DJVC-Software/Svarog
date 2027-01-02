//! Les curseurs avec unité de l'inspecteur (SV-482, défaut 9 de SV-466) :
//! la vitesse d'un clip, ses fondus, la durée d'une transition et celle de
//! l'image figée se glissent comme un volume, et se tapent à côté.
//!
//! **Un curseur, un champ, une unité.** Le curseur est le réglage glissé
//! de la console (`rack/fader.rs`) : sa plage, son pas par point, le
//! double-clic pour la valeur par défaut, Échap qui annule, et un seul
//! appel au relâchement. Pas la molette, qui fait défiler l'inspecteur
//! (SV-544). Il compte en pas entiers —
//! pour cent, trames — et sa valeur lâchée se dit au domaine dans sa
//! forme exacte. Le champ, lui, garde la saisie exacte de toujours :
//! `1/3` reste un tiers, `0,5` une demi-seconde (`domain/edit/speed.rs`),
//! et part à Entrée.

use egui::{Id, Response, RichText, Sense, TextEdit, Ui, vec2};
use svarog_timeline::{FrameRate, Timecode};

use super::super::rack::{Face, Fader, Grip};
use super::super::style::MUTED;
use super::column;
use super::reach;
use super::sheet::ENTER;

/// La largeur du curseur, en points : de quoi lire « 12,50 s · 300 i ».
const WIDTH: f32 = 116.0;
/// La largeur du curseur au moins, en points, quand il cède la place à
/// une unité longue : de quoi lire « −12 » et le saisir.
const NARROWEST: f32 = 56.0;
/// La largeur du champ, en points.
const FIELD: f32 = 56.0;

/// La largeur du curseur et de son champ côte à côte, l'écart d'egui
/// compris : celle où une aide sous la ligne passe à la ligne (SV-503).
pub(super) fn width(ui: &Ui) -> f32 {
    WIDTH + ui.spacing().item_spacing.x + FIELD
}

/// Un curseur avec unité : son libellé, l'identifiant de son champ, et
/// comment le curseur compte.
pub(super) struct Gauge<'a> {
    /// Le libellé de la ligne, que le champ porte.
    pub(super) label: &'a str,
    /// L'identifiant du champ, le même d'une image à l'autre.
    pub(super) id: Id,
    /// L'unité du champ.
    pub(super) unit: &'a str,
    /// Les bornes du curseur, comprises, en pas.
    pub(super) range: (i32, i32),
    /// La valeur par défaut, que le double-clic demande.
    pub(super) neutral: i32,
    /// Combien de pas un point glissé ajoute, et un cran de molette
    /// (que l'inspecteur ne lit pas, SV-544).
    pub(super) steps: (f32, f32),
    /// Vrai si une écriture peut partir.
    pub(super) open: bool,
}

/// Ce que le geste fini d'un curseur avec unité demande.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Gauged {
    /// Le curseur lâché, ou double-cliqué, sur une autre valeur, en pas.
    Dragged(i32),
    /// Le champ validé d'Entrée : ce qu'il porte est à lire.
    Entered,
}

impl Gauge<'_> {
    /// La ligne de grille du curseur : libellé, curseur sur `value` dit
    /// par `face`, champ `typed`, unité ; ce que le geste fini demande.
    pub(super) fn row(
        &self,
        ui: &mut Ui,
        (value, face): (i32, &dyn Fn(i32) -> String),
        typed: &mut String,
    ) -> Option<Gauged> {
        let named = column::label(ui, self.label);
        let asked = ui
            .horizontal(|ui| {
                let width = self.narrowed(ui);
                let dragged = self.slider(ui, width, (value, face));
                let entered = self.field(ui, typed, &named);
                ui.label(RichText::new(self.unit).color(MUTED));
                let moved = dragged.filter(|asked| *asked != value);
                moved
                    .map(Gauged::Dragged)
                    .or(entered.then_some(Gauged::Entered))
            })
            .inner;
        ui.end_row();
        asked
    }

    /// La largeur du curseur : [`WIDTH`], moins ce qui manque à la ligne
    /// pour tenir dans l'inspecteur à sa largeur maximale (SV-553).
    ///
    /// **L'unité et le champ ne cèdent jamais** : coupés au bord, on ne
    /// lirait plus ce que la valeur compte (« demi-tons »), ni ce qu'on
    /// tape. Le curseur, lui, se glisse encore plus court.
    fn narrowed(&self, ui: &Ui) -> f32 {
        let gap = ui.spacing().item_spacing.x;
        let unit = RichText::new(self.unit).color(MUTED);
        let unit = egui::WidgetText::from(unit).into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            egui::TextStyle::Body,
        );
        let left = reach::room(ui) - FIELD - unit.size().x - 2.0 * gap;
        left.clamp(NARROWEST, WIDTH)
    }

    /// Le curseur, large de `width`, sur `value` dit par `face` ; la valeur
    /// que son geste fini demande.
    fn slider(
        &self,
        ui: &mut Ui,
        width: f32,
        (value, face): (i32, &dyn Fn(i32) -> String),
    ) -> Option<i32> {
        let (place, _) = ui.allocate_exact_size(vec2(width, 20.0), Sense::hover());
        let label = format!("{} · curseur", self.label);
        let fader = Fader {
            id: self.id.with("curseur"),
            label: &label,
            range: self.range,
            neutral: self.neutral,
            steps: self.steps,
            grip: Grip::held(self.open),
        };
        let (low, high) = self.range;
        let span = f64::from(high - low).max(1.0);
        let faced = |shown: i32| {
            #[expect(clippy::cast_possible_truncation, reason = "une place, de 0 à 1")]
            let at = (f64::from(shown - low) / span) as f32;
            Face {
                text: face(shown),
                at,
                from: 0.0,
            }
        };
        fader.show(ui, place, (value, &faced))
    }

    /// Le champ, nommé par le libellé `named` ; vrai s'il vient d'être
    /// validé d'Entrée, ce que seul `open` permet. Comme les champs d'un
    /// calque (`sheet.rs`), celui qui tient le clavier reste actif.
    fn field(&self, ui: &mut Ui, typed: &mut String, named: &Response) -> bool {
        let typing = ui.memory(|memory| memory.has_focus(self.id));
        let edit = TextEdit::singleline(typed)
            .id(self.id)
            .return_key(self.open.then_some(ENTER))
            .desired_width(FIELD);
        let response = ui
            .add_enabled(self.open || typing, edit)
            .labelled_by(named.id);
        response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter))
    }
}

/// Un champ court à côté d'un réglage, nommé `name` sans libellé à lui :
/// le volume d'un clip en décibels. Vrai s'il vient d'être validé
/// d'Entrée, ce que seul `open` permet.
pub(super) fn entry(ui: &mut Ui, (id, name): (Id, &str), typed: &mut String, open: bool) -> bool {
    let typing = ui.memory(|memory| memory.has_focus(id));
    let edit = TextEdit::singleline(typed)
        .id(id)
        .return_key(open.then_some(ENTER))
        .desired_width(FIELD);
    let response = ui.add_enabled(open || typing, edit);
    let shown = typed.clone();
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::text_edit(open, "", &shown, "");
        info.label = Some(name.to_owned());
        info
    });
    response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter))
}

/// Ce qu'un curseur de trames montre : la durée en secondes, au
/// centième, et en images, « 0,50 s · 12 i ».
pub(super) fn seconds(frames: i32, rate: FrameRate) -> String {
    let at = Timecode::from_frames(i64::from(frames), rate).unwrap_or(Timecode::ZERO);
    #[expect(clippy::cast_precision_loss, reason = "une durée montrée au centième")]
    let shown = at.num() as f64 / f64::from(at.den().get());
    format!("{shown:.2} s · {frames} i").replace('.', ",")
}

/// `time` compté en trames de `rate`, la trame qui le contient, ramené
/// dans ce qu'un curseur compte.
pub(super) fn frames(time: Timecode, rate: FrameRate) -> i32 {
    let frames = time.frame_containing(rate).unwrap_or(0);
    i32::try_from(frames).unwrap_or(if frames < 0 { i32::MIN } else { i32::MAX })
}

/// Les trames de `rate` dans `time`, une au moins : la borne haute d'un
/// curseur de durée.
pub(super) fn reach(time: Timecode, rate: FrameRate) -> i32 {
    frames(time, rate).max(1)
}

/// La durée de `frames` trames de `rate`.
pub(super) fn span(frames: i32, rate: FrameRate) -> Option<Timecode> {
    Timecode::from_frames(i64::from(frames), rate).ok()
}
