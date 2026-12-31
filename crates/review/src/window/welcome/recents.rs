//! Les projets récents de l'accueil (SV-355, SV-415) : une ligne par
//! projet, son affiche (`poster.rs`) ou la forme d'un cadre à sa place, son
//! nom en gros, son dossier abrégé, la date de sa dernière ouverture. Un
//! clic rouvre le projet ; son × le retire de la liste. Un projet dont le
//! fichier manque est grisé, dit « introuvable », et ne s'ouvre pas.
//!
//! **Une recherche au-delà de huit** : la liste en garde davantage, et on
//! ne cherche pas des yeux dans trente lignes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use egui::{
    Align2, Color32, CornerRadius, FontId, Rect, RichText, Sense, Stroke, StrokeKind, TextEdit,
    TextureHandle, TextureOptions, Ui, WidgetInfo, WidgetType, pos2, vec2,
};

use super::{Asked, Welcome, Wish, stem, words};
use crate::domain::{Choice, Recent};
use crate::poster;
use crate::window::style::{BRIGHT, DETAIL, HEADING, HOVER, HOVER_EDGE, IDLE, MUTED, SIDE, TOLD};

/// La hauteur d'une ligne.
const TALL: f32 = 64.0;
/// La case de l'affiche, au rapport 16:9.
const POSTER: [f32; 2] = [96.0, 54.0];
/// L'opacité d'un projet introuvable, grisé (`docs/design/README.md` § 6).
const GREYED: f32 = 0.4;
/// Au-delà, la liste prend un champ de recherche.
const SEARCHED: usize = 8;

/// Les affiches lues, chacune une fois : `None` pour un projet qui n'en a
/// pas.
#[derive(Default)]
pub(super) struct Posters {
    dir: Option<PathBuf>,
    read: HashMap<String, Option<TextureHandle>>,
}

impl std::fmt::Debug for Posters {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Posters")
            .field("dir", &self.dir)
            .field("read", &self.read.len())
            .finish()
    }
}

impl Posters {
    pub(super) fn new(dir: Option<PathBuf>) -> Self {
        Self {
            dir,
            read: HashMap::new(),
        }
    }

    /// L'affiche de `recent`, lue du disque la première fois.
    fn of(&mut self, ui: &Ui, recent: &Recent) -> Option<&TextureHandle> {
        let dir = self.dir.as_deref()?;
        let key = recent.path.as_str();
        self.read
            .entry(key.to_owned())
            .or_insert_with(|| {
                let image = poster::read(dir, &recent.path)?;
                Some(ui.ctx().load_texture(key, image, TextureOptions::LINEAR))
            })
            .as_ref()
    }
}

/// « Projets récents », la recherche s'il le faut, puis les lignes ; ce
/// qu'un clic y demande.
pub(super) fn list(ui: &mut Ui, welcome: &mut Welcome) -> Asked {
    if welcome.recents.is_empty() {
        return None;
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new("Projets récents").size(HEADING).strong());
        let count = welcome.recents.len().to_string();
        ui.label(RichText::new(count).color(MUTED));
        if welcome.recents.len() > SEARCHED {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let field = TextEdit::singleline(&mut welcome.search)
                    .hint_text("Rechercher")
                    .desired_width(220.0);
                ui.add(field);
            });
        }
    });
    ui.add_space(8.0);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let wanted = welcome.search.trim().to_lowercase();
    let mut asked = None;
    let recents = welcome.recents.clone();
    let home = welcome.home.clone();
    for recent in recents.iter().filter(|recent| matches(recent, &wanted)) {
        let line = Line {
            recent,
            now,
            home: home.as_deref(),
        };
        if let Some(wish) = row(ui, welcome, &line) {
            asked = Some(Ok(wish));
        }
    }
    asked
}

/// Vrai si le nom ou le dossier de `recent` contient `wanted`, en
/// minuscules.
fn matches(recent: &Recent, wanted: &str) -> bool {
    wanted.is_empty() || recent.path.as_str().to_lowercase().contains(wanted)
}

/// Une ligne à dessiner : son récent, l'instant présent, et le dossier
/// personnel qui abrège le sien.
struct Line<'a> {
    recent: &'a Recent,
    now: u64,
    home: Option<&'a Path>,
}

/// La ligne d'un récent ; ce que son clic ou son × demande.
fn row(ui: &mut Ui, welcome: &mut Welcome, line: &Line<'_>) -> Option<Wish> {
    let recent = line.recent;
    let name = stem(&recent.path).to_owned();
    let sense = if recent.missing {
        Sense::hover()
    } else {
        Sense::click()
    };
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, TALL), sense);
    response.widget_info(|| {
        if recent.missing {
            WidgetInfo::labeled(WidgetType::Label, false, format!("{name} · introuvable"))
        } else {
            WidgetInfo::labeled(WidgetType::Button, true, &name)
        }
    });
    let lit =
        ui.ctx()
            .animate_bool_with_time(response.id, response.hovered() && !recent.missing, 0.12);
    let back = IDLE.lerp_to_gamma(HOVER, lit);
    ui.painter().rect_filled(rect, CornerRadius::same(6), back);
    let case = Rect::from_min_size(rect.left_top() + vec2(8.0, 5.0), POSTER.into());
    let texture = welcome
        .posters
        .of(ui, recent)
        .map(|texture| (texture.id(), texture.size_vec2()));
    picture(ui, case, texture, recent.missing);
    if texture.is_some() && !recent.missing {
        let poster = ui.interact(case, response.id.with("affiche"), Sense::hover());
        let label = format!("Affiche de {name}");
        poster.widget_info(|| WidgetInfo::labeled(WidgetType::Image, true, &label));
    }
    words_of(ui, rect, &name, line);
    let forgotten = cross(ui, rect, &name);
    if forgotten {
        return Some(Wish::Forget(recent.path.clone()));
    }
    let opened = response.clicked() && !recent.missing;
    opened.then(|| Wish::Launch(Choice::Open(recent.path.clone())))
}

/// L'affiche dans `case`, couvrant la case ; à défaut, la forme d'un cadre.
fn picture(ui: &Ui, case: Rect, texture: Option<(egui::TextureId, egui::Vec2)>, missing: bool) {
    let painter = ui.painter();
    painter.rect_filled(case, CornerRadius::same(4), SIDE);
    if let Some((texture, size)) = texture.filter(|_| !missing) {
        let uv = cover(size, case.size());
        let image = egui::epaint::RectShape::filled(case, CornerRadius::same(4), Color32::WHITE)
            .with_texture(texture, uv);
        painter.add(image);
        return;
    }
    let ink = if missing {
        MUTED.gamma_multiply(GREYED)
    } else {
        MUTED
    };
    let frame = Rect::from_center_size(case.center(), vec2(30.0, 20.0));
    painter.rect_stroke(
        frame,
        CornerRadius::same(3),
        Stroke::new(1.5, ink),
        StrokeKind::Middle,
    );
    let center = frame.center();
    let play = vec![
        center + vec2(-3.0, -4.5),
        center + vec2(5.0, 0.0),
        center + vec2(-3.0, 4.5),
    ];
    painter.add(egui::Shape::convex_polygon(play, ink, Stroke::NONE));
}

/// La part de l'image de taille `size` qui couvre une case de taille
/// `case` sans la déformer : le centre, rogné sur le côté qui dépasse.
fn cover(size: egui::Vec2, case: egui::Vec2) -> Rect {
    let image = size.x / size.y.max(1.0);
    let room = case.x / case.y.max(1.0);
    let (width, height) = if image > room {
        (room / image, 1.0)
    } else {
        (1.0, image / room)
    };
    Rect::from_center_size(pos2(0.5, 0.5), vec2(width, height))
}

/// Le nom, le dossier abrégé et la date, ou « introuvable ».
fn words_of(ui: &Ui, rect: Rect, name: &str, line: &Line<'_>) {
    let painter = ui.painter();
    let recent = line.recent;
    let left = rect.left() + POSTER[0] + 24.0;
    let right = rect.right() - 160.0;
    let fade = if recent.missing { GREYED } else { 1.0 };
    let bright = BRIGHT.gamma_multiply(fade);
    let room = (right - left).max(40.0);
    let middle = rect.center().y;
    let title = painter.layout(
        name.to_owned(),
        FontId::proportional(HEADING + 2.0),
        bright,
        room,
    );
    painter.galley(pos2(left, middle - 20.0), title, bright);
    let folder = words::abbreviated(recent.path.folder(), line.home);
    let small = FontId::proportional(DETAIL);
    let quiet = MUTED.gamma_multiply(fade);
    let job = egui::text::LayoutJob::simple_singleline(folder, small.clone(), quiet);
    let mut job = job;
    job.wrap = egui::text::TextWrapping::truncate_at_width(room);
    painter.galley(pos2(left, middle + 4.0), painter.layout_job(job), quiet);
    let (said, tint) = if recent.missing {
        ("introuvable".to_owned(), TOLD)
    } else {
        let when = recent.opened.map(|opened| words::when(opened, line.now));
        (when.unwrap_or_default(), MUTED)
    };
    let at = pos2(rect.right() - 48.0, middle);
    painter.text(at, Align2::RIGHT_CENTER, said, small, tint);
}

/// Le × qui retire le récent `name` de la liste ; vrai s'il vient d'être
/// cliqué.
fn cross(ui: &mut Ui, rect: Rect, name: &str) -> bool {
    let spot = Rect::from_center_size(pos2(rect.right() - 24.0, rect.center().y), vec2(24.0, 24.0));
    let id = ui.id().with(("retirer", name));
    let response = ui.interact(spot, id, Sense::click());
    let label = format!("Retirer {name}");
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &label));
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(spot, CornerRadius::same(4), HOVER_EDGE.gamma_multiply(0.5));
    }
    let ink = if response.hovered() { BRIGHT } else { MUTED };
    let stroke = Stroke::new(1.5, ink);
    let center = spot.center();
    let arm = 5.0;
    painter.line_segment([center - vec2(arm, arm), center + vec2(arm, arm)], stroke);
    painter.line_segment([center + vec2(-arm, arm), center + vec2(arm, -arm)], stroke);
    response.on_hover_text("Retirer de la liste").clicked()
}
