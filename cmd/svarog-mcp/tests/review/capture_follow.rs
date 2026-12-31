//! « Suivre le sujet » dans la carte Transformation (SV-502) : plan1
//! choisi, un fichier de suivi tapé, la première réplique choisie pour un
//! punch-in, puis le suivi écrit par le serveur de la fenêtre et ce qu'il
//! a posé dit dans la carte ; et le refus d'un fichier qui ne voit pas le
//! sujet, dit en clair. Ce que `just capture` écrit dans
//! `target/captures/suivi.png` et `suivi-refus.png`.

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};

use egui::accesskit::Role;
use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::{Queryable, by};
use serde_json::{Value, json};
use svarog_review::SystemFont;

use super::capture_transform::choose_clip;
use super::paint::Painter;
use super::patience::{answered, patiently};
use super::shared_subtitles::{attach_burnt, read_and_choose};
use super::shown::Shown;
use super::{Bounded, Site, montage};

/// Le bouton du suivi.
const FOLLOW: &str = "Suivre le sujet";

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_subject_follow_is_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    captured("suivi", 0, "Clés posées")?;
    captured("suivi-refus", 5_000, "Aucun sujet")
}

/// plan1 suivi d'après un visage qui glisse de gauche à droite, compté
/// depuis l'image `first` de son média, la première réplique en punch-in ;
/// puis l'image de la fenêtre, une fois `seen` montré, écrite dans
/// `target/captures/{name}.png`.
fn captured(name: &str, first: u32, seen: &str) -> Result<(), Box<dyn StdError>> {
    let site = Site::new(&format!("capture-{name}"))?;
    if !montage::write(&site, &format!("capture-{name}"))? {
        return Ok(());
    }
    let style = json!({ "font": "Liberation Sans", "size": 64, "margin": 60 });
    attach_burnt(&site, &style)?;
    let track = tracked(&site.root, first)?;
    let runtime = Bounded::new()?;
    let painter = Painter::default();
    let builder = Harness::builder()
        .with_size(vec2(1600.0, 1000.0))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    read_and_choose(&mut shown, "Bienvenue.")?;
    choose_clip(&mut shown, "plan1.mp4")?;
    patiently(&mut shown, |shown| shown.shows(FOLLOW))?;
    typed(&mut shown, &track)?;
    punch_in(&mut shown, "1 · Bienvenue.")?;
    answered(&mut shown)?;
    reach(&mut shown, FOLLOW)?;
    shown.harness.get_by_label(FOLLOW).click();
    shown.harness.step();
    answered(&mut shown)?;
    patiently(&mut shown, |shown| {
        let said = by().label_contains(seen);
        shown.harness.query_all(said).next().is_some()
    })?;
    reach(&mut shown, "Punch-in")?;
    let picture = format!("../../target/captures/{name}.png");
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(picture);
    painter.paint(&shown.harness).save(&path)
}

/// Le fichier de suivi écrit sous `root` : dix secondes à 24 i/s depuis
/// l'image `first`, un visage qui glisse de 20 à 60 % de la largeur.
fn tracked(root: &Path, first: u32) -> Result<PathBuf, Box<dyn StdError>> {
    let frames: Vec<Value> = (0..240_u32)
        .map(|frame| {
            let x = 20.0 + f64::from(frame) / 6.0;
            let face = json!({ "id": "visage", "x": x, "y": 30, "w": 20, "h": 30 });
            json!({ "f": first + frame, "boxes": [face] })
        })
        .collect();
    let path = root.join("suivi.json");
    let written = json!({ "fps": 24, "width": 1920, "height": 1080, "frames": frames });
    fs::write(&path, written.to_string())?;
    Ok(path)
}

/// `path` tapé dans le champ du fichier de suivi.
fn typed(shown: &mut Shown, path: &Path) -> Result<(), Box<dyn StdError>> {
    let field = (Role::TextInput, "Fichier de suivi");
    reach(shown, FOLLOW)?;
    shown
        .harness
        .get_by_role_and_label(field.0, field.1)
        .click();
    shown.harness.step();
    let text = path.to_str().ok_or("chemin hors UTF-8")?;
    shown
        .harness
        .get_by_role_and_label(field.0, field.1)
        .type_text(text);
    shown.harness.step();
    Ok(())
}

/// La réplique `cue` choisie dans la liste du punch-in.
fn punch_in(shown: &mut Shown, cue: &str) -> Result<(), Box<dyn StdError>> {
    reach(shown, "Punch-in")?;
    // La liste sous le titre « Punch-in » : celles de la carte Audio sont
    // au-dessus.
    let below = shown.harness.get_by_label("Punch-in").rect().bottom();
    let lists = shown.harness.query_all_by_role(Role::ComboBox);
    let list = lists
        .filter(|list| list.rect().top() >= below)
        .min_by(|a, b| a.rect().top().total_cmp(&b.rect().top()));
    list.ok_or("pas de liste des répliques")?.click();
    shown.harness.run_steps(3);
    let option = shown.harness.query_by_label(cue);
    option.ok_or_else(|| format!("« {cue} » absente"))?.click();
    shown.harness.run_steps(3);
    Ok(())
}

/// Le nœud `label` amené dans la vue de l'inspecteur qui défile.
fn reach(shown: &mut Shown, label: &str) -> Result<(), Box<dyn StdError>> {
    let node = shown.harness.query_by_label(label);
    node.ok_or_else(|| format!("« {label} » absent"))?
        .scroll_to_me();
    shown.harness.run_steps(20);
    Ok(())
}
