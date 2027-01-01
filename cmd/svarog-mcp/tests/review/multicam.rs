//! Le paquet Multicaméra (`examples/extensions/multicam`, SV-536) contre le
//! vrai `svarog-mcp` : deux caméras et un micro d'une même scène, partis à
//! des instants différents, générés par `ffmpeg -f lavfi` ; la
//! synchronisation les aligne par le son, l'onglet montre les angles, et un
//! angle cliqué passe à l'antenne à la tête de lecture.
//!
//! **Sans Python, le SDK MCP ou numpy**, l'épreuve n'est pas jouée et le dit
//! sur stderr. Les épreuves du paquet seul (`python3 -B -m unittest`) sont
//! jouées d'abord.

use std::error::Error as StdError;
use std::fs;
use std::path::Path;
use std::sync::{Arc, mpsc};

use serde_json::{Map, Value, json};
use svarog_review::{
    Bench, Call, Delivery, Drawn, Here, Link, Outcome, PanelBlock, RENDER, Request, Scene, Session,
    Status, Wake, attach_served,
};
use svarog_timeline::Timecode;

use super::example::{Asleep, example, only, served, until};
use super::takes::{filmed, laid, numpy, unittest};
use super::{Bell, Bounded, Site, TestResult, next};

/// Une image à 24 i/s, la cadence du projet : la précision demandée.
const FRAME: (i64, u32) = (1, 24);

/// Appelle `tool` à la tête de lecture `playhead`, les clips `selection`
/// choisis ; sa réponse, ou le journal du paquet s'il échoue.
fn called(bench: &Bench, site: &Site, (tool, arguments): (&str, Value), here: &Here) -> TestResult {
    let before = bench.reports().remove(0).1.last;
    let Value::Object(arguments) = arguments else {
        return Err("arguments hors objet".into());
    };
    let request = Request {
        tool: tool.into(),
        arguments,
    };
    bench.call(0, request, here);
    let standing = until(bench, |standing| {
        standing.status == Status::Ready && standing.last.is_some() && standing.last != before
    })?;
    let log = fs::read_to_string(site.dir.join("journaux/multicam.log")).unwrap_or_default();
    match standing.last {
        Some((_, Outcome::Answered { error: false, .. })) => Ok(()),
        other => Err(format!("{tool} : {other:?}\n{log}").into()),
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

/// Le début du premier clip de la piste `name`, et l'instant de sa source
/// où il commence.
fn first(scene: &Scene, name: &str) -> Result<(Timecode, Timecode), Box<dyn StdError>> {
    let lane = scene.lanes().iter().find(|lane| lane.name == name);
    let lane = lane.ok_or_else(|| format!("piste « {name} » absente"))?;
    let clip = lane.clips.items().first().ok_or("piste vide")?;
    let source = clip.source.ok_or("clip sans source")?;
    Ok((clip.span.start(), source.start()))
}

/// `at` est-il à une image de `seconds` ?
fn within_a_frame(at: Timecode, seconds: (i64, u32)) -> Result<bool, Box<dyn StdError>> {
    let gap = at.checked_sub(Timecode::new(seconds.0, seconds.1)?)?;
    let frame = Timecode::new(FRAME.0, FRAME.1)?;
    Ok(gap <= frame && Timecode::ZERO.checked_sub(gap)? <= frame)
}

/// LE CRITÈRE : deux caméras et un micro, partis à 0, 1,3 et 0,6 s de la
/// scène, sont posés alignés à une image près, sous « Montage » qui porte
/// l'angle 1 ; l'onglet montre les deux angles, le premier à l'antenne ;
/// l'angle 2 cliqué à 3 s passe à l'antenne, lu au même instant de la
/// scène.
///
/// Les mutations qu'il tue : un décalage de signe contraire ; des prises
/// posées sans aimant, hors trame ; une coupe qui lit l'angle depuis son
/// début plutôt qu'au même instant de la scène ; des vignettes qui ne
/// nomment pas les clips des angles.
#[test]
fn the_takes_are_synced_by_their_sound_and_a_clicked_angle_goes_on_air() -> TestResult {
    let test = "the_takes_are_synced_by_their_sound";
    let Some(examples) = example(test) else {
        return Ok(());
    };
    if !numpy(test) {
        return Ok(());
    }
    unittest(&examples)?;
    let site = Site::new("paquet-multicam")?;
    filmed(&site)?;
    let selection = laid(&site)?;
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
    let synced = Here {
        playhead: "0/1".into(),
        selection,
    };
    called(&bench, &site, ("multicam_sync", json!({})), &synced)?;
    let scene = reread(&mut link, &rings)?;
    aligned(&scene)?;
    shows_the_angles(&bench, &site)?;
    let at_three = Here {
        playhead: "3/1".into(),
        selection: Vec::new(),
    };
    called(
        &bench,
        &site,
        ("multicam_cut", json!({ "angle": 2 })),
        &at_three,
    )?;
    on_air(&reread(&mut link, &rings)?)
}

fn launched(
    runtime: &tokio::runtime::Handle,
    examples: &Path,
    site: &Site,
    session: Session,
) -> Result<Bench, Box<dyn StdError>> {
    let actives = only(examples, "multicam");
    if actives.is_empty() {
        return Err("paquet absent".into());
    }
    let wake: Arc<dyn Wake> = Arc::new(Asleep);
    let journals = site.dir.join("journaux");
    Ok(Bench::start(runtime, actives, &journals, (session, wake)))
}

/// Les prises sont posées à une image de leur instant dans la scène, et
/// « Montage » porte l'angle 1.
fn aligned(scene: &Scene) -> TestResult {
    let (camera, _) = first(scene, "Angle 1")?;
    let (second, _) = first(scene, "Angle 2")?;
    let (micro, _) = first(scene, "Micro 1")?;
    let (program, _) = first(scene, "Montage")?;
    assert_eq!(camera, Timecode::ZERO);
    assert_eq!(program, camera);
    assert!(
        within_a_frame(second, (13, 10))?,
        "angle 2 posé à {second:?}"
    );
    assert!(within_a_frame(micro, (6, 10))?, "micro posé à {micro:?}");
    let left = scene.lanes().iter().find(|lane| lane.name == "V1");
    assert!(left.is_some_and(|lane| lane.clips.items().is_empty()));
    Ok(())
}

/// L'onglet montre les deux angles en vignettes, à leurs touches, le
/// premier à l'antenne.
fn shows_the_angles(bench: &Bench, site: &Site) -> TestResult {
    bench.call(
        0,
        Request {
            tool: RENDER.into(),
            arguments: Map::new(),
        },
        &Here::default(),
    );
    let standing = until(bench, |standing| {
        matches!(standing.drawn, Drawn::Shown(_) | Drawn::Refused(_))
    })?;
    let log = fs::read_to_string(site.dir.join("journaux/multicam.log")).unwrap_or_default();
    let Drawn::Shown(blocks) = standing.drawn else {
        return Err(format!("{:?}\n{log}", standing.drawn).into());
    };
    let frames = blocks.iter().find_map(|block| match block {
        PanelBlock::Frames(frames) => Some(frames.clone()),
        _ => None,
    });
    let frames = frames.ok_or_else(|| format!("aucune vignette : {blocks:?}"))?;
    let keys: Vec<Option<u8>> = frames.iter().map(|frame| frame.key).collect();
    assert_eq!(keys, [Some(1), Some(2)]);
    assert!(frames[0].chosen && !frames[1].chosen);
    assert_eq!(frames[1].action.arguments["angle"], 2);
    Ok(())
}

/// « Montage » passe sur l'angle 2 à 3 s, lu à l'instant de sa source qui
/// est celui de la scène.
fn on_air(scene: &Scene) -> TestResult {
    let (second, from) = first(scene, "Angle 2")?;
    let lane = scene.lanes().iter().find(|lane| lane.name == "Montage");
    let clips = lane.ok_or("« Montage » absente")?.clips.items();
    let three = Timecode::new(3, 1)?;
    let cut = clips.iter().find(|clip| clip.span.start() == three);
    let cut = cut.ok_or_else(|| format!("aucune coupe à 3 s : {clips:?}"))?;
    let expected = from.checked_add(three.checked_sub(second)?)?;
    assert_eq!(cut.source.map(|source| source.start()), Some(expected));
    let angle = scene.lanes().iter().find(|lane| lane.name == "Angle 2");
    let media = angle
        .and_then(|lane| lane.clips.items().first())
        .and_then(|clip| clip.media.clone());
    assert_eq!(cut.media, media);
    Ok(())
}
