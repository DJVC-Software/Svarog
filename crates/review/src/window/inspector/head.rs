//! L'en-tête de l'inspecteur (SV-466) : le nom de ce qui est choisi, puis
//! sa piste et son instant en retrait, le même pour un clip, une
//! transition ou un titre.
//!
//! **Un nom trop long s'abrège** (guide de design, principe 5) : un titre
//! de plusieurs lignes n'en montre que la première, suivie de « … », et un
//! nom plus large que le panneau s'arrête sur « … » ; le survol donne le
//! texte entier.

use std::borrow::Cow;

use egui::{Label, RichText, Ui};

use super::super::style::MUTED;

/// Le nom `name` en tête, abrégé, et `under` dessous en retrait.
pub(super) fn show(ui: &mut Ui, name: &str, under: &str) {
    let short = abridged(name);
    let shown = ui.add(Label::new(RichText::new(short.as_ref()).size(16.0).strong()).truncate());
    if short != name {
        let _ = shown.on_hover_text(name);
    }
    ui.label(RichText::new(under).color(MUTED));
    ui.add_space(10.0);
}

/// La première ligne de `name`, suivie de « … » s'il en a d'autres.
fn abridged(name: &str) -> Cow<'_, str> {
    let trimmed = name.trim();
    match trimmed.split_once('\n') {
        Some((first, _)) => Cow::Owned(format!("{}…", first.trim_end())),
        None => Cow::Borrowed(trimmed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_of_several_lines_is_named_by_its_first_line() {
        assert_eq!(abridged("Bienvenue\nà Svarog"), "Bienvenue…");
    }

    #[test]
    fn a_name_of_one_line_is_kept_whole() {
        assert_eq!(abridged("plan2.mp4"), "plan2.mp4");
    }
}
