//! La publication de la vue Publier (SV-372, SV-409) : le genre, les fichiers
//! (déposés sur la fenêtre, ou leur chemin écrit), la légende, l'heure,
//! la case « Généré par IA », et Publier.

use egui::{Checkbox, RichText, TextEdit, Ui};

use super::Accounts;
use crate::connector::Keychain;
use crate::picker::Pick;
use crate::publish::{CAPTION_MAX, Kind};
use crate::window::style;

/// La carte.
pub(super) fn show(ui: &mut Ui, accounts: &mut Accounts, keys: &Keychain) {
    style::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        style::heading(ui, "Nouvelle publication");
        kinds(ui, accounts);
        ui.add_space(8.0);
        files(ui, accounts);
        ui.add_space(8.0);
        caption(ui, accounts);
        ui.add_space(8.0);
        when(ui, accounts);
        ui.add_space(8.0);
        let form = &mut accounts.form;
        ui.add(Checkbox::new(&mut form.ai, "Généré par IA"));
        ui.add_space(8.0);
        let chosen = form.chosen.len();
        let label = format!(
            "Publier sur {chosen} compte{}",
            if chosen > 1 { "s" } else { "" }
        );
        let idle = accounts.sending.is_none() && !accounts.consent.waiting();
        if ui.add_enabled(idle, style::primary(label)).clicked() {
            accounts.publish(keys);
        }
        if super::consent::ask(ui, accounts) {
            accounts.publish(keys);
        }
    });
}

/// Le genre du post.
fn kinds(ui: &mut Ui, accounts: &mut Accounts) {
    ui.horizontal(|ui| {
        for kind in Kind::ALL {
            let selected = accounts.form.kind == kind;
            if ui.selectable_label(selected, kind.label()).clicked() {
                accounts.form.kind = kind;
            }
        }
    });
}

/// Les fichiers, dans l'ordre du carrousel, et de quoi en ajouter.
fn files(ui: &mut Ui, accounts: &mut Accounts) {
    let form = &mut accounts.form;
    let mut removed = None;
    for (index, file) in form.files.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(file.display().to_string());
            if ui
                .small_button(format!("Retirer le fichier {}", index + 1))
                .clicked()
            {
                removed = Some(index);
            }
        });
    }
    if let Some(index) = removed {
        form.files.remove(index);
    }
    ui.horizontal(|ui| {
        let field = TextEdit::singleline(&mut form.path)
            .hint_text("Chemin d'un fichier, ou dépose-le sur la fenêtre")
            .desired_width(420.0);
        ui.add(field);
        if ui.button("Ajouter le fichier").clicked() {
            form.add_path();
        }
        let free = !form.picker.open();
        if ui
            .add_enabled(free, egui::Button::new("Parcourir…"))
            .clicked()
        {
            form.picker.ask(Pick::Media, Pick::Media, ui.ctx());
        }
    });
}

/// La légende, et ce qu'il en reste.
fn caption(ui: &mut Ui, accounts: &mut Accounts) {
    let form = &mut accounts.form;
    let field = TextEdit::multiline(&mut form.caption)
        .hint_text("Légende")
        .desired_rows(4)
        .desired_width(f32::INFINITY);
    ui.add(field);
    let used = form.caption.chars().count();
    let color = if used > CAPTION_MAX {
        style::TOLD
    } else {
        style::MUTED
    };
    ui.label(RichText::new(format!("{used} / {CAPTION_MAX}")).color(color));
}

/// Tout de suite, ou à l'heure de Paris dite.
fn when(ui: &mut Ui, accounts: &mut Accounts) {
    let form = &mut accounts.form;
    ui.horizontal(|ui| {
        if ui.selectable_label(!form.later, "Tout de suite").clicked() {
            form.later = false;
        }
        if ui.selectable_label(form.later, "À l'heure dite").clicked() {
            form.later = true;
        }
        if form.later {
            ui.add(
                TextEdit::singleline(&mut form.date)
                    .hint_text("JJ/MM/AAAA")
                    .desired_width(96.0),
            );
            ui.add(
                TextEdit::singleline(&mut form.time)
                    .hint_text("HH:MM")
                    .desired_width(56.0),
            );
            ui.label(RichText::new("heure de Paris").color(style::MUTED));
        }
    });
}
