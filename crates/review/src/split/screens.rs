//! Les écrans branchés, que le binaire lit du système au lancement : une
//! fenêtre gardée sur un écran débranché depuis s'ouvrirait hors de vue.
//! Sans liste (épreuves, système qui ne la donne pas), la position gardée
//! est prise telle quelle.

use egui::{Pos2, Rect, Vec2, pos2, vec2};

/// La hauteur, en points, de la bande haute d'une fenêtre qui doit être
/// sur un écran : sa barre de titre, par où on la saisit.
const GRIP: f32 = 32.0;
/// La part de cette bande, en points de large, qui suffit à la saisir.
const HOLD: f32 = 96.0;

/// Les écrans, en points du bureau, et celui que le système dit principal.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Screens {
    all: Vec<Rect>,
    primary: Option<Rect>,
}

impl Screens {
    /// Les écrans `all`, dont `primary` est le principal s'il est connu.
    #[must_use]
    pub const fn new(all: Vec<Rect>, primary: Option<Rect>) -> Self {
        Self { all, primary }
    }

    /// Où ouvrir une fenêtre de `size` gardée en `at` : là, si sa barre de
    /// titre se saisit sur un écran branché ; sinon au centre de l'écran
    /// principal. `None` laisse le système la placer.
    #[must_use]
    pub(crate) fn place(&self, at: Option<Pos2>, size: Vec2) -> Option<Pos2> {
        let at = at?;
        if self.all.is_empty() || self.reaches(at, size) {
            return Some(at);
        }
        let home = self.primary.or_else(|| self.all.first().copied())?;
        let free = (home.size() - size).max(Vec2::ZERO);
        Some(home.min + free / 2.0)
    }

    /// Vrai si la barre de titre d'une fenêtre de `size` en `at` montre
    /// assez d'elle sur un des écrans.
    fn reaches(&self, at: Pos2, size: Vec2) -> bool {
        let grip = Rect::from_min_size(at, vec2(size.x, GRIP));
        self.all.iter().any(|screen| {
            let seen = grip.intersect(*screen);
            seen.is_positive() && seen.width() >= HOLD.min(size.x) && seen.height() >= GRIP / 2.0
        })
    }
}

/// L'écran de `origin` et `size`, en pixels physiques, à l'échelle
/// `scale` : ce que le système rend, en points d'egui.
#[must_use]
#[expect(
    clippy::cast_precision_loss,
    reason = "un écran mesure moins de 2^24 pixels : la valeur est exacte"
)]
pub fn screen(origin: [i32; 2], size: [u32; 2], scale: f32) -> Rect {
    let scale = if scale > 0.0 { scale } else { 1.0 };
    let min = pos2(origin[0] as f32, origin[1] as f32) / scale;
    Rect::from_min_size(min, vec2(size[0] as f32, size[1] as f32) / scale)
}
