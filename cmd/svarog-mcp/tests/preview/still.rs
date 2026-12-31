//! L'image enregistrée par `preview` avec `output` (SV-448), contre le
//! vrai serveur : un PNG au cadre entier du projet, dont ffprobe lit les
//! dimensions, et dont les pixels sont ceux de la trame que le port rend
//! au même instant, à la même largeur — sans perte, rien ne les sépare.

use std::fs;
use std::io::Cursor;
use std::path::Path;

use serde_json::json;
use svarog_timeline::Timecode;

use crate::agent::{Agent, Outcome, written};
use crate::client::TestResult;
use crate::machine::{fixture, loaded, machine};
use crate::{FIXTURE, test_dir};

/// LE CRITÈRE de l'image : écrite en PNG au chemin donné, en 1920 × 1080
/// sur un projet 1920 × 1080, pixel pour pixel la trame du port ; la
/// réponse dit le fichier et ses dimensions, sans bloc image.
///
/// Mutation qui la fait tomber : la trame rendue à la taille `small`
/// (`tools/preview/sight.rs`, `full`).
#[test]
fn a_saved_image_is_a_png_at_the_project_frame_pixel_for_pixel() -> TestResult {
    let Some(machine) = machine("preview_still")? else {
        return Ok(());
    };
    let dir = test_dir("image")?;
    let media = fixture(FIXTURE, &dir)?;
    let mut agent = Agent::start(&dir)?;
    agent.montage(&dir, &media, 4)?;
    let output = dir.join("vignette.png");
    let ask = json!({ "op": "frame", "at": "2/1", "output": written(&output) });
    let report = agent.done("preview", &ask)?;
    assert_eq!(report["output"], json!(written(&output)));
    assert_eq!(
        (&report["width"], &report["height"]),
        (&json!(1920), &json!(1080))
    );
    agent.done("project_save", &json!({}))?;
    agent.end()?;
    let bytes = fs::read(&output)?;
    assert_eq!(machine.probed(&bytes, &dir)?, "png,1920,1080", "ffprobe");
    let mut reader = png::Decoder::new(Cursor::new(&bytes)).read_info()?;
    let mut pixels = vec![0; reader.output_buffer_size().ok_or("PNG sans taille")?];
    reader.next_frame(&mut pixels)?;
    let project = loaded(&dir.join("apercu.svarog"))?;
    let ported = machine.rendered(&project, Timecode::new(2, 1)?, 1920)?;
    assert!(
        pixels == ported.data.as_ref(),
        "le PNG n'est pas la trame du port"
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Une réplique de 1 à 3 s, en karaoké, sous `fr`.
const SRT: &str = "1\n00:00:01,000 --> 00:00:02,000\nUn mot\n\n\
                   2\n00:00:02,000 --> 00:00:03,000\nencore\n";

/// Les pixels du PNG que `preview` écrit à `at`, avec `language` s'il
/// est donné.
fn saved(agent: &mut Agent, output: &Path, at: &str, language: Option<&str>) -> Outcome<Vec<u8>> {
    let mut ask = json!({ "op": "frame", "at": at, "output": written(output) });
    if let Some(language) = language {
        ask["subtitle_language"] = json!(language);
    }
    agent.done("preview", &ask)?;
    let bytes = fs::read(output)?;
    let mut reader = png::Decoder::new(Cursor::new(&bytes)).read_info()?;
    let mut pixels = vec![0; reader.output_buffer_size().ok_or("PNG sans taille")?];
    reader.next_frame(&mut pixels)?;
    Ok(pixels)
}

/// LE DÉFAUT DE SV-455, vu par la recette d'épisode : la vignette d'une
/// langue incrustée porte la réplique de son instant, et hors réplique
/// elle est la trame nue. Avant le ticket, `subtitle_language` n'était
/// pas du schéma, et l'image n'avait aucun moyen de porter les
/// sous-titres. L'identité au pixel avec l'export se mesure contre le
/// moteur (`render/tests/preview/captions.rs`).
#[test]
fn a_saved_image_carries_the_burnt_in_subtitles_of_the_named_language() -> TestResult {
    let Some(_machine) = machine("preview_still_subtitles")? else {
        return Ok(());
    };
    let dir = test_dir("image-sous-titres")?;
    let media = fixture(FIXTURE, &dir)?;
    let mut agent = Agent::start(&dir)?;
    agent.montage(&dir, &media, 4)?;
    let karaoke = json!({ "words_per_group": 2, "accent": "#ffd400ff",
        "scale_percent": 115, "entrance": "pop" });
    let style = json!({ "font": "Liberation Sans", "size": 64, "margin": 60,
        "karaoke": karaoke });
    let attach = json!({ "language": "fr", "mode": "burn_in", "style": style, "srt": SRT });
    agent.done("subtitles_set", &attach)?;
    let output = dir.join("vignette.png");
    let spoken = saved(&mut agent, &output, "3/2", Some("fr"))?;
    let bare = saved(&mut agent, &output, "3/2", None)?;
    let after = saved(&mut agent, &output, "37/10", Some("fr"))?;
    let bare_after = saved(&mut agent, &output, "37/10", None)?;
    agent.end()?;
    assert!(spoken != bare, "à 1,5 s, la réplique manque à l'image");
    assert!(
        after == bare_after,
        "à 3,7 s, hors réplique, l'image a changé"
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
