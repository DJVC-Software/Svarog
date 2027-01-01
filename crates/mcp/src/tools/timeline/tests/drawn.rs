//! Ce qu'une fenêtre de montage dessine sans l'inventer (SV-268) : la
//! cadence et la résolution du projet au résumé, `muted` et `locked` par
//! piste, `enabled`, `speed` et `link_group_id` par clip.
//!
//! Un cas par champ, chacun sur une vraie session : retirer un champ fait
//! tomber le sien. L'état que décrit chaque champ est posé par le domaine,
//! écrit avant que SV-272 ne publie les `op` qui verrouillent, rendent
//! muette, lient, désactivent et ralentissent (`edit/tests/undone.rs`) :
//! par l'[`Editor`] du projet ouvert, au travers du service comme une `op`
//! le ferait, ou dans le fichier qu'on ouvre. Chaque attendu est un littéral, ou ce que le
//! domaine a rendu en posant l'état ; jamais ce que l'outil lit.

use std::num::NonZeroU32;
use std::path::Path;

use serde::Serialize;
use svarog_project::{Project, ProjectMeta, save};
use svarog_timeline::{
    Clip, ClipId, Editor, FrameRate, LinkGroupId, Ratio, TimeRange, TimelineSettings, TrackId,
    TrackKind,
};

use crate::server::SvarogServer;
use crate::testing::{self, Session, Workspace};

use super::*;

mod clips;
mod summary;

/// Ce que le domaine a rendu en posant le projet de [`written`].
///
/// Les états des trois clips se croisent pour qu'aucun champ ne se déduise
/// d'un autre : actif, `1/1`, lié ; désactivé, `2/1`, lié ; désactivé,
/// `1/1`, seul. Un `enabled` tiré de la vitesse ou du lien, une vitesse
/// tirée de `enabled` ou du lien, un groupe tiré de l'un des deux se
/// trompent chacun sur au moins un clip.
struct Drawn {
    /// « V1 », la piste vidéo.
    video: TrackId,
    /// « A1 », la piste de la voix.
    audio: TrackId,
    /// Le plan de « V1 » en `[0, 2)` : actif, à vitesse normale, lié.
    steady: ClipId,
    /// La voix de « A1 » en `[0, 2)` : désactivée, à vitesse double, liée
    /// au plan.
    voice: ClipId,
    /// Le plan de « V1 » en `[2, 4)` : désactivé, à vitesse normale, seul.
    lone: ClipId,
    /// Le groupe du plan et de la voix.
    group: LinkGroupId,
}

/// Écrit en `path` un projet 1080p à 25 i/s : sur « V1 », un plan actif à
/// vitesse normale en `[0, 2)`, puis un plan désactivé à vitesse normale
/// en `[2, 4)` ; sur « A1 », une voix désactivée qui joue quatre secondes
/// de source à vitesse double en `[0, 2)`, liée au premier plan.
///
/// Écrit plutôt que monté par la session : aucune `op` ne pose un clip sans
/// `media_import`, donc sans ffmpeg, ni ne touche `enabled` ou `speed`.
fn written(path: &Path) -> Result<Drawn, Box<dyn StdError>> {
    let base = NonZeroU32::new(48_000).ok_or("base de temps nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (1_920, 1_080))?;
    let mut timeline = Timeline::new(settings);
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let audio = timeline.add_track(TrackKind::Audio, "A1")?;
    let (four, double) = (seconds(0, 4)?, Ratio::new(2, 1)?);
    let steady = pose(&mut timeline, video, 0, |_| {})?;
    let voice = pose(&mut timeline, audio, 0, |clip| {
        clip.source = four;
        clip.speed = double;
        clip.enabled = false;
    })?;
    let lone = pose(&mut timeline, video, 2, |clip| clip.enabled = false)?;
    let group = timeline.link(&[steady, voice])?;
    let metadata = ProjectMeta {
        name: "Dessin".to_owned(),
        created_at: 1_700_000_000,
        modified_at: 1_700_000_000,
        app_version: "0.0.0".to_owned(),
    };
    save(&Project::new(metadata, timeline), path)?;
    Ok(Drawn {
        video,
        audio,
        steady,
        voice,
        lone,
        group,
    })
}

/// Pose sur `track`, à `at` secondes, un clip actif à vitesse normale qui
/// joue deux secondes de son propre média, une fois changé par `shape`.
fn pose(
    timeline: &mut Timeline,
    track: TrackId,
    at: i64,
    shape: impl FnOnce(&mut Clip),
) -> Result<ClipId, Box<dyn StdError>> {
    let mut clip = Clip {
        id: timeline.fresh()?,
        media: timeline.fresh()?,
        source: seconds(0, 2)?,
        position: Timecode::new(at, 1)?,
        speed: Ratio::default(),
        enabled: true,
        volume: svarog_timeline::Volume::UNITY,
        fade_in: svarog_timeline::Timecode::ZERO,
        fade_out: svarog_timeline::Timecode::ZERO,
        pan: svarog_timeline::Pan::CENTER,
        effects: svarog_timeline::ClipEffects::NEUTRAL,
        transform: svarog_timeline::Transform::IDENTITY,
        color: svarog_timeline::ColorGrade::NEUTRAL,
        motion: svarog_timeline::Motion::STILL,
        video_effects: svarog_timeline::VideoEffects::NEUTRAL,
        reverse: false,
        freeze: false,
        extension_effects: Vec::new(),
        stabilization: svarog_timeline::Stabilization::OFF,
    };
    shape(&mut clip);
    timeline.add_clip(track, clip.clone())?;
    Ok(clip.id)
}

/// `[start, start + duration)`, en secondes.
fn seconds(start: i64, duration: i64) -> Result<TimeRange, Error> {
    TimeRange::new(Timecode::new(start, 1)?, Timecode::new(duration, 1)?)
}

/// Une session, et le serveur qu'elle sert : le clone partage son service
/// de projet, par lequel l'épreuve écrit ce qu'aucune `op` n'écrit encore.
fn serving(workspace: &Workspace) -> Result<(Session, SvarogServer), Box<dyn StdError>> {
    let server = testing::server(workspace.path())?;
    Ok((Session::serve(server.clone()), server))
}

/// Une session sur le projet de [`written`], ouvert par `project_open`.
async fn opened(
    workspace: &Workspace,
) -> Result<(Session, SvarogServer, Drawn), Box<dyn StdError>> {
    let path = workspace.path().join("dessin.svarog");
    let drawn = written(&path)?;
    let (mut session, server) = serving(workspace)?;
    let path = json!({ "path": path.to_string_lossy() });
    let opened = session.call("project_open", path).await?;
    if opened["isError"] == json!(true) {
        return Err(format!("projet non ouvert : {opened}").into());
    }
    Ok((session, server, drawn))
}

/// Une session sur un projet neuf, créé par `project_new` à `frame_rate` et
/// `resolution`.
async fn created(
    workspace: &Workspace,
    frame_rate: &str,
    resolution: Value,
) -> Result<Session, Box<dyn StdError>> {
    let (mut session, _) = serving(workspace)?;
    let params = json!({
        "path": workspace.path().join("neuf.svarog").to_string_lossy(),
        "name": "Neuf",
        "frame_rate": frame_rate,
        "resolution": resolution,
    });
    let created = session.call("project_new", params).await?;
    if created["isError"] == json!(true) {
        return Err(format!("projet non créé : {created}").into());
    }
    Ok(session)
}

/// `run` appliqué à l'[`Editor`] du projet ouvert, par le service comme une
/// `op` : historique et sauvegarde automatique compris.
///
/// La garde du verrou ne vit que le temps de l'appel : tenue au-delà, le
/// prochain appel de la session attendrait un verrou que rien ne rendrait.
fn on_the_domain<T>(
    server: &SvarogServer,
    run: impl FnOnce(&mut Editor) -> Result<T, Error>,
) -> Result<T, Box<dyn StdError>> {
    let mut service = server.project().map_err(|failure| format!("{failure:?}"))?;
    Ok(service.command(run)?)
}

/// Ce que `timeline_inspect` rend de la session, sans paramètre.
async fn inspected(session: &mut Session) -> Result<Value, Box<dyn StdError>> {
    let read = session.call("timeline_inspect", json!({})).await?;
    if read["isError"] == json!(true) {
        return Err(format!("lecture refusée : {read}").into());
    }
    Ok(read["structuredContent"].clone())
}

/// L'entrée du clip `id` dans une page.
fn clip(page: &Value, id: ClipId) -> Result<&Value, Box<dyn StdError>> {
    let wanted = decimal(id)?;
    page["clips"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|clip| clip["id"] == wanted)
        .ok_or_else(|| format!("clip {wanted} absent : {page}").into())
}

/// La forme décimale d'un identifiant (ADR 0007) : la chaîne de l'entier
/// que le domaine sérialise.
fn decimal(id: impl Serialize) -> Result<Value, Box<dyn StdError>> {
    Ok(Value::String(serde_json::to_string(&id)?))
}
