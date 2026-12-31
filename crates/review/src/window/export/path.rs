//! Le champ du fichier d'export (SV-466) : un chemin plus long que le
//! champ finit par « … » tant qu'on ne l'édite pas, et se lit entier au
//! survol (principe 5 du guide de design).
//!
//! **L'abrégé n'est qu'une mise en page.** Le texte tapé reste entier ;
//! dès que le champ prend le focus, il se montre entier pour être édité.
//! Coupé en fin et non au début, ce qui reste visible garde les positions
//! du texte : un clic qui ouvre l'édition pose le curseur où il tombe.

use std::cell::Cell;

use egui::text::{LayoutJob, TextWrapping};
use egui::{FontSelection, Id, Margin, TextBuffer, TextEdit, Ui};

/// Les marges du champ, celles d'un champ d'egui.
const MARGIN: Margin = Margin::symmetric(4, 2);

/// Le champ de `file`, éditable si `free`, nommé par le libellé `label`.
pub(super) fn field(ui: &mut Ui, file: &mut String, free: bool, label: Id) {
    let id = ui.make_persistent_id("export-fichier");
    let editing = ui.memory(|memory| memory.has_focus(id));
    let font = FontSelection::default().resolve(ui.style());
    let color = ui
        .visuals()
        .override_text_color
        .unwrap_or_else(|| ui.visuals().widgets.inactive.text_color());
    // La largeur que le champ prendra, moins ses marges : celle que le
    // champ passe à sa mise en page ne borne pas une ligne seule.
    let room = (ui.available_width() - MARGIN.sum().x).max(0.0);
    let elided = Cell::new(false);
    let mut layouter = |ui: &Ui, text: &dyn TextBuffer, _: f32| {
        let mut job = LayoutJob::simple_singleline(text.as_str().to_owned(), font.clone(), color);
        if !editing {
            job.wrap = TextWrapping::truncate_at_width(room);
        }
        let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
        elided.set(galley.elided);
        galley
    };
    let edit = TextEdit::singleline(file)
        .id(id)
        .desired_width(f32::INFINITY)
        .margin(MARGIN)
        .layouter(&mut layouter);
    let response = ui.add_enabled(free, edit).labelled_by(label);
    if elided.get() {
        let whole = file.as_str();
        response.on_hover_text(whole).on_disabled_hover_text(whole);
    }
}
