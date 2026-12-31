//! Le chemin de sortie de l'export (SV-466) : plus long que son champ, il
//! finit par « … » hors édition, et se lit entier au survol.

use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;

use super::export::{click, file, opened};
use super::{Mode, Shown, TestResult};
use crate::SystemFont;
use crate::client::tests::exporting::exporting;

/// La mutation qu'elle tue, dans `window/export/path.rs` : le chemin coupé
/// net au bord du champ, sans rien au survol pour le lire.
#[test]
fn a_long_output_path_is_read_whole_on_hover() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, exporting)?;
    // Sans police, egui ne mesure aucun glyphe et n'abrège rien.
    crate::apply(&shown.harness.ctx, SystemFont::detect()?);
    let folder = "un dossier au nom bien trop long pour tenir dans le panneau d'export";
    let long = file().with_file_name(folder).join("Vidéo de test.mp4");
    let long = long.to_str().ok_or("chemin hors UTF-8")?.to_owned();
    opened(&mut shown, &long)?;
    assert!(shown.harness.query_by_label(&long).is_none());
    // Hors édition : un clic ailleurs rend le focus, et le champ s'abrège.
    click(&mut shown, "Préréglage");
    // egui tait l'infobulle d'un survol qui suit de près un clic.
    shown.harness.run_steps(16);
    let field = shown
        .harness
        .get_by_role_and_label(Role::TextInput, "Fichier")
        .rect();
    shown.harness.hover_at(field.center());
    shown.harness.run_steps(64);
    assert!(
        shown.harness.query_by_label(&long).is_some(),
        "{:?}",
        shown.harness.root()
    );
    Ok(())
}
