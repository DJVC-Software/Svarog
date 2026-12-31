//! Les onglets du panneau de gauche à sa largeur minimale (SV-506) :
//! avec un, deux ou trois onglets d'extension, chacun reste entier dans le
//! panneau, sans défilement, et s'ouvre d'un clic.

use egui::{Panel, Rect, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::super::panes::SOURCES_MIN;
use super::super::style;
use super::{Lab, Tabs};
use crate::font::{FontError, SystemFont};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Les titres d'onglets que des extensions déclarent, dans l'ordre.
const PAGES: [&str; 3] = ["Plans", "Rythme", "Chapitres"];
/// Les onglets de la fenêtre, tous présents.
const TITLES: [&str; 7] = [
    "Médias",
    "Bibliothèque",
    "Générer",
    "Textes",
    "Transitions",
    "Contrôle",
    "Extensions",
];

/// Les drapeaux des onglets, tous présents, et le panneau dessiné.
#[derive(Default)]
struct Flags {
    /// Bibliothèque, Générer, Textes, Transitions, Contrôle, Extensions.
    raised: [bool; 6],
    page: Option<usize>,
    pages: usize,
    panel: Option<Rect>,
    /// La largeur de chaque titre entier, mesurée dans la police du
    /// panneau.
    natural: Vec<(String, f32)>,
}

impl Flags {
    /// Le titre de l'onglet ouvert.
    fn open(&self) -> &'static str {
        let page = self.page.and_then(|index| PAGES.get(index).copied());
        // Les drapeaux suivent les onglets de `TITLES`, Médias excepté.
        let mut flags = self.raised.iter().zip(&TITLES[1..]);
        let flagged = flags.find(|(on, _)| **on).map(|(_, title)| *title);
        page.or(flagged).unwrap_or("Médias")
    }
}

/// Les sources à leur largeur minimale, avec `pages` onglets d'extension,
/// dans la police du poste.
fn shown(pages: usize) -> Result<Harness<'static, Flags>, FontError> {
    let flags = Flags {
        pages,
        ..Flags::default()
    };
    let mut harness = Harness::builder()
        .with_size(vec2(1280.0, 720.0))
        .build_ui_state(draw, flags);
    // Sans police, egui ne mesure aucun glyphe : tout tiendrait.
    crate::apply(&harness.ctx, SystemFont::detect()?);
    harness.run();
    Ok(harness)
}

/// Le panneau et ses onglets, comme la fenêtre les pose.
fn draw(ui: &mut egui::Ui, flags: &mut Flags) {
    let panel = Panel::left("medias")
        .frame(style::side())
        .exact_size(SOURCES_MIN);
    let rect = panel.show(ui, |ui| {
        let pages = PAGES[..flags.pages].iter();
        let [library, forge, text, shapes, checks, lab] = &mut flags.raised;
        let tabs = Tabs {
            library: Some(library),
            forge: Some(forge),
            text,
            shapes,
            checks,
            lab: Some(Lab {
                open: lab,
                page: &mut flags.page,
                pages: pages.map(|title| (*title).to_owned()).enumerate().collect(),
            }),
        };
        super::show(ui, tabs);
        let titles = TITLES.iter().chain(&PAGES);
        let measured = titles.map(|title| ((*title).to_owned(), super::width(ui, title)));
        flags.natural = measured.collect();
    });
    flags.panel = Some(rect.response.rect);
}

/// Chaque onglet entier dans le panneau, puis ouvert d'un clic.
fn every_tab_is_seen_and_opens(pages: usize) -> TestResult {
    let mut harness = shown(pages)?;
    let mut titles = TITLES.to_vec();
    titles.extend(&PAGES[..pages]);
    let panel = harness.state().panel.ok_or("panneau non dessiné")?;
    assert!(panel.width() <= SOURCES_MIN + 1.0, "{panel:?}");
    for title in titles {
        let tab = harness.get_by_label(title);
        let rect = tab.rect();
        let natural = harness
            .state()
            .natural
            .iter()
            .find(|(named, _)| named == title);
        let natural = natural.map_or(f32::INFINITY, |(_, width)| *width);
        // Un onglet qui n'est pas choisi n'a pas de cadre : il perd le
        // point du trait de chaque côté, jamais plus.
        assert!(
            panel.contains_rect(rect) && rect.width() + 2.5 >= natural,
            "« {title} » coupé ou hors du panneau : {rect:?} dans {panel:?}, {natural}"
        );
        tab.click();
        harness.run();
        assert_eq!(
            harness.state().open(),
            title,
            "{pages} onglet(s) d'extension"
        );
    }
    Ok(())
}

/// LE CRITÈRE, avec un onglet d'extension : la rangée ne défile plus, et
/// Médias comme Textes restent à portée de clic.
///
/// La mutation qu'il tue : la ligne unique qui défile, où Médias sort du
/// panneau dès qu'un onglet d'extension s'ajoute.
#[test]
fn with_one_extension_tab_every_tab_is_seen_and_opens() -> TestResult {
    every_tab_is_seen_and_opens(1)
}

#[test]
fn with_two_extension_tabs_every_tab_is_seen_and_opens() -> TestResult {
    every_tab_is_seen_and_opens(2)
}

#[test]
fn with_three_extension_tabs_every_tab_is_seen_and_opens() -> TestResult {
    every_tab_is_seen_and_opens(3)
}

/// Les lignes sont égales : six onglets qui ne tiennent pas sur une ligne
/// en font deux de trois, jamais cinq et un seul.
#[test]
fn tabs_that_do_not_fit_on_one_line_are_shared_evenly() {
    let lines = super::lines(&[50.0; 6], 300.0);
    assert_eq!(lines, [0..3, 3..6]);
}

/// Un onglet plus large que le panneau a sa ligne à lui, et les autres la
/// leur.
#[test]
fn a_tab_wider_than_the_panel_has_its_own_line() {
    let lines = super::lines(&[40.0, 400.0, 40.0], 176.0);
    assert_eq!(lines, [0..1, 1..2, 2..3]);
}
