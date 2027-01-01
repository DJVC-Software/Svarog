//! L'aide des raccourcis (SV-398) : le bouton « ? » de la barre, ou F1,
//! ouvre un panneau flottant qui liste chaque touche de la fenêtre et ce
//! qu'elle fait, par famille ; sa croix, le bouton ou F1 le referment.
//!
//! **Ouvert ou non se garde dans la mémoire d'egui**, sous l'identifiant
//! du panneau, et non dans la fenêtre : rien d'autre ne le lit, et la
//! barre comme le clavier le basculent sans passer par le modèle.
//!
//! **Des mots, pas des flèches dessinées** : la police du système ne
//! garantit pas les glyphes ← et →.

use egui::{Align2, Context, Grid, Id, Key, Modifiers, RichText, Ui, Vec2, Window, vec2};

use super::style::MUTED;

/// Le titre du panneau, et le libellé de son bouton.
pub(super) const TITLE: &str = "Raccourcis";
/// La largeur des trois colonnes de l'aide, en points.
const WIDTH: f32 = 1_280.0;
/// La hauteur de la plus haute, en points.
const HEIGHT: f32 = 680.0;
/// Le libellé du bouton de la barre.
const BUTTON: &str = "?";

/// Chaque famille de raccourcis : son nom, puis chaque touche et ce
/// qu'elle fait.
const SECTIONS: [(&str, &[(&str, &str)]); 9] = [
    (
        "Projet",
        &[
            ("Ctrl+N, Ctrl+O", "Nouveau projet, ouvrir un projet"),
            ("Ctrl+I", "Importer un média"),
            ("Ctrl+E", "Exporter"),
            ("Ctrl+W", "Fermer le projet, revenir à l'accueil"),
            ("Ctrl+Q", "Quitter"),
        ],
    ),
    (
        "Lecture",
        &[
            ("Espace", "Lire ou arrêter"),
            ("L", "Lire ; de nouveau : ×2, ×4, ×8"),
            ("J", "Lire en arrière ; de nouveau : ×2, ×4, ×8"),
            ("K", "Arrêter"),
            ("K+L, K+J", "Une image après, avant"),
            ("Ctrl+L", "Lire en boucle entre l'entrée et la sortie"),
        ],
    ),
    (
        "Tête de lecture",
        &[
            ("Gauche, Droite", "Une trame avant, après"),
            ("Maj+Gauche, Maj+Droite", "Une seconde avant, après"),
            ("Haut, Bas", "Coupe précédente, suivante"),
            ("Maj+Haut, Maj+Bas", "Marqueur précédent, suivant"),
            ("Maj+I, Maj+O", "Point d'entrée, de sortie"),
            ("Début, Fin", "Début, fin de la timeline"),
            ("Clic dans la règle", "Poser la tête de lecture"),
        ],
    ),
    (
        "Timeline",
        &[
            ("+, -", "Zoomer, dézoomer autour de la tête de lecture"),
            ("Ctrl+molette", "Zoomer sous le pointeur"),
            ("Molette", "Défiler"),
            ("Maj+Z", "Ajuster la timeline à la vue"),
        ],
    ),
    (
        "Points d'entrée et de sortie",
        &[
            ("I, O", "Poser l'entrée, la sortie"),
            ("Alt+X", "Effacer les points"),
            ("'", "Extraire entre les points, trou refermé"),
            ("Q", "Retirer de la coupe précédente à la tête"),
            ("W", "Retirer de la tête à la coupe suivante"),
        ],
    ),
    (
        "Sélection",
        &[
            ("Clic", "Choisir un clip"),
            ("Maj+clic, Ctrl+clic", "Ajouter ou retirer un clip"),
            ("Glisser dans le vide", "Choisir les clips d'un rectangle"),
            ("Clic dans le vide", "Ne plus rien choisir"),
            ("Ctrl+A", "Choisir tous les clips"),
            ("D", "Choisir le clip sous la tête de lecture"),
            ("Glisser un clip choisi", "Déplacer toute la sélection"),
            ("Clic droit", "Menu du clip, fondus avec ses voisins"),
            (
                "Clic sur une transition",
                "La choisir : l'inspecteur la montre",
            ),
            ("Clic droit sur une coupe", "Formes de transition courantes"),
        ],
    ),
    (
        "Montage",
        &[
            ("S, Ctrl+B", "Couper le clip choisi, ou toutes les pistes"),
            ("Ctrl+Maj+B", "Couper toutes les pistes"),
            ("Suppr", "Retirer la sélection, trou refermé"),
            ("Maj+Suppr", "Retirer la sélection, trou laissé"),
            ("Ctrl+X", "Copier la sélection, puis la retirer"),
            (
                "Ctrl+C, Ctrl+V",
                "Copier la sélection, la coller à la tête de lecture",
            ),
            ("Ctrl+D", "Dupliquer chaque clip choisi juste après lui"),
            ("Ctrl+Alt+V", "Coller les réglages de l'image copiés"),
            ("Alt+Gauche, Alt+Droite", "Décaler la sélection d'une image"),
            ("Maj+E", "Rouler la coupe la plus proche jusqu'à la tête"),
            (
                "Ctrl+Alt+Gauche, Ctrl+Alt+Droite",
                "Glisser le contenu du clip d'une image",
            ),
            (
                "Alt+virgule, Alt+point",
                "Faire coulisser le clip d'une image entre ses voisins",
            ),
            (
                "Glisser le centre de la coupe de deux clips",
                "Rouler la coupe : l'un s'allonge, l'autre raccourcit",
            ),
            (
                "Glisser à côté de la coupe, dans un clip",
                "Rogner ce clip seul",
            ),
            (
                "Alt+glisser un clip",
                "Glisser son contenu, ses bords en place",
            ),
            (
                "Alt+Maj+glisser un clip",
                "Le faire coulisser entre ses voisins",
            ),
            ("M", "Poser un marqueur"),
            (
                "Ctrl+T",
                "Fondu enchaîné sur la coupe sous la tête de lecture",
            ),
            (
                "Alt+glisser un bord",
                "Régler la durée du fondu de la coupe",
            ),
            ("Échap", "Abandonner le geste en cours"),
            (
                "1 à 9",
                "La vignette de ce numéro d'un panneau d'extension (un angle)",
            ),
        ],
    ),
    (
        "Historique",
        &[
            ("Ctrl+Z", "Annuler"),
            ("Ctrl+Maj+Z, Ctrl+Y", "Rétablir"),
            ("F1, ?", "Cette aide"),
        ],
    ),
    (
        "Fenêtres",
        &[
            ("Clic droit sur un onglet", "L'ouvrir dans sa fenêtre"),
            (
                "Tirer un en-tête dehors",
                "Ouvrir le panneau dans sa fenêtre",
            ),
            ("Échap, dans une fenêtre", "Tout rattacher"),
            (
                "F2, F3, F4",
                "Masquer ou afficher sources, moniteur, inspecteur",
            ),
            ("Double-clic sur un clip", "Rouvrir l'inspecteur masqué"),
        ],
    ),
];

/// Le bouton « ? » de la barre, qui ouvre ou referme l'aide.
pub(super) fn button(ui: &mut Ui) {
    let clicked = ui
        .button(BUTTON)
        .on_hover_text(format!("{TITLE} (F1)"))
        .clicked();
    if clicked {
        toggle(ui.ctx());
    }
}

/// F1 ou ?, hors d'un champ de texte, qui ouvre ou referme l'aide ; puis
/// le panneau, s'il est ouvert.
pub(super) fn show(ctx: &Context) {
    let asked = !ctx.text_edit_focused()
        && ctx.input_mut(|input| {
            input.consume_key(Modifiers::NONE, Key::F1)
                || input.consume_key(Modifiers::NONE, Key::Questionmark)
        });
    if asked {
        toggle(ctx);
    }
    let mut open = ctx.data(|data| data.get_temp(id()).unwrap_or(false));
    if !open {
        return;
    }
    Window::new(TITLE)
        .open(&mut open)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        // Rien n'est coupé (guide § 1) : en petite fenêtre, l'aide défile
        // plutôt que de sortir de l'écran.
        .scroll([true, true])
        .fixed_size(size(ctx))
        .show(ctx, sections);
    ctx.data_mut(|data| data.insert_temp(id(), open));
}

/// La taille de l'aide : celle de ses trois colonnes, au plus 90 % de
/// l'écran en largeur et 80 % en hauteur ; au-delà, elle défile.
fn size(ctx: &Context) -> Vec2 {
    let screen = ctx.content_rect().size();
    vec2(WIDTH.min(screen.x * 0.9), HEIGHT.min(screen.y * 0.8))
}

/// Les familles sur trois colonnes : le projet et la lecture, la timeline
/// et la sélection, le montage et les fenêtres. Sur deux, l'aide passait déjà la hauteur
/// d'un écran de 1080 (SV-466).
fn sections(ui: &mut Ui) {
    let (left, rest) = SECTIONS.split_at(3);
    let (middle, right) = rest.split_at(3);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| column(ui, left));
        ui.add_space(24.0);
        ui.vertical(|ui| column(ui, middle));
        ui.add_space(24.0);
        ui.vertical(|ui| column(ui, right));
    });
}

/// Chaque famille de `sections`, son nom puis ses touches et ce qu'elles
/// font.
fn column(ui: &mut Ui, sections: &[(&str, &[(&str, &str)])]) {
    for (name, rows) in sections {
        ui.label(RichText::new(*name).strong());
        Grid::new(("raccourcis", name))
            .num_columns(2)
            .spacing([16.0, 4.0])
            .min_col_width(120.0)
            .show(ui, |ui| {
                for (keys, action) in *rows {
                    ui.label(RichText::new(*keys).monospace());
                    ui.label(RichText::new(*action).color(MUTED));
                    ui.end_row();
                }
            });
        ui.add_space(6.0);
    }
}

/// Ouvre l'aide fermée, ferme l'ouverte : le bouton, F1, et le menu Aide
/// (SV-418).
pub(super) fn toggle(ctx: &Context) {
    ctx.data_mut(|data| {
        let open = data.get_temp_mut_or(id(), false);
        *open = !*open;
    });
}

/// L'identifiant sous lequel la mémoire d'egui garde l'aide ouverte.
fn id() -> Id {
    Id::new("aide des raccourcis")
}
