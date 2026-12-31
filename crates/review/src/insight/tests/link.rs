//! Le lien d'un post publié à son projet : le `.svarog` à côté du
//! fichier publié.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use crate::insight::Link;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Un dossier neuf, propre à l'épreuve `name`.
fn folder(name: &str) -> std::io::Result<PathBuf> {
    let dir = std::env::temp_dir()
        .join(format!("svarog-insight-{name}-{}", std::process::id()))
        .join("Série cuisine");
    // Absent au premier passage : rien à retirer n'est pas un échec.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("exports"))?;
    Ok(dir)
}

const PROJECT: &str = r#"{"timeline":{"settings":{"resolution":[1920,1080]},"tracks":[
  {"kind":"Video","clips":[{"position":"0/1","source":{"duration":"12/1"}}]}]}}"#;

#[test]
fn the_newest_project_above_the_export_is_read_with_its_folder_as_series() -> TestResult {
    let dir = folder("au-dessus")?;
    fs::write(dir.join("ancien.svarog"), "{}")?;
    let old = SystemTime::now() - Duration::from_secs(3_600);
    fs::File::options()
        .write(true)
        .open(dir.join("ancien.svarog"))?
        .set_modified(old)?;
    fs::write(dir.join("recette.svarog"), PROJECT)?;
    let link = Link::new("p1".into(), &dir.join("exports").join("final.mp4"));
    let video = link.video.ok_or("projet non lu")?;
    assert_eq!(video.project, dir.join("recette.svarog"));
    assert_eq!(video.series, "Série cuisine");
    assert!((video.seconds - 12.0).abs() < 1e-9);
    fs::remove_dir_all(dir.parent().ok_or("racine")?)?;
    Ok(())
}

#[test]
fn a_file_with_no_project_near_it_is_linked_without_a_video() -> TestResult {
    let dir = folder("seul")?;
    let link = Link::new("p1".into(), &dir.join("exports").join("final.mp4"));
    assert_eq!(link.post, "p1");
    assert!(link.video.is_none());
    fs::remove_dir_all(dir.parent().ok_or("racine")?)?;
    Ok(())
}

/// Le lien garde l'identité du fichier publié, celle que l'empreinte
/// d'un média importé lui donnerait (SV-439).
#[test]
fn a_published_file_is_linked_with_its_print() -> TestResult {
    let dir = folder("empreinte")?;
    let file = dir.join("exports").join("final.mp4");
    fs::write(&file, b"une video")?;
    let link = Link::new("p1".into(), &file);
    let print = svarog_media::fingerprint(&file, svarog_timeline::Timecode::ZERO)?;
    let expected = format!("{}:{}:{}", print.size, print.head, print.tail);
    assert_eq!(link.print, Some(expected));
    fs::remove_dir_all(dir.parent().ok_or("racine")?)?;
    Ok(())
}
