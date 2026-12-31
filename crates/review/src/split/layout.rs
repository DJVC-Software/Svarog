//! La disposition gardée : ce qui est détaché, et où. Elle se range dans
//! `onglets.json`, sous `windows`, et se juge à la lecture comme le reste
//! du réglage : une pièce inconnue s'oublie, un doublon aussi, une taille
//! absurde reprend celle par défaut. Un fichier d'avant SV-456 n'a pas
//! de `windows` : tout est rattaché.
//!
//! **Ce qui est masqué** (SV-467) se range à côté, sous `masked` : un
//! panneau du montage que l'on a fermé, ni dans la principale ni dans sa
//! fenêtre. Absent, tout est visible ; une pièce qui ne se masque pas
//! s'oublie.
//!
//! Les nombres sont des points entiers : une fenêtre ne se place pas au
//! demi-point près, et le réglage reste comparable (`Eq`).

use egui::{Pos2, Vec2, vec2};
use serde::{Deserialize, Serialize};

use super::pane::Pane;

/// La plus grande taille, en points, qu'une fenêtre relue garde : au-delà,
/// le fichier a été écrit à la main, ou abîmé.
const LARGEST: i32 = 16_384;

/// `[x, y]` en points entiers, depuis des points d'egui.
#[expect(
    clippy::cast_possible_truncation,
    reason = "une place d'écran tient largement dans un i32, et `as` sature"
)]
pub(crate) fn whole(v: Vec2) -> [i32; 2] {
    [v.x.round() as i32, v.y.round() as i32]
}

/// Des points entiers, en points d'egui.
#[expect(
    clippy::cast_precision_loss,
    reason = "bornées par `LARGEST` à la lecture, ces valeurs sont exactes en f32"
)]
fn points([x, y]: [i32; 2]) -> Vec2 {
    vec2(x as f32, y as f32)
}

/// Une fenêtre détachée : sa pièce, la position de son coin haut gauche
/// (cadre compris) et la taille de son contenu, si elles sont connues.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placement {
    /// Ce que la fenêtre montre.
    pub pane: Pane,
    /// Le coin haut gauche, en points du bureau ; inconnu sous Wayland.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<[i32; 2]>,
    /// La taille du contenu, en points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<[i32; 2]>,
}

impl Placement {
    /// `pane` détaché, sans position ni taille encore connues.
    #[must_use]
    pub const fn new(pane: Pane) -> Self {
        Self {
            pane,
            at: None,
            size: None,
        }
    }

    /// Le coin haut gauche, s'il est connu.
    #[must_use]
    pub(crate) fn corner(&self) -> Option<Pos2> {
        self.at.map(|at| points(at).to_pos2())
    }

    /// La taille du contenu, celle par défaut de sa pièce si elle n'est
    /// pas connue.
    #[must_use]
    pub(crate) fn extent(&self) -> Vec2 {
        self.size.map_or_else(|| self.pane.size(), points)
    }

    /// La position et la taille, relues d'un fichier : celles hors des
    /// bornes s'oublient.
    fn judged(self) -> Self {
        let sane = |[w, h]: [i32; 2]| (1..=LARGEST).contains(&w) && (1..=LARGEST).contains(&h);
        let near = |[x, y]: [i32; 2]| x.abs() <= LARGEST * 4 && y.abs() <= LARGEST * 4;
        Self {
            pane: self.pane,
            at: self.at.filter(|at| near(*at)),
            size: self.size.filter(|size| sane(*size)),
        }
    }
}

/// Les fenêtres détachées, dans l'ordre où elles l'ont été, et les
/// panneaux masqués.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Layout {
    windows: Vec<Placement>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    masked: Vec<Pane>,
}

impl Layout {
    /// La disposition que `value` porte, jugée ; tout rattaché si elle
    /// ne se lit pas.
    #[must_use]
    pub fn read(value: serde_json::Value) -> Self {
        let serde_json::Value::Array(items) = value else {
            return Self::default();
        };
        let mut layout = Self::default();
        let read = items
            .into_iter()
            .filter_map(|item| serde_json::from_value::<Placement>(item).ok());
        for placement in read {
            if !layout.holds(placement.pane) {
                layout.windows.push(placement.judged());
            }
        }
        layout
    }

    /// Les fenêtres détachées.
    #[must_use]
    pub fn windows(&self) -> &[Placement] {
        &self.windows
    }

    /// Les panneaux masqués que `value` porte, jugés : ceux qui ne se
    /// masquent pas, inconnus ou en double s'oublient.
    pub(crate) fn read_masked(&mut self, value: serde_json::Value) {
        let serde_json::Value::Array(items) = value else {
            return;
        };
        let read = items
            .into_iter()
            .filter_map(|item| serde_json::from_value::<Pane>(item).ok());
        for pane in read {
            if pane.maskable() && !self.masks(pane) {
                self.attach(pane);
                self.masked.push(pane);
            }
        }
    }

    /// Vrai si `pane` est masqué.
    #[must_use]
    pub(crate) fn masks(&self, pane: Pane) -> bool {
        self.masked.contains(&pane)
    }

    /// Réaffiche `pane` s'il était masqué ; vrai s'il l'était.
    pub(crate) fn reveal(&mut self, pane: Pane) -> bool {
        let before = self.masked.len();
        self.masked.retain(|masked| *masked != pane);
        self.masked.len() < before
    }

    /// Masque `pane`, rattaché d'abord s'il avait sa fenêtre, ou le
    /// réaffiche s'il l'était ; vrai si quelque chose a changé.
    pub(crate) fn mask(&mut self, pane: Pane) -> bool {
        if self.reveal(pane) {
            return true;
        }
        if !pane.maskable() {
            return false;
        }
        self.attach(pane);
        self.masked.push(pane);
        true
    }

    /// Vrai si `pane` a sa fenêtre.
    #[must_use]
    pub fn holds(&self, pane: Pane) -> bool {
        self.windows.iter().any(|placement| placement.pane == pane)
    }

    /// Détache `pane`, sa fenêtre ouverte en `at` si on le sait ; sans
    /// effet s'il l'est déjà.
    pub(crate) fn detach(&mut self, pane: Pane, at: Option<Pos2>) {
        // Détacher un panneau masqué le montre, dans sa fenêtre.
        self.reveal(pane);
        if self.holds(pane) {
            return;
        }
        let mut placement = Placement::new(pane);
        placement.at = at.map(|at| whole(at.to_vec2()));
        self.windows.push(placement);
    }

    /// Rattache `pane` ; vrai s'il était détaché.
    pub(crate) fn attach(&mut self, pane: Pane) -> bool {
        let before = self.windows.len();
        self.windows.retain(|placement| placement.pane != pane);
        self.windows.len() < before
    }

    /// Rattache tout ; vrai si quelque chose l'était.
    pub(crate) fn attach_all(&mut self) -> bool {
        !std::mem::take(&mut self.windows).is_empty()
    }

    /// Garde ce que la fenêtre de `seen.pane` montre de sa place ; vrai si
    /// elle a bougé ou changé de taille. Une valeur inconnue garde celle
    /// d'avant.
    pub(crate) fn see(&mut self, seen: Placement) -> bool {
        let Some(kept) = self.windows.iter_mut().find(|kept| kept.pane == seen.pane) else {
            return false;
        };
        let next = Placement {
            pane: seen.pane,
            at: seen.at.or(kept.at),
            size: seen.size.or(kept.size),
        };
        let moved = next != *kept;
        *kept = next;
        moved
    }
}
