//! Les exports des réseaux dans la vue Analyse (SV-440) : un CSV écrit
//! par l'épreuve, glissé sur la vue ou choisi par « Importer un export… »,
//! enrichit la fiche du post qu'il nomme, liste ses lignes sans post, et
//! se garde dans le cache de Diffusion.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::DroppedFile;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::Value;

use super::analysis::{folder, open, opened};
use super::memo::Jar;
use super::{NOW, TestResult};
use crate::buffer::paris::to_paris;
use crate::tabs::Tabs;

const DAY: i64 = 86_400;

/// Un export de `TikTok` : le post `p-2` du faux Buffer, par sa date et
/// son titre, et une vidéo que Buffer n'a jamais vue.
fn tiktok(dir: &Path) -> std::io::Result<PathBuf> {
    let day = to_paris(NOW - 2 * DAY);
    let date = format!("{}-{:02}-{:02}", day.year, day.month, day.day);
    let file = dir.join("tiktok.csv");
    let text = format!(
        "Video title,Post time,Total views,Average watch time,Watched full video (%),\
         New followers,For You,Search,Engagement score\n\
         Pourquoi tes crêpes ratent ?,{date},3000,8.4s,21.5%,14,81.2%,9.9%,7\n\
         Une vidéo jamais vue,{date},120,3.1s,4%,0,50%,50%,1\n"
    );
    fs::write(&file, text)?;
    Ok(file)
}

/// Un fichier déposé, que la vue lit elle-même par son chemin.
#[derive(Debug)]
struct Dropped(PathBuf);

impl DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        Err("jamais lu".to_owned())
    }
}

/// Dépose `file` sur la fenêtre.
fn drop_file(harness: &mut Harness<'static, Tabs>, file: &Path) {
    let dropped: Arc<dyn DroppedFile + Send + Sync> = Arc::new(Dropped(file.to_path_buf()));
    harness.input_mut().dropped_files.push(dropped);
    harness.run();
    harness.run();
}

#[test]
fn a_dropped_export_is_said_with_its_lines_without_a_post() -> TestResult {
    let dir = folder("export-depose")?;
    let (mut harness, _runtime) = opened(40, &dir, &Jar::default())?;
    drop_file(&mut harness, &tiktok(&dir)?);
    let said = "tiktok.csv : TikTok, 2 lignes, 1 reliée à un post, 1 sans post.";
    assert!(harness.query_by_label(said).is_some());
    assert!(harness.query_by_label("Lignes sans post").is_some());
    assert!(harness.query_by_label("Une vidéo jamais vue").is_some());
    assert!(harness.query_by_label("ligne 3").is_some());
    assert!(
        harness
            .query_by_label("Colonnes ignorées : Total views, Engagement score.")
            .is_some()
    );
    assert!(
        harness
            .query_by_label("1 post sur 40 avec statistiques détaillées.")
            .is_some()
    );
    fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn the_post_of_a_dropped_export_shows_its_signals_and_what_its_network_lacks() -> TestResult {
    let dir = folder("export-fiche")?;
    let (mut harness, _runtime) = opened(40, &dir, &Jar::default())?;
    drop_file(&mut harness, &tiktok(&dir)?);
    open(&mut harness)?;
    assert!(harness.query_by_label("Statistiques du réseau").is_some());
    assert!(harness.query_by_label("8,4\u{a0}s").is_some());
    assert!(harness.query_by_label("21,5\u{a0}%").is_some());
    assert!(
        harness
            .query_by_label("Pour toi 81,2\u{a0}% · Recherche 9,9\u{a0}%")
            .is_some()
    );
    let lacks = "TikTok n'en donne pas : pourcentage moyen vu, a choisi de regarder, \
                 taux de saut, rétention à 3 s, vues par spectateur.";
    assert!(harness.query_by_label(lacks).is_some());
    fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn a_post_without_export_says_so() -> TestResult {
    let dir = folder("export-absent")?;
    let (mut harness, _runtime) = opened(40, &dir, &Jar::default())?;
    open(&mut harness)?;
    assert!(
        harness
            .query_by_label_contains("Pas encore de statistiques pour ce post")
            .is_some()
    );
    assert!(harness.query_by_label("Aucun export importé.").is_some());
    fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn an_imported_export_is_kept_in_the_cache() -> TestResult {
    let dir = folder("export-cache")?;
    let jar = Jar::default();
    let (mut harness, _runtime) = opened(40, &dir, &jar)?;
    drop_file(&mut harness, &tiktok(&dir)?);
    let file: Value = serde_json::from_slice(&jar.bytes())?;
    assert_eq!(file["archive"]["watch"]["p-2"]["seconds"], 8.4);
    fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn an_archive_or_a_workbook_is_refused_with_what_to_do() -> TestResult {
    let dir = folder("export-zip")?;
    let (mut harness, _runtime) = opened(40, &dir, &Jar::default())?;
    let zip = dir.join("Analytics.zip");
    fs::write(&zip, "PK")?;
    drop_file(&mut harness, &zip);
    assert!(
        harness
            .query_by_label_contains("Analytics.zip : c'est une archive : décompresse-la")
            .is_some()
    );
    fs::remove_dir_all(&dir)?;
    Ok(())
}

/// LE CRITÈRE de SV-440 pour qui ne glisse pas : « Importer un export… »
/// ouvre le sélecteur, et le fichier qu'il rend se lit comme un dépôt.
#[cfg(unix)]
#[test]
fn the_import_button_reads_the_file_the_picker_gives() -> TestResult {
    use std::os::unix::fs::PermissionsExt;
    use std::time::{Duration, Instant};
    let dir = folder("export-bouton")?;
    let (mut harness, _runtime) = opened(40, &dir, &Jar::default())?;
    let csv = tiktok(&dir)?;
    let zenity = dir.join("zenity");
    fs::write(&zenity, format!("#!/bin/sh\necho '{}'\n", csv.display()))?;
    fs::set_permissions(&zenity, fs::Permissions::from_mode(0o755))?;
    harness.state_mut().pick_exports_with(zenity);
    let button = crate::tabs::analytics::IMPORT_EXPORT;
    harness.get_by_label(button).scroll_to_me();
    harness.run();
    harness.get_by_label(button).click();
    let said = "tiktok.csv : TikTok, 2 lignes, 1 reliée à un post, 1 sans post.";
    let deadline = Instant::now() + Duration::from_secs(5);
    while harness.query_by_label(said).is_none() && Instant::now() < deadline {
        harness.run();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(harness.query_by_label(said).is_some());
    fs::remove_dir_all(&dir)?;
    Ok(())
}
