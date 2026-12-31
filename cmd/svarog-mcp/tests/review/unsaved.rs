//! Un geste dont l'opération est faite et dont la sauvegarde automatique
//! ne s'écrit pas (SV-242) : `timeline_edit` refuse alors en
//! `unwritable` une opération qu'il a faite (`ProjectService::command`),
//! et la fermeture la perd. La vue doit montrer le fichier, pas la
//! session qui a écrit.
//!
//! Les abscisses sont celles de `hand.rs`.

use std::fs;

use egui::vec2;
use serde_json::json;

use super::concurrent::refusal_of;
use super::drawing::{self, from_buttons, said, told};
use super::hand::{self, answered, counted, on, press, release, span};
use super::{Bounded, Site, TestResult, montage, oracle};

/// Ce que le journal compte, dans cet ordre.
const TOOLS: [&str; 4] = [
    "project_open",
    "timeline_edit",
    "project_save",
    "project_close",
];

/// Un répertoire à la place de `test.autosave.svarog` : le provisoire de
/// la sauvegarde automatique ne se renomme pas sur lui, et `timeline_edit`
/// refuse en `unwritable` le `move` de plan3 qu'il a fait. Le refus montré
/// est celui qu'une seconde session obtient en rejouant le même `move` ;
/// la vue est ce qu'une seconde session relit, plan3 en 6 s ; le journal
/// du serveur de la fenêtre compte trois ouvertures, celle de l'attache,
/// celle de l'écriture et celle de la relecture, aucune sauvegarde ; le
/// fichier n'a pas bougé.
///
/// La mutation qu'elle tue, dans `client/write.rs` : ce refus pris pour un
/// refus du domaine qui n'a rien écrit, relu dans la session qui a écrit,
/// où la vue montre plan3 en 151/24, un état que la fermeture a perdu.
#[test]
fn an_unwritable_autosave_shows_its_refusal_over_the_file_as_it_is() -> TestResult {
    let site = Site::new("autosave")?;
    if !montage::write(&site, "an_unwritable_autosave")? {
        return Ok(());
    }
    fs::create_dir(site.root.join("test.autosave.svarog"))?;
    let runtime = Bounded::new()?;
    let mut shown = counted(&site, &runtime)?;
    shown.until_shown("Voix")?;
    let (before, bytes) = (said(&shown.harness), fs::read(site.project())?);
    let from = on(&shown, "V1", 300.0)?;
    press(&mut shown, from, &[4.0, 8.0, 12.0]);
    release(&mut shown, from + vec2(12.0, 0.0));
    answered(&mut shown)?;
    let written = refusal_of(
        &site,
        |ids| json!({ "op": "move", "clip_id": ids.plan3, "track_id": ids.v1, "at": "151/24" }),
    )?;
    assert_eq!(written.first().map(String::as_str), Some("unwritable"));
    let after = said(&shown.harness);
    assert_eq!(told(&before, &after), written);
    assert_eq!(from_buttons(&after), from_buttons(&before));
    let drawn = drawing::of_window(&shown.harness)?;
    assert_eq!(drawn.rounded(), oracle::read(&site)?.rounded());
    assert_eq!(span(&shown, "plan3.mp4")?, (240.0, 360.0));
    assert_eq!(hand::received(&site, &TOOLS)?, [3, 1, 0, 3]);
    assert_eq!(fs::read(site.project())?, bytes);
    Ok(())
}
