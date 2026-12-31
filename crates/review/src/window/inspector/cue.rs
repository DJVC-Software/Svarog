//! L'inspecteur d'une réplique choisie d'un clic sur la rangée des
//! sous-titres (SV-354), dans la carte « Réplique » (SV-466) : sa langue, son numéro, son texte, son début et sa
//! fin. Le texte, le début et la fin se changent et partent à Entrée,
//! chacun par la réécriture des sous-titres de toute la langue, où seul ce
//! champ change (`domain/subtitles/correction.rs`).
//!
//! **Le texte tient sur plusieurs lignes** : une réplique en porte souvent
//! deux. Maj+Entrée y passe à la ligne ; Entrée le valide, comme tout champ
//! de l'inspecteur.
//!
//! **Les champs se tiennent comme ceux d'un calque** (`sheet.rs`) : nommés
//! par leur réplique, remis à ce que les sous-titres lus portent quand une
//! autre réplique est montrée, et, un à un, quand ils n'ont pas le clavier
//! et que rien n'est en vol ; grisés pendant un appel ou un geste, sauf
//! celui qui tient le clavier, où Entrée ne valide rien jusque-là.
//!
//! **La hauteur d'une réplique incrustée** se règle sous ses bornes
//! (SV-486, `lift.rs`) : elle monte ou descend pour toute sa durée.
//!
//! **Le style des sous-titres incrustés** se règle sous les champs, dans
//! la carte « Style des sous-titres » (SV-424, `caption.rs`).
//!
//! **Les bornes se tapent `HH:MM:SS.mmm`**, la forme que la fenêtre montre ;
//! une fin tapée avant le début part, et le serveur la refuse mot pour mot.

use egui::{Event, Id, Key, KeyboardShortcut, Modifiers, TextEdit, Ui, vec2};

use super::super::Ask;
use super::caption;
use super::column;
use super::fold::fold;
use super::lift;
use super::sheet::{FIELD, typed_field};
use crate::domain::{Cue, CueField, Edit, Subtitles};

/// Maj+Entrée, qui passe à la ligne dans le texte d'une réplique.
const NEWLINE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter);

/// Le texte, et son libellé.
const TEXT: (CueField, &str) = (CueField::Text, "Texte");
/// Le début, et son libellé.
const START: (CueField, &str) = (CueField::Start, "Début");
/// La fin, et son libellé.
const END: (CueField, &str) = (CueField::End, "Fin");
/// Les champs que l'on tape, dans l'ordre de [`CueSheet::fields`].
const TYPED: [(CueField, &str); 3] = [TEXT, START, END];

/// Les champs de l'inspecteur d'une réplique, gardés d'une image à
/// l'autre.
#[derive(Debug, Default)]
pub(in crate::window) struct CueSheet {
    /// La langue et le rang de la réplique dont les champs sont tenus.
    cue: Option<(String, usize)>,
    /// Ce que montrent le texte, le début et la fin.
    fields: [String; 3],
}

/// La réplique que l'inspecteur montre.
pub(super) struct Picked<'a> {
    pub(super) subtitles: &'a Subtitles,
    /// Son rang dans leur texte.
    pub(super) index: usize,
    pub(super) cue: &'a Cue,
    /// Vrai si une écriture peut partir : aucun appel en vol, aucun geste
    /// tenu.
    pub(super) free: bool,
}

/// L'inspecteur de la réplique `picked`, ses champs tenus par `sheet` ; et
/// l'écriture qu'un champ validé demande.
pub(super) fn show(ui: &mut Ui, picked: &Picked<'_>, sheet: &mut CueSheet) -> Option<Ask> {
    sheet.sync(ui, picked);
    let ids = |label| field_id(picked, label);
    let [text, start, end] = &mut sheet.fields;
    let mut validated = None;
    let mut lifted = None;
    fold(ui, "Réplique", |ui| {
        column::grid(ui, "réplique", 2, |ui| {
            column::field(ui, "Langue", picked.subtitles.language());
            column::field(ui, "Numéro", &picked.cue.number);
            if text_field(ui, (ids(TEXT.1), TEXT.1), text, picked.free) {
                validated = Some((TEXT.0, text.clone()));
            }
            for ((field, label), value) in [START, END].into_iter().zip([start, end]) {
                if typed_field(ui, (ids(label), label), value, picked.free) {
                    validated = Some((field, value.clone()));
                }
            }
            lifted = lift::row(ui, (picked.subtitles, picked.index), picked.free);
        });
        None::<()>
    });
    let restyled = caption::show(ui, picked.subtitles, picked.free);
    let recaptioned = validated
        .and_then(|(field, typed)| Edit::recaption(picked.subtitles, picked.index, field, &typed));
    let raised =
        lifted.and_then(|asked| Edit::lift(picked.subtitles, picked.index, asked.height()));
    recaptioned.or(raised).or(restyled).map(Ask::Write)
}

impl CueSheet {
    /// Les champs de la réplique de `picked` : tous remis à ce que les
    /// sous-titres lus portent s'ils tenaient une autre réplique ; sinon,
    /// un à un, ceux qui n'ont pas le clavier, si rien n'est en vol.
    fn sync(&mut self, ui: &Ui, picked: &Picked<'_>) {
        let shown = [
            picked.cue.text.clone(),
            picked.cue.span.start().to_string(),
            picked.cue.span.end().to_string(),
        ];
        let named = (picked.subtitles.language().to_owned(), picked.index);
        let other = self.cue.as_ref() != Some(&named);
        if other {
            self.cue = Some(named);
        }
        for ((field, value), (_, label)) in self.fields.iter_mut().zip(shown).zip(TYPED) {
            let typing = ui.memory(|memory| memory.has_focus(field_id(picked, label)));
            if other || (picked.free && !typing) {
                *field = value;
            }
        }
    }
}

/// Le texte de la réplique, nommé `id`, son libellé `label` en retrait :
/// Maj+Entrée y passe à la ligne, Entrée le valide, ce que seul `free`
/// permet ; vrai s'il vient d'être validé. Hors de `free`, le champ qui tient
/// le clavier reste actif, et garde le clavier et ce qu'on y a tapé.
fn text_field(ui: &mut Ui, (id, label): (Id, &str), value: &mut String, free: bool) -> bool {
    let named = column::label(ui, label);
    let typing = ui.memory(|memory| memory.has_focus(id));
    let edit = TextEdit::multiline(value)
        .id(id)
        .return_key(NEWLINE)
        .desired_rows(2)
        .desired_width(ui.available_width())
        .min_size(vec2(FIELD, 0.0));
    let response = ui.add_enabled(free || typing, edit).labelled_by(named.id);
    ui.end_row();
    // Un champ sur plusieurs lignes ne rend pas le clavier à Entrée : c'est
    // sa touche de retour, Maj+Entrée ici, qui lui écrit une ligne neuve.
    // Maj se lit sur l'appui lui-même, comme le champ la lit : relâchée dans
    // la même image, elle manquerait à l'état des touches.
    let entered = ui.input(|input| input.events.iter().any(plain_enter));
    let validated = free && response.has_focus() && entered;
    if validated {
        response.surrender_focus();
    }
    validated
}

/// Vrai pour un appui d'Entrée sans Maj.
fn plain_enter(event: &Event) -> bool {
    matches!(
        event,
        Event::Key { key: Key::Enter, pressed: true, modifiers, .. } if !modifiers.shift
    )
}

/// L'identifiant du champ `label` de la réplique de `picked`, le même d'une
/// image à l'autre.
fn field_id(picked: &Picked<'_>, label: &str) -> Id {
    Id::new(("réplique", picked.subtitles.language(), picked.index, label))
}
