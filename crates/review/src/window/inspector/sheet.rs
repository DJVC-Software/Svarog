//! L'inspecteur d'un calque choisi d'un clic sur la timeline (SV-351) : en
//! tête son texte abrégé, puis sa piste et son début, comme l'en-tête d'un
//! clip ou d'une transition (SV-466, `head.rs`) ; puis la carte « Texte
//! du titre », son texte, son début, sa durée, sa fin, et `Retirer`. Le texte, le
//! début et la durée se changent et partent à Entrée, chacun par un
//! `text_layer_edit { op: "update" }` d'un seul champ ; `Retirer` le retire,
//! par un `delete`.
//!
//! **Les champs se tiennent d'une image à l'autre** ([`Sheet`]), tant que
//! le calque est montré : choisi de nouveau après un clip, pendant un appel
//! en vol même, il les relit de la scène (`inspector.rs`). Un champ qui n'a
//! pas le clavier montre ce que la scène porte, et une relecture le change ;
//! celui qui l'a garde ce qu'on y tape. Validé, il garde ce qu'il a envoyé
//! tant qu'un appel est en vol : la scène d'avant le ramènerait sinon à
//! l'ancienne valeur jusqu'à la réponse. Échap ou un clic ailleurs
//! abandonnent : le champ reprend ce que la scène porte.
//!
//! **Un champ est nommé par son calque** : egui range sous son nom ce qu'il
//! tient d'un champ, l'historique d'annulation compris, et COMMAND+Z dans
//! le texte d'un calque y ramènerait sinon celui d'un autre.
//!
//! **Ce qui ne part pas** : un texte ou un instant inchangés, un instant qui
//! ne s'écrit pas `HH:MM:SS.mmm`, une durée nulle (`domain/edit/title.rs`) ;
//! le champ reprend ce que la scène porte. Comme les boutons de la barre,
//! `Retirer` et les champs attendent qu'aucun appel ne soit en vol ni aucun
//! geste tenu : grisés jusque-là, sauf celui qui tient le clavier. Grisé,
//! egui lui reprendrait le clavier, et ce qu'on y tape serait perdu à
//! chaque relecture de suivi, qu'il ne retient pas (`window.rs`) ; il
//! reste donc actif, mais Entrée n'y valide rien tant qu'une écriture ne
//! peut partir, et il garde le clavier et ce qu'on y a tapé.
//!
//! **Le style et le placement** se règlent dans les cartes « Style du texte » et
//! « Habillage » (SV-423, `text.rs`) ; ni la police, ni les couleurs ne
//! s'y tapent : un modèle les pose.

use egui::{Button, Id, Key, KeyboardShortcut, Modifiers, ScrollArea, TextEdit, Ui, vec2};

use super::super::Ask;
use super::column;
use super::fold::fold;
use super::{head, text, track};
use crate::domain::{Block, Edit, ItemId, Lane, Scene, TimeField};

/// Le bouton qui retire le calque.
const REMOVE: &str = "Retirer";
/// Le titre de la carte des champs tapés.
const CARD: &str = "Texte du titre";

/// La largeur d'un champ au moins, en points : un instant `HH:MM:SS.mmm`
/// y tient entier, et un titre de quelques mots. Le panneau prend la
/// largeur de son contenu, et la dernière colonne de la grille ce qu'il
/// laisse : sans plancher, un champ n'y gardait que la cellule minimale
/// d'egui, et l'instant y perdait son dernier chiffre. Un plancher de
/// `min_size`, et non de `desired_width`, qu'egui borne à la place
/// disponible.
pub(super) const FIELD: f32 = 160.0;

/// Entrée, qui valide un champ et lui fait rendre le clavier.
pub(super) const ENTER: KeyboardShortcut = KeyboardShortcut::new(Modifiers::NONE, Key::Enter);

/// Un champ que l'on tape.
#[derive(Clone, Copy)]
enum Typed {
    Text,
    Time(TimeField),
}

/// Le texte, et son libellé.
const TEXT: (Typed, &str) = (Typed::Text, "Texte");
/// Le début, et son libellé.
const START: (Typed, &str) = (Typed::Time(TimeField::Start), "Début");
/// La durée, et son libellé.
const DURATION: (Typed, &str) = (Typed::Time(TimeField::Duration), "Durée");
/// Les champs que l'on tape, dans l'ordre de [`Sheet::fields`].
const TYPED: [(Typed, &str); 3] = [TEXT, START, DURATION];

/// Les champs de l'inspecteur d'un calque, gardés d'une image à l'autre.
#[derive(Debug, Default)]
pub(in crate::window) struct Sheet {
    /// Le calque dont les champs sont tenus.
    layer: Option<ItemId>,
    /// Ce que montrent le texte, le début et la durée.
    fields: [String; 3],
}

/// Le calque que l'inspecteur montre.
pub(super) struct Layer<'a> {
    pub(super) scene: &'a Scene,
    pub(super) lane: &'a Lane,
    pub(super) block: &'a Block,
    /// Vrai si une écriture peut partir : aucun appel en vol, aucun geste
    /// tenu.
    pub(super) free: bool,
}

/// L'inspecteur du calque `layer`, ses champs tenus par `sheet`, puis ses
/// cartes « Style du texte » et « Habillage » (SV-423, `text.rs`) ; l'écriture
/// qu'un champ validé, `Retirer` ou une carte demande.
pub(super) fn show(ui: &mut Ui, layer: &Layer<'_>, sheet: &mut Sheet) -> Option<Ask> {
    // Deux cartes sous les champs : l'inspecteur défile plutôt que de
    // pousser les dernières lignes hors du panneau.
    ScrollArea::vertical()
        .auto_shrink([false, true])
        .show(ui, |ui| {
            let block = layer.block;
            let under = format!("{} · {}", track(layer.lane), block.span.start());
            head::show(ui, &block.label, &under);
            let typed = fold(ui, CARD, |ui| fields(ui, layer, sheet));
            let dressed = text::show(ui, layer).map(Ask::Write);
            typed.or(dressed)
        })
        .inner
}

/// Les champs tapés du calque et `Retirer` ; l'écriture qu'ils demandent.
fn fields(ui: &mut Ui, layer: &Layer<'_>, sheet: &mut Sheet) -> Option<Ask> {
    sheet.sync(ui, layer.block, layer.free);
    let id = &layer.block.id;
    let [text, start, duration] = &mut sheet.fields;
    let mut validated = None;
    column::grid(ui, "calque", 2, |ui| {
        let mut field = |ui: &mut Ui, (typed, label): (Typed, &str), value: &mut String| {
            if typed_field(ui, (field_id(id, label), label), value, layer.free) {
                validated = Some((typed, value.clone()));
            }
        };
        field(ui, TEXT, text);
        field(ui, START, start);
        field(ui, DURATION, duration);
        column::field(ui, "Fin", &layer.block.span.end().to_string());
    });
    let removed = ui.add_enabled(layer.free, Button::new(REMOVE)).clicked();
    let edit = match validated {
        Some((Typed::Text, value)) => Edit::retext(layer.scene, id, &value),
        Some((Typed::Time(field), value)) => Edit::retime(layer.scene, id, field, &value),
        None if removed => Edit::remove(layer.scene, id),
        None => None,
    };
    edit.map(Ask::Write)
}

impl Sheet {
    /// Le texte du calque que l'on tape, tant que son champ tient le
    /// clavier : le moniteur le montre avant qu'il parte (SV-470).
    pub(in crate::window) fn draft(&self, ctx: &egui::Context) -> Option<(&ItemId, &str)> {
        let layer = self.layer.as_ref()?;
        let typing = ctx.memory(|memory| memory.has_focus(field_id(layer, TEXT.1)));
        typing.then(|| (layer, self.fields[0].as_str()))
    }

    /// Les champs du calque `block` : tous remis à ce que la scène porte
    /// s'ils tenaient un autre calque ; sinon, un à un, ceux qui n'ont pas
    /// le clavier, si `free` dit que rien n'est en vol.
    fn sync(&mut self, ui: &Ui, block: &Block, free: bool) {
        let shown = [
            block.label.clone(),
            block.span.start().to_string(),
            block.span.duration().to_string(),
        ];
        let other = self.layer.as_ref() != Some(&block.id);
        if other {
            self.layer = Some(block.id.clone());
        }
        for ((field, value), (_, label)) in self.fields.iter_mut().zip(shown).zip(TYPED) {
            let typing = ui.memory(|memory| memory.has_focus(field_id(&block.id, label)));
            if other || (free && !typing) {
                *field = value;
            }
        }
    }
}

/// Un champ tapé de la grille, nommé `id`, son libellé `label` en retrait ;
/// vrai s'il vient d'être validé d'Entrée, ce que seul `free` permet. Hors
/// de `free`, le champ qui tient le clavier reste actif, et Entrée n'y est
/// pas la touche qui le rend : il ne perd ni le clavier ni ce qu'on y a
/// tapé. Les bornes d'une réplique se tapent de même (`cue.rs`).
pub(super) fn typed_field(
    ui: &mut Ui,
    (id, label): (Id, &str),
    value: &mut String,
    free: bool,
) -> bool {
    let named = column::label(ui, label);
    let typing = ui.memory(|memory| memory.has_focus(id));
    let edit = TextEdit::singleline(value)
        .id(id)
        .return_key(free.then_some(ENTER))
        .desired_width(ui.available_width())
        .min_size(vec2(FIELD, 0.0));
    let response = ui.add_enabled(free || typing, edit).labelled_by(named.id);
    ui.end_row();
    response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter))
}

/// L'identifiant du champ `label` du calque `layer`, le même d'une image à
/// l'autre : c'est lui qui dit qu'un champ a le clavier, et sous lui
/// qu'egui range son historique d'annulation.
fn field_id(layer: &ItemId, label: &str) -> Id {
    Id::new(("calque", layer, label))
}
