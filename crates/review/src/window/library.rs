//! Le panneau des médias, à gauche de l'écran (SV-349) : une ligne par
//! média du projet, son nom et sa durée, lue par la lecture qui assemble
//! la scène, sans appel de plus. Un média choisi d'un clic se fait décrire
//! par `media_info` : son conteneur, sa durée, et chacun de ses flux.
//!
//! **Un choix est un appel.** Le média ne passe pour choisi qu'une fois sa
//! description partie (`window.rs`) : un clic pendant un appel en vol ne
//! part pas, et ne laisse pas montrer comme choisi un média dont la
//! description ne viendra pas. Un média sans nom de fichier se nomme par
//! son identifiant, comme son clip sur la timeline.
//!
//! **Chaque ligne a sa vignette, sa nature et sa durée** (SV-410,
//! `row.rs`), et un champ de recherche filtre la liste par nom, comme le
//! panneau Projet de Premiere ou les médias de `CapCut`.
//!
//! **Une ligne se glisse sur une piste** (SV-350) : un appui que egui
//! décide glissé y prend le média, que la main porte jusqu'à la timeline
//! (`grip/carry.rs`). Ni le port ni le dépôt ne le décrivent : seul un clic
//! le fait.

mod made;
mod row;

use egui::{
    Align, Grid, Id, Layout, Pos2, RichText, ScrollArea, Sense, Stroke, TextEdit, Ui, vec2,
};

use super::Ask;
use super::bar::rate;
use super::grip::Hand;
use super::style::{self, MUTED};
use super::timeline::labeled;
use crate::album::Album;
use crate::domain::{Desk, Medium, Probe, Stream};

/// Le bouton qui ouvre le sélecteur (SV-387).
pub(super) const IMPORT: &str = "Importer…";
/// L'invite du champ de recherche.
pub(super) const SEARCH: &str = "Rechercher un média";

/// Ce que le panneau lit de l'écran : la scène de `desk`, le média que la
/// fenêtre a fait décrire en dernier, et l'album des vignettes (SV-395).
pub(super) struct Catalog<'a> {
    pub(super) desk: &'a Desk,
    pub(super) chosen: Option<&'a str>,
    pub(super) album: &'a Album,
}

/// Le même panneau sous l'onglet qui le titre déjà (SV-390) : le nombre de
/// médias du projet à la place du titre.
pub(super) fn untitled(ui: &mut Ui, catalog: &Catalog<'_>, hand: &mut Hand) -> Option<Ask> {
    let count = catalog.desk.scene().facts().media.len();
    let import = ui
        .horizontal(|ui| {
            let told = if count == 1 {
                "1 média au projet".to_owned()
            } else {
                format!("{count} médias au projet")
            };
            ui.label(RichText::new(told).color(MUTED));
            import_button(ui)
        })
        .inner;
    listing(ui, catalog, hand).or_else(|| import.then_some(Ask::Import))
}

/// `Importer…`, au bord droit de sa rangée ; vrai s'il est cliqué.
fn import_button(ui: &mut Ui) -> bool {
    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
        ui.small_button(IMPORT)
            .on_hover_text("Ajouter une vidéo, un son ou une image au projet")
            .clicked()
    })
    .inner
}

/// La recherche, la liste des médias qu'elle garde, puis la description
/// du média choisi.
fn listing(ui: &mut Ui, catalog: &Catalog<'_>, hand: &mut Hand) -> Option<Ask> {
    let wanted = search(ui);
    let media: Vec<&Medium> = catalog
        .desk
        .scene()
        .facts()
        .media
        .iter()
        .filter(|medium| matches(medium, &wanted))
        .collect();
    let asked = ScrollArea::vertical()
        .id_salt("medias")
        .max_height(ui.available_height() * 0.6)
        .show(ui, |ui| rows(ui, &media, catalog, hand))
        .inner;
    let described = catalog
        .desk
        .described()
        .filter(|it| Some(it.media.as_str()) == catalog.chosen);
    if let Some(described) = described {
        ui.separator();
        probe(ui, &described.probe);
    }
    asked
}

/// Le champ de recherche, son texte gardé par la mémoire d'egui d'une
/// image à l'autre ; ce qu'il cherche, en minuscules.
fn search(ui: &mut Ui) -> String {
    let id = Id::new("medias-recherche");
    let mut typed: String = ui.data(|data| data.get_temp(id)).unwrap_or_default();
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let (place, _) = ui.allocate_exact_size(vec2(16.0, 18.0), Sense::hover());
        magnifier(ui, place.center());
        let named = labeled(ui, id.with("loupe"), place, SEARCH);
        let field = TextEdit::singleline(&mut typed)
            .hint_text("Rechercher")
            .desired_width(f32::INFINITY);
        if ui.add(field).labelled_by(named.id).changed() {
            ui.data_mut(|data| data.insert_temp(id, typed.clone()));
        }
    });
    ui.add_space(6.0);
    typed.trim().to_lowercase()
}

/// Une loupe centrée en `at`.
fn magnifier(ui: &Ui, at: Pos2) {
    let line = Stroke::new(1.5, MUTED);
    let lens = at + vec2(-1.5, -1.5);
    ui.painter().circle_stroke(lens, 4.5, line);
    ui.painter()
        .line_segment([lens + vec2(3.2, 3.2), lens + vec2(7.0, 7.0)], line);
}

/// Vrai si le nom de `medium` contient `wanted`, déjà en minuscules.
fn matches(medium: &Medium, wanted: &str) -> bool {
    let name = medium.name.as_deref().unwrap_or(&medium.id);
    wanted.is_empty() || name.to_lowercase().contains(wanted)
}

/// Une ligne par média ; le média qu'un clic vient de choisir. Une ligne
/// glissée donne son média à `hand`.
fn rows(ui: &mut Ui, media: &[&Medium], catalog: &Catalog<'_>, hand: &mut Hand) -> Option<Ask> {
    if media.is_empty() {
        ui.label(RichText::new("Aucun média").color(MUTED));
    }
    let mut asked = None;
    // Une grille d'une colonne, comme avant : posées à même la zone qui
    // défile, les lignes prenaient au champ de la langue des sous-titres le
    // texte tapé (épreuves `corrections` et `fields`).
    Grid::new("catalogue")
        .num_columns(1)
        .spacing([0.0, 2.0])
        .show(ui, |ui| {
            for medium in media {
                let picked = catalog.chosen == Some(medium.id.as_str());
                let row = row::show(ui, medium, picked, catalog.album);
                if row.drag_started() {
                    hand.carry(&medium.id);
                }
                if row.clicked() && !picked {
                    asked = Some(Ask::Describe(medium.id.clone()));
                }
                ui.end_row();
            }
        });
    asked
}

/// Ce que la sonde a dit d'un média, un champ par ligne.
fn probe(ui: &mut Ui, probe: &Probe) {
    Grid::new("sonde")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            style::field(ui, "Conteneur", &probe.container);
            style::field(ui, "Durée", &probe.duration.to_string());
            for stream in &probe.streams {
                let (kind, value) = stream_row(stream);
                style::field(ui, kind, &value);
            }
        });
}

/// Le libellé d'un flux et ce qu'il porte.
fn stream_row(stream: &Stream) -> (&'static str, String) {
    match stream {
        Stream::Video {
            codec,
            width,
            height,
            frame_rate,
        } => (
            "Vidéo",
            format!("{codec} · {width} × {height} · {}", rate(*frame_rate)),
        ),
        Stream::Audio {
            codec,
            sample_rate,
            channels,
        } => (
            "Audio",
            format!("{codec} · {sample_rate} Hz · {}", channels_of(*channels)),
        ),
        Stream::Subtitle { codec } => ("Sous-titres", codec.clone()),
    }
}

/// Un nombre de canaux, au singulier pour un seul.
fn channels_of(count: u8) -> String {
    if count == 1 {
        "1 canal".to_owned()
    } else {
        format!("{count} canaux")
    }
}
