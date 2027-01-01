//! L'album (SV-395) : le dessin n'attend jamais, ce que le disque n'a pas
//! se demande au serveur, et ce que le serveur a rendu se relit du disque
//! au lancement suivant sans lui.

use std::error::Error as StdError;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use egui::Context;
use svarog_timeline::Timecode;

use super::Album;
use crate::domain::{Glance, Medium, Peak, Shot, Sight};

type TestResult = Result<(), Box<dyn StdError>>;

fn medium() -> Result<Medium, Box<dyn StdError>> {
    Ok(Medium {
        id: "1".to_owned(),
        name: Some("plan 1.mp4".to_owned()),
        duration: Timecode::new(10, 1)?,
        generated: None,
        steadying: Vec::new(),
        nested: None,
        progress: None,
        content: None,
    })
}

fn still() -> Result<Glance, Box<dyn StdError>> {
    Ok(Glance::Still {
        media: "1".to_owned(),
        at: Timecode::new(1, 2)?,
    })
}

/// Une image de 4 × 2 pixels rouges.
fn shot() -> Result<Sight, Box<dyn StdError>> {
    Ok(Sight::Still(Shot {
        at: Timecode::new(1, 2)?,
        width: 4,
        height: 2,
        rgba: [255, 0, 0, 255].repeat(8),
    }))
}

/// Un dossier neuf pour l'épreuve `name`.
fn root(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let root = std::env::temp_dir().join(format!("svarog-album-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root)?;
    Ok(root)
}

/// Des images de `album` jusqu'à ce que `done` soit vrai, au plus cinq
/// secondes : le fil de l'album répond entre deux.
fn until(album: &Album, ctx: &Context, done: impl Fn(&Album) -> bool) -> TestResult {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        album.begin(ctx, &[medium()?], Vec::new());
        if done(album) {
            return Ok(());
        }
        if Instant::now() > deadline {
            return Err("l'album n'a jamais répondu".into());
        }
        thread::sleep(Duration::from_millis(5));
    }
}

/// La première demande rend tout de suite, sans image : la case se
/// dessine vide pendant que le disque est lu.
#[test]
fn a_missing_picture_is_drawn_empty_at_once_then_asked_of_the_server() -> TestResult {
    let (ctx, album) = (Context::default(), Album::new(None));
    album.begin(&ctx, &[medium()?], Vec::new());
    assert!(album.still(&ctx, &still()?).is_none());
    let glance = still()?;
    until(&album, &ctx, |album| {
        album.still(&ctx, &glance).is_none() && album.wanted() == [glance.clone()]
    })
}

#[test]
fn a_picture_received_is_read_back_from_disk_by_the_next_album() -> TestResult {
    let (ctx, root) = (Context::default(), root("disque")?);
    let first = Album::new(Some(root.clone()));
    first.begin(&ctx, &[medium()?], vec![(still()?, Ok(shot()?))]);
    let glance = still()?;
    until(&first, &ctx, |album| album.still(&ctx, &glance).is_some())?;
    drop(first);
    let next = Album::new(Some(root.clone()));
    next.begin(&ctx, &[medium()?], Vec::new());
    until(&next, &ctx, |album| album.still(&ctx, &glance).is_some())?;
    assert!(
        next.wanted().is_empty(),
        "rien n'a été redemandé au serveur"
    );
    std::fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn peaks_received_are_read_back_from_disk_as_they_were() -> TestResult {
    let (ctx, root) = (Context::default(), root("pics")?);
    let wave = Glance::Wave {
        media: "1".to_owned(),
        buckets: 2,
    };
    let peaks = vec![
        Peak {
            min: -125,
            max: 120,
            rms: 88,
        },
        Peak {
            min: -3,
            max: 4,
            rms: 2,
        },
    ];
    let first = Album::new(Some(root.clone()));
    first.begin(
        &ctx,
        &[medium()?],
        vec![(wave.clone(), Ok(Sight::Wave(peaks.clone())))],
    );
    until(&first, &ctx, |album| album.wave(&ctx, &wave).is_some())?;
    drop(first);
    let next = Album::new(Some(root.clone()));
    let read = std::cell::RefCell::new(None);
    until(&next, &ctx, |album| {
        *read.borrow_mut() = album.wave(&ctx, &wave);
        read.borrow().is_some()
    })?;
    assert_eq!(read.borrow().as_deref(), Some(peaks.as_slice()));
    std::fs::remove_dir_all(root)?;
    Ok(())
}

/// Un refus du serveur n'est pas redemandé à chaque image.
#[test]
fn a_refused_glance_is_not_asked_again() -> TestResult {
    let (ctx, album) = (Context::default(), Album::new(None));
    let glance = still()?;
    album.begin(
        &ctx,
        &[medium()?],
        vec![(glance.clone(), Err(crate::domain::Said::Unexpected))],
    );
    thread::sleep(Duration::from_millis(50));
    album.begin(&ctx, &[medium()?], Vec::new());
    assert!(album.still(&ctx, &glance).is_none());
    assert!(album.wanted().is_empty());
    Ok(())
}
