//! « Suivre le sujet » dans la carte Transformation (SV-502) : le fichier
//! que `Parcourir…` rend, le zoom et le lissage partent en un seul
//! `set_clip { transform: { follow } }`, et la carte dit ce que le
//! serveur a posé, ou son refus `no_tracked_subject` en clair.
//!
//! Le projet est celui de la vidéo de test (`mouse.rs`) : sur V1, plan2
//! (clip 7) sur [120, 240) pixels, 3 s à 40 pixels par seconde.

use egui_kittest::kittest::Queryable;

use super::mouse::{accepts, edits, on, press, release};
use super::{Shown, TestResult};
use crate::window::inspector::{FILE, FOLLOW};

/// Le nœud `label` amené dans la vue de l'inspecteur qui défile.
fn reach(shown: &mut Shown, label: &str) {
    shown.harness.get_by_label(label).scroll_to_me();
    // Le défilement d'egui s'anime : quelques images pour qu'il arrive.
    shown.harness.run_steps(20);
}

/// Sans fichier, « Suivre le sujet » est grisé : rien ne part.
#[test]
fn without_a_file_the_follow_is_greyed_and_sends_nothing() -> TestResult {
    let mut shown = Shown::wide(accepts)?;
    shown.until_shown("V1")?;
    let plan2 = on(&shown, "V1", 180.0)?;
    press(&mut shown, plan2, &[]);
    release(&mut shown, plan2);
    shown.until_shown(FILE)?;
    reach(&mut shown, FOLLOW);
    shown.harness.get_by_label(FOLLOW).click();
    shown.harness.run_steps(4);
    assert!(edits(&shown).is_empty());
    Ok(())
}

/// Les épreuves qui choisissent le fichier par le faux sélecteur, un
/// script `sh` (`importing.rs`) : elles n'existent que sous unix (SV-509).
#[cfg(unix)]
mod chosen {
    use egui_kittest::kittest::{Queryable, by};
    use serde_json::{Value, json};

    use super::super::importing::fake_zenity;
    use super::super::mouse::{accepts, edits, on, press, release};
    use super::super::{Shown, TestResult};
    use super::reach;
    use crate::client::tests::bench::outcome;
    use crate::client::tests::stub::{Reply, Script};
    use crate::window::inspector::{FOLLOW, KEYS, OUTSIDE};

    /// Ce que le serveur rend d'un suivi abouti : douze clés par position, une
    /// échelle, et une demi-seconde hors zone.
    fn posed(method: &str, params: &Value) -> Reply {
        if params["name"] != "timeline_edit" {
            return accepts(method, params);
        }
        let posed = json!({ "clip_id": "7", "scale": 125,
            "keys": { "x": 12, "y": 12, "scale": 1 },
            "outside_zone": [{ "start": "4", "end": "4.5" }] });
        outcome(
            &json!({ "history_position": 1, "followed": [posed] }),
            false,
        )
    }

    /// Ce que le serveur rend d'un fichier qui ne voit pas le sujet.
    fn untracked(method: &str, params: &Value) -> Reply {
        if params["name"] != "timeline_edit" {
            return accepts(method, params);
        }
        let refusal = json!({ "code": "no_tracked_subject",
            "message": "aucune image que le clip montre n'a ce sujet dans le fichier de suivi" });
        outcome(&refusal, true)
    }

    /// plan2 choisi, son fichier de suivi pris au faux sélecteur, puis
    /// « Suivre le sujet » cliqué et sa réponse attendue.
    fn follow(script: Script) -> Result<Shown, Box<dyn std::error::Error>> {
        let mut shown = Shown::wide(script)?;
        shown.until_shown("V1")?;
        let plan2 = on(&shown, "V1", 180.0)?;
        press(&mut shown, plan2, &[]);
        release(&mut shown, plan2);
        shown.until_shown(FOLLOW)?;
        let zenity = fake_zenity("suivi.json")?;
        if let Some(window) = shown.harness.state_mut().as_mut() {
            window.track_with(zenity);
        }
        reach(&mut shown, "Parcourir…");
        shown.harness.get_by_label("Parcourir…").click();
        let chosen = std::env::temp_dir().join("suivi.json");
        let chosen = chosen.display().to_string();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while shown.harness.query_by_value(&chosen).is_none() {
            assert!(
                std::time::Instant::now() < deadline,
                "fichier jamais repris"
            );
            shown.harness.step();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        reach(&mut shown, FOLLOW);
        shown.harness.get_by_label(FOLLOW).click();
        shown.harness.step();
        shown.until_answered()?;
        shown.harness.run_steps(4);
        Ok(shown)
    }

    /// LE CRITÈRE : le fichier choisi, le zoom et le lissage par défaut partent
    /// en un seul `set_clip`, et la carte dit les clés posées et la part du
    /// clip hors zone, une demi-seconde sur trois.
    ///
    /// La mutation qu'elle tue, dans `window/inspector/subject.rs` : le choix
    /// du sélecteur jamais repris, le suivi envoyé sans son fichier, ou ce que
    /// le serveur a posé tu.
    #[test]
    fn following_the_subject_sends_the_chosen_file_and_shows_what_was_posed() -> TestResult {
        let shown = follow(posed)?;
        let file = std::env::temp_dir().join("suivi.json");
        let follow = json!({ "track_file": file, "zoom": 100, "smoothing": "1/3" });
        let expected =
            json!({ "op": "set_clip", "clip_id": "7", "transform": { "follow": follow } });
        assert_eq!(edits(&shown), [expected]);
        for label in [KEYS, "X 12 · Y 12 · échelle 1", OUTSIDE, "16,7 % du clip"] {
            assert!(
                shown.harness.query_by_label(label).is_some(),
                "« {label} » absent"
            );
        }
        Ok(())
    }

    /// Le refus `no_tracked_subject` se dit en français dans la carte, et non
    /// par son code.
    ///
    /// La mutation qu'elle tue, dans `window/inspector/subject/report.rs` : le
    /// refus du suivi tu, ou dit par son code.
    #[test]
    fn an_untracked_subject_is_said_in_plain_french_in_the_card() -> TestResult {
        let shown = follow(untracked)?;
        let said = by().label_contains("Aucun sujet à suivre");
        assert!(
            shown.harness.query_all(said).next().is_some(),
            "refus non dit"
        );
        assert!(shown.harness.query_by_label(KEYS).is_none());
        Ok(())
    }
}
