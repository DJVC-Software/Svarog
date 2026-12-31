//! Le projet de test de SV-242, monté par le serveur comme l'agent le
//! monte : trois plans de 3 s bout à bout sur V1, chacun lu depuis 0,5 s
//! de son média, deux fondus enchaînés d'une demi-seconde sur leurs
//! coupes, une voix de 1 s à 11 s ; et, pour que chaque famille de
//! `timeline_inspect` y soit, un titre de 0 à 2 s et un marqueur à 1,5 s.
//!
//! Les médias sont ceux de `just fixtures`, recopiés sous la racine du
//! serveur sous les noms que la vue doit montrer. Quatre fichiers
//! différents : deux copies d'un même fichier ne feraient qu'un média,
//! l'index reconnaissant un contenu à son empreinte, et le dernier nom
//! importé l'emporterait.
//!
//! Le marqueur est écrit dans le fichier, projet fermé : aucun outil
//! publié n'en pose (SV-245).
//!
//! Cadence 24/1 : la demi-seconde où chaque plan commence dans son média
//! y tombe sur une trame, ce qu'elle ne fait pas à 25/1, où elle serait
//! refusée en `off_frame`.

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use svarog_project::{Anywhere, load, save};
use svarog_render::FontIndex;
use svarog_timeline::{Marker, MarkerColor, Timecode, Timeline};

use super::Site;
use super::author::Author;

/// Chaque média du projet : le nom sous lequel il est importé, et le
/// fichier de `just fixtures` dont il est la copie.
const MEDIA: [(&str, &str); 4] = [
    ("plan1.mp4", "testsrc-1080p-10s.mp4"),
    ("plan2.mp4", "testsrc-720p-noaudio-5s.mp4"),
    ("plan3.mp4", "testsrc-2audio-5s.mp4"),
    ("voix.wav", "sine-440-10s.wav"),
];

/// Écrit le projet de test en [`Site::project`], fermé.
///
/// `false` : les médias de `just fixtures` manquent et
/// `SVAROG_REQUIRE_FFMPEG` n'est pas posée ; c'est dit sur stderr, et
/// l'épreuve n'a rien à montrer.
///
/// # Errors
///
/// Un média absent sous `SVAROG_REQUIRE_FFMPEG`, et tout refus du serveur.
pub fn write(site: &Site, test: &str) -> Result<bool, Box<dyn StdError>> {
    let Some(sources) = sources(test)? else {
        return Ok(false);
    };
    for ((name, _), source) in MEDIA.iter().zip(sources) {
        fs::copy(source, site.root.join(name))?;
    }
    let mut author = Author::start(site, "montage.log")?;
    author.call(
        "project_new",
        &json!({
            "path": written(&site.project())?,
            "name": "Vidéo de test",
            "frame_rate": "24/1",
            "resolution": { "width": 1920, "height": 1080 },
        }),
    )?;
    shots(&mut author, site)?;
    voice(&mut author, site)?;
    title(&mut author)?;
    author.call("project_save", &json!({}))?;
    author.call("project_close", &json!({}))?;
    author.finish()?;
    mark(&site.project())?;
    Ok(true)
}

/// Les fichiers de `just fixtures`, dans l'ordre de [`MEDIA`] ; `None`
/// s'il en manque un et que l'épreuve peut ne pas être jouée.
#[expect(
    clippy::print_stderr,
    reason = "une épreuve non jouée se dit au lecteur du journal de test, qui n'a que stderr"
)]
fn sources(test: &str) -> Result<Option<Vec<PathBuf>>, Box<dyn StdError>> {
    let dir = std::env::var_os("FIXTURES_DIR").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/fixtures"),
        PathBuf::from,
    );
    let sources: Vec<PathBuf> = MEDIA.iter().map(|(_, file)| dir.join(file)).collect();
    let Some(absent) = sources.iter().find(|source| !source.is_file()) else {
        return Ok(Some(sources));
    };
    let said = format!(
        "{test} : {} absent, lancer `just fixtures`",
        absent.display()
    );
    if std::env::var_os("SVAROG_REQUIRE_FFMPEG").is_some() {
        return Err(said.into());
    }
    eprintln!("{said} ; non joué");
    Ok(None)
}

/// V1 et ses trois plans, puis un fondu sur chacune de leurs deux coupes.
fn shots(author: &mut Author, site: &Site) -> Result<(), Box<dyn StdError>> {
    let video = track(author, "video", "V1")?;
    for (name, at) in [
        ("plan1.mp4", "0/1"),
        ("plan2.mp4", "3/1"),
        ("plan3.mp4", "6/1"),
    ] {
        let media = import(author, site, name)?;
        let source = json!({ "media_id": media, "start": "1/2", "duration": "3/1" });
        let shot = json!({ "op": "insert", "track_id": video, "at": at, "source": source });
        author.call("timeline_edit", &shot)?;
    }
    for at in ["3/1", "6/1"] {
        let fade = json!({
            "op": "set_transition", "track_id": video, "at": at,
            "kind": "cross_fade", "duration": "1/2",
        });
        author.call("timeline_edit", &fade)?;
    }
    Ok(())
}

/// La piste Voix, et la voix posée de 1 s à 11 s.
fn voice(author: &mut Author, site: &Site) -> Result<(), Box<dyn StdError>> {
    let voice = track(author, "audio", "Voix")?;
    let media = import(author, site, "voix.wav")?;
    let source = json!({ "media_id": media, "start": "0/1", "duration": "10/1" });
    let take = json!({ "op": "insert", "track_id": voice, "at": "1/1", "source": source });
    author.call("timeline_edit", &take).map(drop)
}

/// La famille du titre : Arial où le poste l'a, sinon une des libres que
/// les distributions installent. Le rendu refuse une famille absente
/// (`font_not_found`), et tout aperçu du projet avec.
fn family() -> Result<&'static str, Box<dyn StdError>> {
    let index = FontIndex::detect();
    ["Arial", "Liberation Sans", "DejaVu Sans", "Noto Sans"]
        .into_iter()
        .find(|family| index.resolve(family).is_some())
        .ok_or_else(|| "aucune police d'épreuve sur ce poste".into())
}

/// La piste Titres, et le calque « Titre » de 0 à 2 s.
fn title(author: &mut Author) -> Result<(), Box<dyn StdError>> {
    let titles = track(author, "text", "Titres")?;
    let layer = json!({
        "op": "create",
        "track_id": titles,
        "range": { "start": "0/1", "duration": "2/1" },
        "content": "Titre",
        "style": { "font_family": family()?, "size_px": 64, "color": "#ffffffff", "align": "center" },
    });
    author.call("text_layer_edit", &layer).map(drop)
}

/// Le marqueur « revue » à 1,5 s, écrit dans le fichier du projet fermé.
fn mark(project: &Path) -> Result<(), Box<dyn StdError>> {
    rewrite(project, |timeline| {
        let marker = Marker {
            id: timeline.fresh()?,
            at: Timecode::new(3, 2)?,
            label: "revue".to_owned(),
            color: MarkerColor::Green,
            note: None,
        };
        timeline.markers_mut().insert(marker)?;
        Ok(())
    })
}

/// Le projet fermé de `project` relu, changé par `change`, puis réécrit :
/// ce qu'aucun outil publié n'écrit, un marqueur, un lien ou un verrou.
pub fn rewrite(
    project: &Path,
    change: impl FnOnce(&mut Timeline) -> Result<(), Box<dyn StdError>>,
) -> Result<(), Box<dyn StdError>> {
    let mut opened = load(project, &[], &Anywhere)?.project;
    change(&mut opened.timeline)?;
    save(&opened, project)?;
    Ok(())
}

/// Une piste neuve ; rend son identifiant.
pub(super) fn track(
    author: &mut Author,
    kind: &str,
    name: &str,
) -> Result<Value, Box<dyn StdError>> {
    let added = author.call(
        "timeline_edit",
        &json!({ "op": "add_track", "kind": kind, "name": name }),
    )?;
    Ok(added["created_track_ids"][0].clone())
}

/// Importe le média `name` de la racine ; rend son identifiant.
pub(super) fn import(
    author: &mut Author,
    site: &Site,
    name: &str,
) -> Result<Value, Box<dyn StdError>> {
    let path = site.root.join(name);
    let imported = author.call("media_import", &json!({ "path": written(&path)? }))?;
    Ok(imported["media_id"].clone())
}

pub(super) fn written(path: &Path) -> Result<&str, &'static str> {
    path.to_str().ok_or("chemin hors UTF-8")
}
