//! Ce que la vue montre de la timeline, dans une forme que l'épreuve
//! compare : une [`Drawing`]. La fenêtre la donne par son arbre
//! d'accessibilité et ce qu'elle a peint ([`of_window`]) ; le serveur, par
//! ce que `timeline_inspect` et `media_list` rendent à une autre session
//! (`oracle.rs`).
//!
//! Une abscisse se compte en pixels depuis le repère `00:00:00.000` de la
//! règle, à l'échelle par défaut de la vue, 40 pixels par seconde, sur une
//! vue qui n'a pas défilé : aucun pavé n'y commence avant le bord du temps,
//! et tout libellé posé à sa gauche est le nom d'une piste ; sous lui, le
//! cadenas allumé dit qu'elle est verrouillée (SV-364).

use std::error::Error as StdError;

use egui::accesskit::{Role, Toggled};
use egui::{Color32, Rangef, Shape};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::{Harness, Node};
use svarog_review::Window;

/// Le repère de la règle posé sur l'instant zéro.
const ZERO: &str = "00:00:00.000";

/// La bascule du verrou d'une piste, sous son nom.
const LOCK: &str = "Verrouillée";

/// La timeline telle que la vue la montre.
#[derive(Debug, PartialEq)]
pub struct Drawing {
    /// Les pistes, de haut en bas.
    pub lanes: Vec<Lane>,
    /// Chaque marqueur, son libellé et son abscisse, de gauche à droite.
    pub markers: Vec<(String, f64)>,
}

/// Une piste et ce qu'elle porte.
#[derive(Debug, PartialEq)]
pub struct Lane {
    pub name: String,
    /// Vrai si la piste est verrouillée : le cadenas sous son nom le dit.
    pub locked: bool,
    /// Le rang de sa nature parmi celles des pistes du dessus, la première
    /// rencontrée valant 0 : deux pistes ont le même rang si et seulement
    /// si elles sont de même nature. La fenêtre ne dit la nature que par la
    /// teinte de ses pavés ; ce rang compare ce qu'elle départage, sans
    /// écrire de teinte.
    pub nature: usize,
    /// Chaque clip et chaque calque : son libellé, ses deux bords, par bord
    /// gauche puis par libellé.
    pub blocks: Vec<(String, f64, f64)>,
    /// L'emprise de chaque fondu, de gauche à droite.
    pub fades: Vec<(f64, f64)>,
}

impl Lane {
    /// Range pavés et fondus dans l'ordre qu'une [`Drawing`] compare.
    pub fn sorted(mut self) -> Self {
        self.blocks
            .sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
        self.fades.sort_by(|a, b| a.0.total_cmp(&b.0));
        self
    }
}

impl Drawing {
    /// Chaque abscisse arrondie au centième de pixel.
    ///
    /// Un instant hors de la seconde ronde ne tombe pas sur un pixel :
    /// 151/24 s font 251,666… pixels, que la fenêtre calcule en `f32` depuis
    /// le bord de la vue, et l'oracle en `f64` depuis le repère. Les deux
    /// diffèrent d'un ulp de `f32`, loin du centième ; à 24 i/s et 40
    /// pixels par seconde, toute abscisse est un multiple de 5/3 de pixel,
    /// jamais à mi-chemin de deux centièmes.
    pub fn rounded(mut self) -> Self {
        let round = |x: &mut f64| *x = (*x * 100.0).round() / 100.0;
        for lane in &mut self.lanes {
            for (_, from, to) in &mut lane.blocks {
                round(from);
                round(to);
            }
            for (from, to) in &mut lane.fades {
                round(from);
                round(to);
            }
        }
        for (_, at) in &mut self.markers {
            round(at);
        }
        self
    }
}

/// Le rang de chaque clé parmi les clés distinctes, dans l'ordre où elles
/// se rencontrent.
pub fn ranks<T: PartialEq>(keys: &[T]) -> Vec<usize> {
    let mut seen: Vec<&T> = Vec::new();
    keys.iter()
        .map(|key| {
            seen.iter()
                .position(|known| *known == key)
                .unwrap_or_else(|| {
                    seen.push(key);
                    seen.len() - 1
                })
        })
        .collect()
}

/// Ce que la fenêtre de `harness` montre, qu'il loge la fenêtre seule ou
/// l'accueil qui l'a ouverte (`welcome.rs`).
///
/// Un nom de piste est sous la règle : au-dessus d'elle, à gauche du
/// temps, se lisent le refus d'une écriture et le constat de la fenêtre,
/// qui ne sont pas des pistes.
pub fn of_window<S>(harness: &Harness<'_, S>) -> Result<Drawing, Box<dyn StdError>> {
    let zero = harness.query_by_label(ZERO).ok_or("repère 0 absent")?;
    let origin = zero.rect().left();
    let names = names(harness, origin, zero.rect().bottom());
    let mut lanes = Vec::new();
    let mut fills = Vec::new();
    for name in &names {
        let lane = name.parent().ok_or("piste sans nœud")?;
        let (read, fill) = read_lane(harness, &lane, name, origin)?;
        lanes.push(read);
        fills.push(fill);
    }
    for (lane, nature) in lanes.iter_mut().zip(ranks(&fills)) {
        lane.nature = nature;
    }
    let above = names
        .first()
        .map_or(f32::INFINITY, |name| name.rect().top());
    let band = Rangef::new(zero.rect().bottom(), above);
    let markers = markers(harness, band, origin);
    Ok(Drawing { lanes, markers })
}

/// Le nom de chaque piste, de haut en bas : dans la colonne à gauche de
/// `origin` et sous `below`, le premier libellé de chaque piste. La rangée
/// des sous-titres, sous les pistes, n'en est pas une (SV-354).
fn names<'h, S>(harness: &'h Harness<'_, S>, origin: f32, below: f32) -> Vec<Node<'h>> {
    let mut column: Vec<Node<'_>> = harness
        .query_all_by_role(Role::Label)
        .filter(|node| node.rect().right() <= origin && node.rect().top() >= below)
        .filter(|node| text(node).ok().as_deref() != Some(SUBTITLES))
        .collect();
    column.sort_by(|a, b| a.rect().top().total_cmp(&b.rect().top()));
    let mut seen = Vec::new();
    let mut names = Vec::new();
    for node in column {
        let lane = node.parent().map(|lane| lane.accesskit_node().id());
        if !seen.contains(&lane) {
            seen.push(lane);
            names.push(node);
        }
    }
    names
}

/// La piste dont `name` est le nom, et la teinte de son premier pavé.
fn read_lane<S>(
    harness: &Harness<'_, S>,
    lane: &Node<'_>,
    name: &Node<'_>,
    origin: f32,
) -> Result<(Lane, Color32), Box<dyn StdError>> {
    let from = |x: f32| f64::from(x - origin);
    let named = name.accesskit_node().id();
    let (mut blocks, mut fades, mut under) = (Vec::new(), Vec::new(), Vec::new());
    let (mut fill, mut locked) = (None, false);
    for child in lane.children() {
        let rect = child.rect();
        match child.accesskit_node().role() {
            Role::Label if child.accesskit_node().id() == named => {}
            Role::Label if rect.right() <= origin => under.push(text(&child)?),
            Role::Label => {
                fill = fill.or_else(|| fill_of(harness, rect));
                blocks.push((text(&child)?, from(rect.left()), from(rect.right())));
            }
            Role::Unknown => fades.push((from(rect.left()), from(rect.right()))),
            Role::CheckBox if text(&child)? == LOCK => {
                locked = child.accesskit_node().toggled() == Some(Toggled::True);
            }
            _ => {}
        }
    }
    if !under.is_empty() {
        return Err(format!("sous le nom : {under:?}").into());
    }
    let lane = Lane {
        name: text(name)?,
        locked,
        nature: 0,
        blocks,
        fades,
    };
    let fill = fill.ok_or_else(|| format!("{} : aucun pavé peint", lane.name))?;
    Ok((lane.sorted(), fill))
}

/// La teinte du rectangle que la dernière image a peint en `rect`.
fn fill_of<S>(harness: &Harness<'_, S>, rect: egui::Rect) -> Option<Color32> {
    harness
        .output()
        .shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            Shape::Rect(shape) if shape.rect == rect => Some(shape.fill),
            _ => None,
        })
}

/// Les libellés de la bande `band`, sous la règle et au-dessus des
/// pistes : les marqueurs, de gauche à droite.
fn markers<S>(harness: &Harness<'_, S>, band: Rangef, origin: f32) -> Vec<(String, f64)> {
    let mut markers: Vec<(String, f64)> = harness
        .query_all_by_role(Role::Label)
        .filter(|node| band.contains(node.rect().center().y))
        .filter_map(|node| Some((text(&node).ok()?, f64::from(node.rect().left() - origin))))
        .collect();
    markers.sort_by(|a, b| a.1.total_cmp(&b.1));
    markers
}

/// Ce qu'un nœud nomme, libellé ou valeur.
fn text(node: &Node<'_>) -> Result<String, String> {
    node.accesskit_node()
        .label()
        .or_else(|| node.value())
        .ok_or_else(|| format!("nœud sans texte : {node:?}"))
}

/// Les titres de la barre des menus (SV-418).
const MENUS: [&str; 5] = ["Fichier", "Édition", "Montage", "Affichage", "Aide"];

/// Tout ce que l'arbre nomme, libellé ou valeur, dans l'ordre.
///
/// Sans les `TextRun` : egui en pend un sous chaque libellé, qui en répète
/// le texte glyphe par glyphe — vide ici, faute de police. Sans les titres
/// des menus, les mêmes sur chaque écran (SV-418).
pub fn said(harness: &Harness<'_, Option<Window>>) -> Vec<String> {
    let menu = |node: &Node<'_>| {
        node.accesskit_node().role() == Role::Button
            && text(node).is_ok_and(|label| MENUS.contains(&label.as_str()))
    };
    harness
        .query_all_by(|node| node.role() != Role::TextRun)
        .filter(|node| !menu(node))
        .filter_map(|node| text(&node).ok())
        .collect()
}

/// Les boutons qui ouvrent ceux de la barre, devant lesquels la fenêtre
/// dit ce qu'un appel laisse à dire (SV-349, `window/bar.rs`) : « Exporter »
/// sur une scène montrée, « Relire » sinon (SV-410).
const BUTTONS: [&str; 2] = ["Exporter", "Relire"];

/// Le rang du premier bouton de la barre dans `said`.
fn first_button(said: &[String]) -> Option<usize> {
    said.iter()
        .position(|label| BUTTONS.contains(&label.as_str()))
}

/// Le nom de la rangée des sous-titres (SV-354, `window/captions.rs`).
const SUBTITLES: &str = "Sous-titres";

/// Ce que la barre de `after` dit de plus que celle de `before` : les
/// libellés posés devant ses boutons, au-delà des données du projet que
/// `before` y portait déjà.
pub fn told(before: &[String], after: &[String]) -> Vec<String> {
    let start = first_button(before);
    let end = first_button(after);
    let told = start
        .zip(end)
        .and_then(|(start, end)| after.get(start..end));
    told.map(<[String]>::to_vec).unwrap_or_default()
}

/// L'arbre à partir des boutons de la barre : ce que la fenêtre montre
/// hors de ce qu'un appel laisse à dire et des données du projet.
pub fn from_buttons(said: &[String]) -> &[String] {
    let at = first_button(said);
    at.and_then(|at| said.get(at..)).unwrap_or_default()
}
