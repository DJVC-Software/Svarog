//! L'index sans sonde ni fichier : une entrée posée à la main, et ce que
//! l'index en dit, en rend ou en refuse.

use std::error::Error as StdError;
use std::path::{Path, PathBuf};

use svarog_timeline::{FrameRate, IdGen, MediaId, Timecode};

use crate::domain::{Error, MediaFingerprint, MediaInfo, Stream};

use super::{MediaEntry, MediaIndex};

type TestResult = Result<(), Box<dyn StdError>>;

// Vecteur de test publié par BLAKE3 : le condensé de l'entrée vide.
const EMPTY: &str = "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262";

/// Un index d'un média : `clip.mp4`, 10 s, vidéo 25 i/s sans son, sous
/// l'identifiant 0.
pub(in crate::index) fn one_entry() -> Result<(MediaIndex, MediaId), Box<dyn StdError>> {
    let mut ids = IdGen::new();
    let id = ids.fresh()?;
    let duration = Timecode::new(10, 1)?;
    let entry = MediaEntry {
        path: PathBuf::from("clip.mp4"),
        fingerprint: MediaFingerprint {
            size: 3,
            head: EMPTY.parse()?,
            tail: EMPTY.parse()?,
            duration,
        },
        info: MediaInfo {
            container: "mov,mp4".to_owned(),
            duration,
            streams: vec![Stream::Video {
                codec: "h264".to_owned(),
                width: 1280,
                height: 720,
                frame_rate: FrameRate::FPS_25,
                pixel_format: "yuv420p".to_owned(),
                color: None,
            }],
            sequence: None,
        },
        proxy: None,
        imported_at: 1_700_000_000,
    };
    let mut index = MediaIndex::default();
    index.entries.insert(id, entry);
    Ok((index, id))
}

#[test]
fn an_unknown_identifier_has_no_entry_no_reference_no_relink_no_proxy_and_no_removal() -> TestResult
{
    let (mut index, _) = one_entry()?;
    let mut ids = IdGen::new();
    let _: MediaId = ids.fresh()?;
    let unknown: MediaId = ids.fresh()?;
    assert!(index.entry(unknown).is_none());
    assert!(index.media_ref(unknown).is_none());
    let refused = index.relink(unknown, Path::new("nowhere.mp4"));
    assert!(
        matches!(&refused, Err(Error::UnknownMedia { id }) if *id == unknown),
        "{refused:?}"
    );
    let refused = index.set_proxy(unknown, PathBuf::from("nowhere-proxy.mp4"));
    assert!(
        matches!(&refused, Err(Error::UnknownMedia { id }) if *id == unknown),
        "{refused:?}"
    );
    let refused = index.remove(unknown);
    assert!(
        matches!(&refused, Err(Error::UnknownMedia { id }) if *id == unknown),
        "{refused:?}"
    );
    assert_eq!(index.iter().len(), 1, "rien n'a été retiré");
    Ok(())
}

#[test]
fn removing_an_entry_returns_it_and_leaves_the_index_without_it() -> TestResult {
    let (mut index, id) = one_entry()?;
    let removed = index.remove(id)?;
    assert_eq!(removed.path, Path::new("clip.mp4"));
    assert!(index.entry(id).is_none());
    assert_eq!(index.iter().len(), 0);
    assert_eq!(index, MediaIndex::default());
    Ok(())
}

/// Le fichier de l'entrée n'existe pas et son empreinte est fausse :
/// réécrire son chemin aboutit quand même, là où `relink` exigerait le
/// contenu.
#[test]
fn rewriting_the_paths_moves_the_media_and_its_proxy_without_reading_them() -> TestResult {
    let (mut index, id) = one_entry()?;
    index.set_proxy(id, PathBuf::from("cache").join("clip-540.mp4"))?;
    index.rewrite_paths(|path| Path::new("ailleurs").join(path));
    let entry = index.entry(id).ok_or("entrée absente")?;
    assert_eq!(entry.path, Path::new("ailleurs").join("clip.mp4"));
    assert_eq!(
        entry.proxy,
        Some(Path::new("ailleurs").join("cache").join("clip-540.mp4"))
    );
    Ok(())
}

#[test]
fn iteration_pairs_each_identifier_with_its_entry() -> TestResult {
    let (index, id) = one_entry()?;
    let listed: Vec<(MediaId, &Path)> = index
        .iter()
        .map(|(id, entry)| (id, entry.path.as_path()))
        .collect();
    assert_eq!(listed, [(id, Path::new("clip.mp4"))]);
    Ok(())
}

#[test]
fn json_keys_the_entries_by_identifier_and_round_trips() -> TestResult {
    let (index, id) = one_entry()?;
    let json = serde_json::to_string(&index)?;
    assert_eq!(
        json,
        format!(
            concat!(
                r#"{{"entries":{{"0":{{"path":"clip.mp4","#,
                r#""fingerprint":{{"size":3,"head":"{EMPTY}","tail":"{EMPTY}","duration":"10/1"}},"#,
                r#""info":{{"container":"mov,mp4","duration":"10/1","streams":[{{"Video":{{"#,
                r#""codec":"h264","width":1280,"height":720,"frame_rate":"25/1","#,
                r#""pixel_format":"yuv420p","color":null}}}}]}},"#,
                r#""proxy":null,"imported_at":1700000000}}}}}}"#
            ),
            EMPTY = EMPTY
        )
    );
    let read: MediaIndex = serde_json::from_str(&json)?;
    assert_eq!(read, index);
    assert_eq!(
        read.entry(id).map(|entry| entry.imported_at),
        Some(1_700_000_000)
    );
    Ok(())
}

#[test]
fn json_refuses_an_unknown_field_on_the_index_and_on_an_entry() -> TestResult {
    let (index, _) = one_entry()?;
    let json = serde_json::to_string(&index)?;
    let extra_root = json.replacen("{\"entries\"", "{\"version\":1,\"entries\"", 1);
    let refused = serde_json::from_str::<MediaIndex>(&extra_root);
    assert!(
        refused.is_err_and(|error| error.to_string().starts_with("unknown field `version`")),
        "la version du schéma appartient au fichier de projet"
    );
    let extra_entry = json.replacen("\"proxy\":null", "\"proxy\":null,\"thumbnail\":null", 1);
    let refused = serde_json::from_str::<MediaIndex>(&extra_entry);
    assert!(
        refused.is_err_and(|error| error.to_string().starts_with("unknown field `thumbnail`")),
        "un champ inconnu d'une entrée n'est pas ignoré en silence"
    );
    Ok(())
}

#[test]
fn the_catalog_carries_every_medium_with_the_duration_that_bounds_a_source() -> TestResult {
    let (index, id) = one_entry()?;
    let catalog = index.catalog();
    let media = catalog.get(id).ok_or("média absent du catalogue")?;
    assert_eq!(media.id, id);
    assert_eq!(media.duration, Timecode::new(10, 1)?);
    assert!(media.has_video);
    assert_eq!(media.audio_channels, 0);
    assert_eq!(media.frame_rate, Some(FrameRate::FPS_25));

    let mut ids = IdGen::new();
    let _: MediaId = ids.fresh()?;
    let unknown: MediaId = ids.fresh()?;
    assert!(catalog.get(unknown).is_none());
    assert!(MediaIndex::default().catalog().get(id).is_none());
    Ok(())
}
