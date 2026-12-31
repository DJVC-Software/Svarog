//! Le client de la fenêtre écrit un geste par le vrai `svarog-mcp`
//! (`crates/review/src/client/write.rs`), mené sans egui, comme la fenêtre
//! le mène : une lecture, puis une écriture, chacune un seul échange.
//!
//! Ce qui juge l'écriture n'est jamais la scène que le client rend : une
//! seconde session rouvre le projet et le lit, et le journal du serveur de
//! la fenêtre compte ce qu'il a reçu, outil par outil.

use std::error::Error as StdError;
use std::fs;
use std::path::Path;
use std::sync::mpsc::Receiver;

use serde_json::{Value, json};
use svarog_review::{Call, Delivery, Edit, Fade, ItemId, Lane, Link, Op, Placed, Scene};
use svarog_timeline::{FrameRate, TimeRange, Timecode, TransitionKind};

use super::author::Author;
use super::scroll::{received, write_large};
use super::{Bounded, Site, TestResult, montage, next, ready};

/// Les outils que le journal compte, dans cet ordre.
const TOOLS: [&str; 6] = [
    "project_open",
    "timeline_inspect",
    "timeline_edit",
    "project_save",
    "media_list",
    "project_close",
];

/// Ce que le serveur qui journalise dans `journal` a reçu de chacun des
/// [`TOOLS`].
fn counts(journal: &Path) -> Result<Vec<usize>, Box<dyn StdError>> {
    TOOLS.iter().map(|tool| received(journal, tool)).collect()
}

/// La piste nommée `name` dans `scene`.
fn lane<'s>(scene: &'s Scene, name: &str) -> Result<&'s Lane, String> {
    let mut lanes = scene.lanes().iter();
    lanes
        .find(|lane| lane.name == name)
        .ok_or(format!("piste {name} absente"))
}

/// L'intervalle `[start, start + duration)`, en fractions de seconde.
fn span(start: (i64, u32), duration: (i64, u32)) -> Result<TimeRange, Box<dyn StdError>> {
    let start = Timecode::new(start.0, start.1)?;
    Ok(TimeRange::new(
        start,
        Timecode::new(duration.0, duration.1)?,
    )?)
}

/// La lecture de l'attache : la scène que le client rend.
fn attach_read(link: &mut Link, rings: &Receiver<()>) -> Result<Scene, Box<dyn StdError>> {
    link.send(Call::Read);
    match next(link, rings)? {
        Delivery::Read { scene, .. } => Ok(scene),
        other => Err(format!("lecture : {other:?}").into()),
    }
}

/// La timeline de `site`, première page, lue par une seconde session.
fn second_session(site: &Site) -> Result<Value, Box<dyn StdError>> {
    let mut second = Author::start(site, "seconde.log")?;
    let path = site.project();
    let path = path.to_str().ok_or("chemin hors UTF-8")?;
    second.call("project_open", &json!({ "path": path }))?;
    let page = second.call("timeline_inspect", &json!({ "limit": 100 }))?;
    second.call("project_close", &json!({}))?;
    second.finish()?;
    Ok(page)
}

/// Plan3 déplacé en 151/24 sur V1, gardé en [6, 9) comme le projet de
/// test le place ; rend aussi l'identifiant de plan3.
fn move_plan3(scene: &Scene) -> Result<(Edit, ItemId), Box<dyn StdError>> {
    let v1 = lane(scene, "V1")?;
    let mut clips = v1.clips.items().iter();
    let plan3 = clips.find(|block| block.label == "plan3.mp4");
    let plan3 = plan3.ok_or("plan3 absent")?.id.clone();
    let edit = Edit {
        op: Op::Move {
            clip: plan3.clone(),
            track: v1.track_id.clone(),
            at: Timecode::new(151, 24)?,
        },
        guard: vec![Placed {
            track: v1.track_id.clone(),
            clip: plan3.clone(),
            span: span((6, 1), (3, 1))?,
        }],
    };
    Ok((edit, plan3))
}

/// Le nom de chaque fichier sous la racine de `site`.
fn root_names(site: &Site) -> Result<Vec<String>, Box<dyn StdError>> {
    let entries = fs::read_dir(&site.root)?;
    let names = entries.map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()));
    Ok(names.collect::<Result<_, std::io::Error>>()?)
}

/// Plan3 déplacé de 6 s en 151/24 sur V1 : la seconde session le relit
/// là, et aucune sauvegarde automatique ne reste sous la racine.
///
/// La mutation qu'il tue, dans `crates/review/src/client/write.rs` : la
/// sauvegarde sautée, que `project_close` ne refuse pas ; plan3 est relu
/// en 6 s, et la sauvegarde automatique reste.
#[test]
fn a_move_of_plan3_is_read_back_by_a_second_session_and_leaves_no_autosave() -> TestResult {
    let site = Site::new("ecriture")?;
    if !montage::write(&site, "a_move_of_plan3_is_read_back")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let journal = site.dir.join("fenetre.log");
    let (mut link, rings) = ready(site.server(), &journal, site.project(), &runtime)?;
    let scene = attach_read(&mut link, &rings)?;
    let (edit, plan3) = move_plan3(&scene)?;
    link.send(Call::Write(edit));
    let delivered = next(&mut link, &rings)?;
    let wrote = matches!(delivered, Delivery::Wrote { said: None, .. });
    assert!(wrote, "{delivered:?}");
    let page = second_session(&site)?;
    let clips = page["clips"].as_array().ok_or("page sans clips")?;
    let read = clips.iter().find(|clip| clip["id"] == plan3.0.as_str());
    assert_eq!(read.ok_or("plan3 non relu")?["position"], "151/24");
    let names = root_names(&site)?;
    let autosaved = names.iter().any(|name| name.contains("autosave"));
    assert!(!autosaved, "{names:?}");
    Ok(())
}

/// Un fondu de deux trames sur la coupe de 500 s de
/// `fixtures::large(1_000)` : le journal compte, en plus de la lecture de
/// l'attache, une ouverture, une lecture de garde, l'opération, la
/// sauvegarde, onze pages de relecture, le catalogue et la fermeture.
/// Onze et non dix : le fondu posé est la mille et unième entrée de la
/// suite, après les mille clips. Toutes les bornes sont des littéraux.
///
/// Les mutations qu'elle tue, dans `crates/review/src/client/write.rs` et
/// `domain/edit/guard.rs` : une lecture de garde par clip (vingt-trois
/// `timeline_inspect`) ; la relecture faite dans une session rouverte
/// (trois `project_open`) ; la sauvegarde oubliée.
#[test]
fn a_fade_on_fixtures_large_costs_one_guard_reading_then_one_whole_reread() -> TestResult {
    let site = Site::new("fondu")?;
    write_large(&site)?;
    let mut command = site.server();
    command.env("RUST_LOG", "debug");
    let journal = site.dir.join("fenetre.log");
    let runtime = Bounded::new()?;
    let (mut link, rings) = ready(command, &journal, site.project(), &runtime)?;
    let scene = attach_read(&mut link, &rings)?;
    assert_eq!(scene.frame_rate(), FrameRate::new(25, 1)?);
    assert_eq!(counts(&journal)?, [1, 10, 0, 0, 1, 1]);
    let v1 = lane(&scene, "V1")?;
    let at = Timecode::new(500, 1)?;
    let guard: Vec<Placed> = v1
        .clips
        .items()
        .iter()
        .filter(|block| block.span.end() == at || block.span.start() == at)
        .map(|block| Placed {
            track: v1.track_id.clone(),
            clip: block.id.clone(),
            span: block.span,
        })
        .collect();
    assert_eq!(guard.len(), 2, "{guard:?}");
    let fade = Op::Fade {
        track: v1.track_id.clone(),
        at,
        duration: Timecode::new(2, 25)?,
        kind: TransitionKind::CrossFade,
    };
    link.send(Call::Write(Edit { op: fade, guard }));
    let Delivery::Wrote { said: None, scene } = next(&mut link, &rings)? else {
        return Err("l'écriture n'a pas abouti".into());
    };
    let footprint = span((12_499, 25), (2, 25))?;
    assert_eq!(lane(&scene, "V1")?.fades.items(), [crossed(at, footprint)]);
    assert_eq!(counts(&journal)?, [2, 22, 1, 1, 2, 2]);
    Ok(())
}

/// Le fondu enchaîné relu sur la coupe `at`, sur l'emprise `footprint`.
fn crossed(at: Timecode, footprint: TimeRange) -> Fade {
    Fade {
        at,
        kind: TransitionKind::CrossFade,
        footprint,
    }
}
