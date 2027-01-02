//! Le paquet Suivi de mouvement (`examples/extensions/suivi`, SV-545)
//! contre le vrai `svarog-mcp` : une mire qui traverse l'image, générée par
//! `ffmpeg -f lavfi`, suivie depuis son cadre de départ ; le fichier de
//! suivi écrit à côté du projet est accepté par le cœur, qui y accroche un
//! badge, recadre le plan en 9:16 sur la mire, et écarte un titre.
//!
//! **Sans Python, le SDK MCP ou `cv2`**, l'épreuve n'est pas jouée et le
//! dit sur stderr ; sous `SVAROG_REQUIRE_OPENCV`, son saut est un échec.
//! Les épreuves du paquet seul (`python3 -B -m unittest`) sont jouées
//! d'abord.

use std::error::Error as StdError;
use std::fs;
use std::path::Path;
use std::sync::{Arc, mpsc};

use serde_json::{Value, json};
use svarog_review::{
    Bench, Block, Call, Delivery, Here, Link, Outcome, Request, Scene, Session, Status, Wake,
    attach_served,
};
use svarog_timeline::Timecode;

use super::example::{Asleep, example, only, served, until};
use super::subjects::{FRAME, SOURCE, START, filmed, laid, opencv, square_at, unittest};
use super::{Bell, Bounded, Site, TestResult, next};

/// L'écart admis entre le sujet et ce qui le suit, en pour cent du cadre.
const TOLERANCE: f64 = 3.0;

/// Appelle `tool` avec les clips `selection` choisis ; le texte de sa
/// réponse, ou le journal du paquet s'il échoue.
fn called(
    bench: &Bench,
    site: &Site,
    arguments: Value,
    selection: &[&String],
) -> Result<String, Box<dyn StdError>> {
    let before = bench.reports().remove(0).1.last;
    let Value::Object(arguments) = arguments else {
        return Err("arguments hors objet".into());
    };
    let request = Request {
        tool: "track_subject".into(),
        arguments,
    };
    let here = Here {
        playhead: "0/1".into(),
        selection: selection.iter().map(|id| (*id).clone()).collect(),
    };
    bench.call(0, request, &here);
    let standing = until(bench, |standing| {
        standing.status == Status::Ready && standing.last.is_some() && standing.last != before
    })?;
    let log = fs::read_to_string(site.dir.join("journaux/suivi.log")).unwrap_or_default();
    match standing.last {
        Some((_, Outcome::Answered { error: false, text })) => Ok(text),
        other => Err(format!("{other:?}\n{log}").into()),
    }
}

/// La scène que la fenêtre relit après une écriture du paquet.
fn reread(link: &mut Link, rings: &mpsc::Receiver<()>) -> Result<Scene, Box<dyn StdError>> {
    assert_eq!(next(link, rings)?, Delivery::Changed);
    link.send(Call::Reread);
    let Delivery::Read { scene, .. } = next(link, rings)? else {
        return Err("relecture sans scène".into());
    };
    Ok(scene)
}

/// Le premier clip de la piste `name`.
fn first<'a>(scene: &'a Scene, name: &str) -> Result<&'a Block, Box<dyn StdError>> {
    let lane = scene.lanes().iter().find(|lane| lane.name == name);
    let lane = lane.ok_or_else(|| format!("piste « {name} » absente"))?;
    Ok(lane.clips.items().first().ok_or("piste vide")?)
}

/// `x`, `y` et l'échelle de `clip` à l'instant `t` (en 24es de seconde).
fn pose(clip: &Block, t: i64) -> Result<(f64, f64, f64), Box<dyn StdError>> {
    let transform = clip
        .transform
        .clone()
        .unwrap_or(svarog_timeline::Transform::IDENTITY);
    let pose = transform.at(Timecode::new(t, 24)?)?;
    Ok((
        f64::from(pose.x.value()),
        f64::from(pose.y.value()),
        f64::from(pose.scale.value()),
    ))
}

/// Où tombe la mire dans le cadre à l'image `tick` (en 24es de seconde),
/// en pour cent, sous la transformation de `clip` : le modèle du rendu.
fn landing(clip: &Block, tick: i64) -> Result<(f64, f64), Box<dyn StdError>> {
    let (shift_x, shift_y, scale) = pose(clip, tick)?;
    let (width, height) = (f64::from(FRAME.0), f64::from(FRAME.1));
    let factor = (width / SOURCE.0).min(height / SOURCE.1) * scale / 100.0;
    #[expect(clippy::cast_precision_loss, reason = "tick reste sous 100")]
    let (across, down) = square_at(tick as f64 / 24.0);
    Ok((
        100.0 * (width / 2.0 + shift_x + (across - 0.5) * SOURCE.0 * factor) / width,
        100.0 * (height / 2.0 + shift_y + (down - 0.5) * SOURCE.1 * factor) / height,
    ))
}

/// LE CRITÈRE : le paquet suit la mire depuis son cadre de départ et écrit
/// le fichier dans `suivi/` à côté du projet ; le badge accroché tombe sur
/// elle à 3 % près du cadre tout du long ; le recadrage la garde dans la
/// zone du centre ; le titre posé sur son chemin est écarté.
///
/// Les mutations qu'il tue : un fichier compté depuis le début du clip et
/// non du média ; un badge accroché en pixels de la source plutôt que du
/// cadre ; un fichier que le cœur refuserait (`invalid_track_file`,
/// `track_out_of_bounds`).
#[test]
fn a_moving_square_is_tracked_and_the_core_follows_it() -> TestResult {
    let test = "a_moving_square_is_tracked";
    let Some(examples) = example(test) else {
        return Ok(());
    };
    if !opencv(test)? {
        return Ok(());
    }
    unittest(&examples)?;
    let site = Site::new("paquet-suivi")?;
    filmed(&site)?;
    let (square, badge) = laid(&site)?;
    let runtime = Bounded::new()?;
    let handle = runtime.runtime()?.handle();
    let (bell, rings) = mpsc::channel();
    let attached = attach_served(handle, served(&site)?, Bell(bell))?;
    let mut link = attached.link;
    assert_eq!(next(&mut link, &rings)?, Delivery::Ready);
    link.send(Call::Read);
    assert!(matches!(next(&mut link, &rings)?, Delivery::Read { .. }));
    let bench = launched(handle, &examples, &site, attached.session)?;
    until(&bench, |standing| standing.status == Status::Ready)?;

    let hooked = json!({ "use": "accrocher", "subject": "objet", "box": START });
    let said = called(&bench, &site, hooked, &[&square, &badge])?;
    assert!(said.contains("suit le sujet"), "{said}");
    assert!(written(&site)?, "aucun fichier dans suivi/");
    let scene = reread(&mut link, &rings)?;
    on_the_square(&scene)?;

    let framed = json!({ "use": "recadrer", "subject": "objet", "box": START });
    let said = called(&bench, &site, framed, &[&square])?;
    assert!(said.contains("recadrage posé"), "{said}");
    centered(&reread(&mut link, &rings)?)?;

    let avoided = json!({ "use": "éviter", "subject": "objet", "box": START });
    let said = called(&bench, &site, avoided, &[&square])?;
    assert!(!said.starts_with("Sujet vu sur 0"), "{said}");
    assert!(said.contains("1 texte(s) écarté(s)"), "{said}");
    Ok(())
}

fn launched(
    runtime: &tokio::runtime::Handle,
    examples: &Path,
    site: &Site,
    session: Session,
) -> Result<Bench, Box<dyn StdError>> {
    let actives = only(examples, "suivi");
    if actives.is_empty() {
        return Err("paquet absent".into());
    }
    let wake: Arc<dyn Wake> = Arc::new(Asleep);
    let journals = site.dir.join("journaux");
    Ok(Bench::start(runtime, actives, &journals, (session, wake)))
}

/// Vrai si un fichier de suivi est posé dans `suivi/`, à côté du projet.
fn written(site: &Site) -> Result<bool, Box<dyn StdError>> {
    let folder = site.root.join("suivi");
    let found = fs::read_dir(folder)?
        .flatten()
        .any(|entry| entry.path().extension().is_some_and(|ext| ext == "json"));
    Ok(found)
}

/// Le centre du badge, sur V2, tombe sur la mire de V1 toutes les demi-
/// secondes, à `TOLERANCE` près.
fn on_the_square(scene: &Scene) -> TestResult {
    let (square, badge) = (first(scene, "V1")?, first(scene, "V2")?);
    let keyed = badge
        .transform
        .as_ref()
        .is_some_and(svarog_timeline::Transform::is_animated);
    assert!(keyed, "badge sans images clés : {:?}", badge.transform);
    let (width, height) = (f64::from(FRAME.0), f64::from(FRAME.1));
    for t in (0..96).step_by(12) {
        let (sx, sy) = landing(square, t)?;
        let (bx, by, _) = pose(badge, t)?;
        let (bx, by) = (100.0 * (0.5 + bx / width), 100.0 * (0.5 + by / height));
        let gap = (sx - bx).abs().max((sy - by).abs());
        assert!(
            gap < TOLERANCE,
            "à {t}/24 : mire à ({sx:.1}, {sy:.1}) %, badge à ({bx:.1}, {by:.1}) %"
        );
    }
    Ok(())
}

/// Recadrée en 9:16, la mire reste près du centre du cadre en largeur,
/// dans la zone du suivi (45 à 55 %) à `TOLERANCE` près.
fn centered(scene: &Scene) -> TestResult {
    let square = first(scene, "V1")?;
    let keyed = square
        .transform
        .as_ref()
        .is_some_and(svarog_timeline::Transform::is_animated);
    assert!(keyed, "mire sans images clés : {:?}", square.transform);
    for t in (0..96).step_by(12) {
        let (x, _) = landing(square, t)?;
        assert!(
            (45.0 - TOLERANCE..=55.0 + TOLERANCE).contains(&x),
            "à {t}/24 : mire à {x:.1} % de la largeur"
        );
    }
    Ok(())
}
