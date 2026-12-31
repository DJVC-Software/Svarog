//! « À propos de Svarog » (SV-418) : la version et la licence, dans un
//! panneau flottant que la commande ouvre et que sa croix referme. Ouvert
//! ou non se garde dans la mémoire d'egui, comme l'aide (`help.rs`).

use egui::{Align2, Context, Id, RichText, Window};

use crate::window::style::{HEADING, MUTED};

/// Ouvre le panneau s'il est fermé, et le ferme sinon.
pub(crate) fn toggle(ctx: &Context) {
    ctx.data_mut(|data| {
        let open = data.get_temp_mut_or(id(), false);
        *open = !*open;
    });
}

/// Le panneau, s'il est ouvert.
pub(crate) fn about(ctx: &Context) {
    let mut open = ctx.data(|data| data.get_temp(id()).unwrap_or(false));
    if !open {
        return;
    }
    Window::new("À propos de Svarog")
        .open(&mut open)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.label(RichText::new("Svarog").size(HEADING).strong());
            let version = concat!("Version ", env!("CARGO_PKG_VERSION"));
            ui.label(RichText::new(version).color(MUTED));
            ui.add_space(8.0);
            ui.label("Logiciel libre, sous licence GPL-3.0 ou ultérieure.");
            ui.label(RichText::new("Montage vidéo mené par un agent.").color(MUTED));
        });
    ctx.data_mut(|data| data.insert_temp(id(), open));
}

/// L'identifiant sous lequel la mémoire d'egui garde le panneau ouvert.
fn id() -> Id {
    Id::new("à propos de Svarog")
}
