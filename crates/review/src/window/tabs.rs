//! Les onglets du panneau de gauche : Médias, Bibliothèque si le binaire
//! en a donné une (SV-390), Générer s'il a prêté ses fournisseurs
//! (SV-472), Texte (SV-426), Transitions (SV-444),
//! Extensions s'il en a lancé (SV-408), Contrôle (SV-450), et l'onglet
//! que chaque extension déclare (SV-498). Un seul est
//! ouvert ; chacun tient son drapeau, que l'onglet cliqué allume et que
//! les autres éteignent.
//!
//! **Autant de lignes qu'il en faut, pas une de plus** (SV-506). Sur une
//! ligne qui défilait (SV-439), l'onglet d'une extension poussait Médias
//! et Textes hors de la vue. Passés à la ligne au fil de la largeur, les
//! onglets laissaient Contrôle seul sous les autres. Ils se rangent donc
//! en lignes égales : le moins de lignes où chacun tient, puis le moins
//! d'onglets par ligne qui garde ce compte. Six onglets font deux lignes
//! de trois, et ceux des extensions, venus en dernier, finissent la
//! seconde. Un titre plus large que le panneau s'abrège avec « … », entier
//! au survol.

#[cfg(test)]
mod tests;

use std::ops::Range;

use egui::{Button, RichText, TextStyle, TextWrapMode, Ui, WidgetText, vec2};

use super::checks::CHECKS;
use super::extensions::panel::EXTENSIONS;
use super::forge::GENERATE;
use super::lettering::TEXT;
use super::shapes::SHAPES;
use super::shelves::LIBRARY;

/// Le titre de l'onglet des médias du projet.
const MEDIA: &str = "Médias";

/// L'écart entre deux onglets, en largeur comme d'une ligne à l'autre.
const GAP: f32 = 4.0;
/// La marge d'un titre dans son onglet, de chaque côté.
const PADDING: f32 = 5.0;

/// Le rang du premier onglet qu'une extension déclare (SV-498) : celui
/// de l'extension de rang `i` est `PAGES + i`.
const PAGES: usize = 100;

/// Les onglets des extensions : Extensions, et celui que chaque extension
/// déclare, par son rang et son titre (SV-498).
pub(super) struct Lab<'a> {
    pub(super) open: &'a mut bool,
    pub(super) page: &'a mut Option<usize>,
    pub(super) pages: Vec<(usize, String)>,
}

/// Les drapeaux des onglets ; `None` pour un onglet absent.
pub(super) struct Tabs<'a> {
    pub(super) library: Option<&'a mut bool>,
    pub(super) forge: Option<&'a mut bool>,
    pub(super) text: &'a mut bool,
    pub(super) shapes: &'a mut bool,
    pub(super) checks: &'a mut bool,
    pub(super) lab: Option<Lab<'a>>,
}

/// Les onglets de `tabs` en lignes égales, et l'onglet cliqué ouvert.
pub(super) fn show(ui: &mut Ui, tabs: Tabs<'_>) {
    let current = current(&tabs);
    let Tabs {
        mut library,
        mut forge,
        text,
        shapes,
        checks,
        mut lab,
    } = tabs;
    let mut titles = vec![(0, MEDIA)];
    if library.is_some() {
        titles.push((1, LIBRARY));
    }
    if forge.is_some() {
        titles.push((6, GENERATE));
    }
    titles.extend([(2, TEXT), (4, SHAPES), (5, CHECKS)]);
    if let Some(lab) = &lab {
        titles.push((3, EXTENSIONS));
        let pages = lab.pages.iter();
        titles.extend(pages.map(|(index, title)| (PAGES + index, title.as_str())));
    }
    if let Some(rank) = row(ui, &titles, current) {
        *text = rank == 2;
        *shapes = rank == 4;
        *checks = rank == 5;
        for (open, own) in [(library.as_mut(), 1), (forge.as_mut(), 6)] {
            if let Some(open) = open {
                **open = rank == own;
            }
        }
        if let Some(lab) = lab.as_mut() {
            *lab.open = rank == 3;
            *lab.page = rank.checked_sub(PAGES);
        }
    }
    ui.separator();
}

/// Les onglets en lignes égales qui tiennent dans le panneau ; le rang
/// de l'onglet cliqué.
fn row(ui: &mut Ui, titles: &[(usize, &str)], current: usize) -> Option<usize> {
    let mut clicked = None;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(GAP, GAP);
        ui.spacing_mut().button_padding.x = PADDING;
        let room = ui.available_width();
        let widths: Vec<f32> = titles.iter().map(|(_, title)| width(ui, title)).collect();
        for line in lines(&widths, room) {
            ui.horizontal(|ui| {
                for ((rank, title), wide) in titles[line.clone()].iter().zip(&widths[line]) {
                    let tab = Button::selectable(current == *rank, label(title)).truncate();
                    let tab = ui.add(tab);
                    let tab = if *wide > room {
                        tab.on_hover_text(*title)
                    } else {
                        tab
                    };
                    if tab.clicked() {
                        clicked = Some(*rank);
                    }
                }
            });
        }
    });
    clicked
}

/// Le titre d'un onglet, tel qu'il se lit.
fn label(title: &str) -> RichText {
    RichText::new(title).size(12.5).strong()
}

/// La largeur de l'onglet `title`, marges comprises.
fn width(ui: &Ui, title: &str) -> f32 {
    let text = WidgetText::from(label(title));
    let galley = text.into_galley(
        ui,
        Some(TextWrapMode::Extend),
        f32::INFINITY,
        TextStyle::Button,
    );
    galley.size().x + 2.0 * PADDING
}

/// Les onglets de largeurs `widths` rangés en lignes de `room` : le moins
/// de lignes possible, puis le moins d'onglets par ligne qui n'en ajoute
/// aucune.
fn lines(widths: &[f32], room: f32) -> Vec<Range<usize>> {
    let fewest = pack(widths, room, widths.len()).len();
    (1..=widths.len())
        .map(|most| pack(widths, room, most))
        .find(|lines| lines.len() <= fewest)
        .unwrap_or_default()
}

/// Les onglets de largeurs `widths` posés de gauche à droite, `most` par
/// ligne au plus, une ligne neuve dès que le suivant ne tient plus dans
/// `room`. Un onglet seul sur sa ligne y tient toujours : il s'abrège.
fn pack(widths: &[f32], room: f32, most: usize) -> Vec<Range<usize>> {
    let mut lines = Vec::new();
    let (mut start, mut used) = (0, 0.0);
    for (index, wide) in widths.iter().enumerate() {
        // Un demi-point de marge : une largeur mesurée égale à la place
        // ne doit pas passer à la ligne par un arrondi.
        let full = used + GAP + wide > room + 0.5 || index - start == most;
        if index > start && full {
            lines.push(start..index);
            (start, used) = (index, 0.0);
        }
        used = if index == start {
            *wide
        } else {
            used + GAP + wide
        };
    }
    if start < widths.len() {
        lines.push(start..widths.len());
    }
    lines
}

/// Le rang de l'onglet ouvert.
fn current(tabs: &Tabs<'_>) -> usize {
    let flag = |flag: &Option<&mut bool>| flag.as_deref().copied().unwrap_or(false);
    let page = tabs.lab.as_ref().and_then(|lab| *lab.page);
    let lab = tabs.lab.as_ref().is_some_and(|lab| *lab.open);
    if let Some(index) = page {
        PAGES + index
    } else if *tabs.checks {
        5
    } else if *tabs.text {
        2
    } else if *tabs.shapes {
        4
    } else if lab {
        3
    } else if flag(&tabs.forge) {
        6
    } else {
        usize::from(flag(&tabs.library))
    }
}
