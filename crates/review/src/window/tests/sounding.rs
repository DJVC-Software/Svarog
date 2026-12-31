//! Le son d'un clip dans l'inspecteur (SV-391) : son volume, glissé, et
//! ses fondus, tapés en secondes, chacun un seul `set_clip`.
//!
//! Le projet est celui de la vidéo de test (`mouse.rs`) : sur V1, plan2
//! (clip 7) sur [120, 240) pixels, à 100 % sans fondu.

use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::json;

use super::mouse::{accepts, edits, on, press, release};
use super::titles::retype;
use super::{Shown, TestResult};

/// La fenêtre large, plan2 choisi d'un clic.
fn chosen() -> Result<Shown, Box<dyn std::error::Error>> {
    let mut shown = Shown::wide(accepts)?;
    shown.until_shown("V1")?;
    let plan2 = on(&shown, "V1", 180.0)?;
    press(&mut shown, plan2, &[]);
    release(&mut shown, plan2);
    shown.harness.step();
    Ok(shown)
}

/// Glisser le volume du clip de 25 points vers la gauche le baisse de
/// 50 %, en un seul `set_clip` au relâchement.
///
/// La mutation qu'elle tue, dans `window/inspector/clip.rs` : le volume
/// glissé jamais envoyé, ou envoyé à chaque image.
#[test]
fn dragging_the_clip_volume_sends_one_set_clip_on_release() -> TestResult {
    let mut shown = chosen()?;
    let knob = shown
        .harness
        .query_all_by_label("Volume du clip")
        .find(|node| node.accesskit_node().role() == Role::Slider)
        .ok_or("pas de réglage du volume du clip")?;
    let from = knob.rect().center();
    press(&mut shown, from, &[-10.0, -25.0]);
    assert!(edits(&shown).is_empty(), "écrit pendant le glissé");
    release(&mut shown, from + egui::vec2(-25.0, 0.0));
    shown.until_answered()?;
    let expected = json!({ "op": "set_clip", "clip_id": "7", "volume": 50 });
    assert_eq!(edits(&shown), [expected]);
    Ok(())
}

/// Un fondu d'entrée tapé en secondes part en fraction exacte.
///
/// La mutation qu'elle tue : le fondu envoyé sous le champ de l'autre, ou
/// par son affichage plutôt qu'en fraction.
#[test]
fn a_fade_in_typed_in_seconds_sends_one_set_clip() -> TestResult {
    let mut shown = chosen()?;
    let shown_fade = shown.harness.get_by_label("Fondu d'entrée (s)").value();
    assert_eq!(shown_fade.as_deref(), Some("0"));
    retype(&mut shown, "Fondu d'entrée (s)", "0,5")?;
    let expected = json!({ "op": "set_clip", "clip_id": "7", "fade_in": "1/2" });
    assert_eq!(edits(&shown), [expected]);
    Ok(())
}

/// Le fondu de sortie part sous son propre champ.
#[test]
fn a_fade_out_typed_in_seconds_sends_one_set_clip() -> TestResult {
    let mut shown = chosen()?;
    retype(&mut shown, "Fondu de sortie (s)", "1")?;
    let expected = json!({ "op": "set_clip", "clip_id": "7", "fade_out": "1/1" });
    assert_eq!(edits(&shown), [expected]);
    Ok(())
}
