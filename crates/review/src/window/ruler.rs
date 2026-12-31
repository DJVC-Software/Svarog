//! La règle : un repère par intervalle rond de secondes, libellé de son
//! instant tel que le domaine l'écrit, `HH:MM:SS.mmm`, la forme des
//! `*_display` du serveur.
//!
//! L'intervalle est le plus court qui laisse [`GAP`] pixels entre deux
//! repères, choisi en temps rationnel : la durée que couvrent `GAP` pixels
//! est ce que `Viewport::visible` rend pour cette largeur. Le premier
//! repère est le premier multiple de l'intervalle qui ne précède pas le
//! bord gauche.
//!
//! **La règle porte la tête de lecture.** Un appui sur sa bande, et tant
//! qu'il dure, rend l'écart du pointeur au bord gauche du temps, en pixels
//! entiers ; la vue en fait la trame la plus proche (`timeline.rs`). Aucun
//! appel ne part : la tête de lecture est à la fenêtre, pas au serveur.
//! **Un libellé commence après la tête de lecture posée sur son repère**
//! (SV-466) : collé au repère, celui de l'instant zéro passait sous elle à
//! l'ouverture. Son nœud part toujours du repère.
//!
//! La bande est un nœud de l'arbre sans libellé, un curseur que sa nature
//! distingue ; les repères, posés dessus, ne prennent pas le pointeur.

use egui::{Align2, Color32, Rangef, Rect, Sense, Ui, WidgetInfo, WidgetType, pos2};
use svarog_timeline::{TimeRange, Timecode};

use super::marks::HEAD;
use super::points;
use super::timeline::{Canvas, PAD, RULER, Sight, font, labeled, offset, on_frame};
use crate::domain::{Scene, Viewport};

/// L'écart minimal entre deux repères : la place d'un libellé
/// `00:00:00.000`.
const GAP: u32 = 100;

/// Le plus long intervalle : à un pixel par seconde, le cran le plus loin,
/// [`GAP`] pixels font 100 s.
const LAST: i64 = 120;

/// Les intervalles, en secondes, du plus court au plus long.
const EVERY: [i64; 7] = [1, 2, 5, 10, 30, 60, LAST];

/// La règle dessinée, ses points d'entrée et de sortie (SV-466), et la
/// tête de lecture posée sur l'image qu'un clic
/// ou un glissé y désigne.
pub(super) fn scrub(ui: &Ui, canvas: &Canvas, scene: &Scene, sight: &mut Sight) {
    if let Some(at) = show(ui, canvas).and_then(|x| on_frame(scene, canvas, x)) {
        sight.playhead = at;
    }
    points::show(ui, canvas, sight.points);
}

/// Les repères de l'intervalle visible, dans la bande de la règle ; et,
/// tant qu'un appui y dure, l'écart du pointeur au bord gauche du temps.
fn show(ui: &Ui, canvas: &Canvas) -> Option<i32> {
    let top = canvas.whole.top();
    let band = Rangef::new(top, top + RULER);
    let strip = Rect::from_x_y_ranges(canvas.area.x_range(), band);
    let response = ui.interact(strip, ui.id().with("ruler"), Sense::click_and_drag());
    response.widget_info(|| WidgetInfo::new(WidgetType::Slider));
    if let Some(visible) = canvas.visible {
        show_ticks(ui, canvas, visible, band);
    }
    let held = response.is_pointer_button_down_on() || response.clicked();
    let at = held.then(|| response.interact_pointer_pos()).flatten()?;
    Some(offset(at.x - canvas.area.left()))
}

/// Un repère par multiple de l'intervalle dans `visible`, sur la bande
/// `band`.
fn show_ticks(ui: &Ui, canvas: &Canvas, visible: TimeRange, band: Rangef) {
    let painter = ui.painter_at(canvas.area);
    let strip = Rect::from_x_y_ranges(canvas.area.x_range(), band);
    painter.rect_filled(strip, 0.0, Color32::from_gray(24));
    painter.hline(
        strip.x_range(),
        band.max - 0.5,
        (1.0, Color32::from_gray(52)),
    );
    let color = ui.visuals().weak_text_color();
    let every = Timecode::new(interval(canvas.view), 1).unwrap_or(Timecode::ZERO);
    let span = canvas.view.x_of(every) - canvas.view.x_of(Timecode::ZERO);
    for at in ticks(canvas.view, visible) {
        let x = canvas.x(at);
        // Les repères mineurs, cinq par intervalle, avant chaque repère
        // libellé et après le dernier : la règle se lit entre deux.
        for nth in -4..5_i8 {
            let minor = x + span * f32::from(nth) / 5.0;
            painter.vline(
                minor,
                band.max - 3.0..=band.max,
                (1.0, Color32::from_gray(70)),
            );
        }
        painter.vline(x, band.max - 2.0 * PAD..=band.max, (1.0, color));
        let label = at.to_string();
        let said = painter.text(
            pos2(x + HEAD + PAD, band.min + PAD),
            Align2::LEFT_TOP,
            &label,
            font(),
            color,
        );
        let rect = Rect::from_x_y_ranges(x..=said.right(), band);
        labeled(ui, ui.id().with(("tick", at.num(), at.den())), rect, &label);
    }
}

/// Les multiples de l'intervalle de `view` qui tombent dans `visible`.
fn ticks(view: Viewport, visible: TimeRange) -> impl Iterator<Item = Timecode> {
    let every = interval(view);
    let start = visible.start();
    let end = visible.end();
    // Le premier multiple de `every` secondes qui ne précède pas `start`,
    // n/d s : ⌈n / (d·every)⌉. `d·every` tient dans un i64, d < 2^32 et
    // every ≤ 120.
    let per = i64::from(start.den().get()) * every;
    let first = start.num().div_euclid(per) + i64::from(start.num().rem_euclid(per) != 0);
    (first..)
        .map_while(move |nth| Timecode::new(nth.checked_mul(every)?, 1).ok())
        .take_while(move |at| *at < end)
}

/// Le plus court des intervalles qui couvre au moins [`GAP`] pixels.
fn interval(view: Viewport) -> i64 {
    let Some(least) = view.visible(GAP).map(|span| span.duration()) else {
        return LAST;
    };
    EVERY
        .into_iter()
        .find(|&seconds| Timecode::new(seconds, 1).is_ok_and(|every| every >= least))
        .unwrap_or(LAST)
}
