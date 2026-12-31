//! Un sujet qui bouge, par le protocole (SV-486) : un cadre simulé
//! descend vers le bas de l'image, `fix` écarte chaque réplique et le
//! titre, mesurés sur le plan des sous-titres et sur une image rendue.

use std::fs;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};

use svarog_render::{AssStyle, CaptionPlan, FontIndex, caption_plan};
use svarog_timeline::{Bottom, CaptionHeight, Timecode};

use crate::testing::{self, Machine, Session, Workspace};

use super::checks::{laid, mounted, tone};
use super::*;

/// Le suivi : 10 images par seconde pendant 2 s, le sujet de x 25 à 75 %,
/// haut de 10 %, qui descend de 60 à 88,5 %.
const FPS: u64 = 10;

/// Trois répliques sur les deux secondes.
const SRT: &str = "1\n00:00:00,000 --> 00:00:00,600\nOn commence\n\n\
                   2\n00:00:00,600 --> 00:00:01,300\nIl descend encore\n\n\
                   3\n00:00:01,300 --> 00:00:02,000\nIl arrive en bas\n";

/// Le haut de la boîte de l'image `frame`, en pour cent.
fn top(frame: u64) -> f64 {
    60.0 + 1.5 * f64::from(u32::try_from(frame).unwrap_or(0))
}

/// Le fichier de suivi écrit dans `dir`.
fn track_file(dir: &Path) -> Result<PathBuf, Box<dyn StdError>> {
    let frames: Vec<Value> = (0..2 * FPS)
        .map(|frame| {
            json!({ "f": frame, "boxes": [
                { "id": "tete", "x": 25.0, "y": top(frame), "w": 50.0, "h": 10.0 }] })
        })
        .collect();
    let path = dir.join("suivi.json");
    let written = json!({ "fps": FPS, "width": 1080, "height": 1920, "frames": frames });
    fs::write(&path, written.to_string())?;
    Ok(path)
}

/// Un projet vertical de deux secondes, ses sous-titres incrustés au bas
/// de l'image, un titre en bas la dernière seconde.
async fn subtitled(machine: &Machine, workspace: &Workspace) -> Result<Session, Box<dyn StdError>> {
    let voice = tone(machine.ffmpeg(), workspace.path(), (440, 2, 0))?;
    let server = testing::server_with(workspace.path(), machine.engine())?;
    let mut session = Session::serve(server);
    let titles = json!({ "op": "add_track", "kind": "text", "name": "Titres" });
    mounted(
        &mut session,
        workspace,
        vec![titles, laid("Voix A", "0", &voice, "2")],
    )
    .await?;
    let style = json!({ "font": "Liberation Sans", "size": 64, "margin": 150 });
    let set = json!({ "language": "fr", "mode": "burn_in", "style": style, "srt": SRT });
    let attached = session.call("subtitles_set", set).await?;
    assert_ne!(attached["isError"], json!(true), "{attached}");
    let title = json!({ "op": "create", "track": "Titres",
        "range": { "start": "1", "duration": "1" }, "content": "En bas",
        "position": { "x": "1/2", "y": "9/10" },
        "style": { "font_family": "Liberation Sans", "size_px": 48, "align": "center" } });
    let created = session.call("text_layer_edit", title).await?;
    assert_ne!(created["isError"], json!(true), "{created}");
    Ok(session)
}

/// La réponse du contrôle sous `arguments`.
async fn inspected(session: &mut Session, arguments: Value) -> Result<Value, Box<dyn StdError>> {
    let result = session.call("timeline_inspect", arguments).await?;
    assert_ne!(result["isError"], json!(true), "{result}");
    Ok(result["structuredContent"].clone())
}

/// Les codes des alertes de `response`.
fn codes(response: &Value) -> Vec<String> {
    let alerts = response["alerts"].as_array().cloned().unwrap_or_default();
    alerts
        .iter()
        .filter_map(|alert| alert["code"].as_str().map(str::to_owned))
        .collect()
}

/// Le style des sous-titres que `subtitles_get` rend, dans les mots du
/// rendu.
async fn style_read(session: &mut Session) -> Result<AssStyle, Box<dyn StdError>> {
    let read = session
        .call("subtitles_get", json!({ "language": "fr" }))
        .await?;
    let style = &read["structuredContent"]["style"];
    let positions = style["positions"].as_array().ok_or("positions")?;
    let instant = |value: &Value| Timecode::from_decimal(value.as_str().unwrap_or("x"));
    let positions = positions
        .iter()
        .map(|position| {
            Ok(CaptionHeight {
                from: instant(&position["from"])?,
                to: instant(&position["to"])?,
                y: Bottom::new(i32::try_from(position["y"].as_i64().unwrap_or(-1))?)?,
            })
        })
        .collect::<Result<Vec<_>, Box<dyn StdError>>>()?;
    Ok(AssStyle {
        font: "Liberation Sans".to_owned(),
        size: NonZeroU32::new(64).ok_or("corps")?,
        margin: 150,
        preset: None,
        karaoke: None,
        positions,
    })
}

/// Les lignes de chaque instant de `plan`, en pixels : haut, bas, gauche,
/// droite ; et ses instants en images du suivi.
fn covered(plan: &CaptionPlan, fonts: &FontIndex) -> bool {
    let face = fonts.caption_face(&plan.font, SRT);
    let line = face.ass_size(plan.size);
    plan.beats.iter().any(|beat| {
        let frames = (beat.start * FPS / 100)..(beat.end * FPS).div_ceil(100);
        beat.lines.iter().any(|written| {
            let half = face.width(&written.text, plan.size) / 2;
            let (x, bottom) = written.at;
            let text = (x - half, bottom - line, x + half, bottom);
            frames
                .clone()
                .any(|frame| overlaps(text, frame, plan.frame))
        })
    })
}

/// Vrai si `text`, en pixels, recouvre la boîte de l'image `frame`.
fn overlaps(
    (left, top_px, right, bottom): (u32, u32, u32, u32),
    frame: u64,
    size: (u32, u32),
) -> bool {
    let (width, height) = (f64::from(size.0), f64::from(size.1));
    let (box_left, box_right) = (0.25 * width, 0.75 * width);
    let box_top = top(frame) / 100.0 * height;
    let box_bottom = box_top + 0.1 * height;
    f64::from(left) < box_right
        && box_left < f64::from(right)
        && f64::from(top_px) < box_bottom
        && box_top < f64::from(bottom)
}

/// Le projet de [`subtitled`], ses textes écartés du sujet par `fix` :
/// la session, et le contrôle d'avant.
async fn lifted(
    machine: &Machine,
    workspace: &Workspace,
) -> Result<(Session, Value), Box<dyn StdError>> {
    let mut session = subtitled(machine, workspace).await?;
    let path = track_file(workspace.path())?;
    let avoid = json!([{ "track_file": path.to_string_lossy() }]);
    let before = inspected(&mut session, json!({ "checks": true, "avoid": avoid })).await?;
    let fixing = json!({ "checks": true, "avoid": avoid, "fix": true });
    let fixed = inspected(&mut session, fixing).await?;
    assert_eq!(fixed["warnings"], json!([]), "{fixed}");
    Ok((session, before))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fix_clears_every_alert_of_a_subject_that_moves_down() -> TestResult {
    let Some(machine) = Machine::detect().await? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let (mut session, before) = lifted(&machine, &workspace).await?;
    for code in ["subtitles_over_subject", "text_over_subject"] {
        assert!(codes(&before).contains(&code.to_owned()), "{before}");
    }
    let path = workspace.path().join("suivi.json");
    let watched = json!({ "checks": true, "avoid": [{ "track_file": path.to_string_lossy() }] });
    let after = inspected(&mut session, watched).await?;
    session.end().await?;
    let over = codes(&after)
        .into_iter()
        .filter(|code| code.ends_with("over_subject"));
    assert_eq!(over.count(), 0, "{after}");
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn no_lifted_cue_of_the_plan_covers_the_subject() -> TestResult {
    let Some(machine) = Machine::detect().await? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let (mut session, _) = lifted(&machine, &workspace).await?;
    let style = style_read(&mut session).await?;
    session.end().await?;
    let fonts = FontIndex::detect();
    let face = fonts.caption_face(&style.font, SRT);
    let plan = caption_plan(SRT, &style, (1080, 1920), &face)?;
    assert!(
        !covered(&plan, &fonts),
        "aucune réplique du plan ne couvre le sujet"
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_lifted_cue_keeps_one_height_from_its_start_to_its_end() -> TestResult {
    let Some(machine) = Machine::detect().await? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let (mut session, _) = lifted(&machine, &workspace).await?;
    let style = style_read(&mut session).await?;
    session.end().await?;
    assert!(
        !style.positions.is_empty(),
        "la dernière réplique est levée"
    );
    let cues = svarog_render::srt_cues(SRT)?;
    for position in &style.positions {
        let own = |cue: &svarog_timeline::Cue| {
            cue.span.start() == position.from && cue.span.end() == position.to
        };
        assert!(cues.iter().any(own), "{position:?}");
    }
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_rendered_text_of_a_lifted_cue_stays_off_the_subject() -> TestResult {
    let Some(machine) = Machine::detect().await? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let (mut session, _) = lifted(&machine, &workspace).await?;
    let rendered = rendered(&mut session, &workspace, "1.8").await?;
    session.end().await?;
    assert_text_clear_of_the_box(&rendered, 18);
    Ok(())
}

/// L'image de `at`, sous-titres incrustés, écrite dans `workspace`, en
/// niveaux de gris : sa largeur, sa hauteur et ses pixels.
async fn rendered(
    session: &mut Session,
    workspace: &Workspace,
    at: &str,
) -> Result<(u32, u32, Vec<u8>), Box<dyn StdError>> {
    let output = workspace.path().join("image.png");
    let asked = json!({ "op": "frame", "at": at, "output": output.to_string_lossy(),
        "subtitle_language": "fr" });
    let result = session.call("preview", asked).await?;
    assert_ne!(result["isError"], json!(true), "{result}");
    let decoder = png::Decoder::new(std::io::BufReader::new(fs::File::open(&output)?));
    let mut reader = decoder.read_info()?;
    let mut buffer = vec![0; reader.output_buffer_size().ok_or("taille")?];
    let info = reader.next_frame(&mut buffer)?;
    let channels = info.color_type.samples();
    let gray = buffer[..info.buffer_size()]
        .chunks(channels)
        .map(|pixel| pixel.iter().take(3).copied().max().unwrap_or(0))
        .collect();
    Ok((info.width, info.height, gray))
}

/// Des pixels de texte à l'image, aucun dans la boîte de l'image `frame`.
fn assert_text_clear_of_the_box((width, height, gray): &(u32, u32, Vec<u8>), frame: u64) {
    let bright = |x: u32, y: u32| gray[(y * width + x) as usize] > 128;
    let lit = (0..*height).flat_map(|y| (0..*width).map(move |x| (x, y)));
    let lit: Vec<(u32, u32)> = lit.filter(|(x, y)| bright(*x, *y)).collect();
    assert!(!lit.is_empty(), "le texte est rendu");
    let inside = lit
        .iter()
        .filter(|(x, y)| overlaps((*x, *y, x + 1, y + 1), frame, (*width, *height)))
        .count();
    assert_eq!(inside, 0, "aucun pixel de texte dans le cadre du sujet");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_subject_filling_the_safe_zone_keeps_each_cue_inside_it_with_a_warning() -> TestResult {
    let Some(machine) = Machine::detect().await? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let mut session = subtitled(&machine, &workspace).await?;
    let frames: Vec<Value> = (0..2 * FPS)
        .map(|frame| json!({ "f": frame, "boxes": [{ "x": 0, "y": 5, "w": 100, "h": 90 }] }))
        .collect();
    let path = workspace.path().join("plein.json");
    fs::write(&path, json!({ "fps": FPS, "frames": frames }).to_string())?;
    let fixing = json!({ "checks": true, "network": "tiktok", "fix": true,
        "avoid": [{ "track_file": path.to_string_lossy() }] });
    let fixed = inspected(&mut session, fixing).await?;
    let warnings = fixed["warnings"].as_array().ok_or("warnings")?;
    assert_eq!(warnings.len(), 3, "{fixed}");
    assert!(
        warnings
            .iter()
            .all(|warning| warning["code"] == "subject_not_cleared")
    );
    let style = style_read(&mut session).await?;
    session.end().await?;
    // TikTok couvre les 10 % du haut et les 20 % du bas : chaque réplique
    // reste entre les deux, au pire de 1 % près au-dessus de la marge.
    assert_eq!(style.positions.len(), 3);
    assert!(
        style
            .positions
            .iter()
            .all(|position| (15..=80).contains(&position.y.value()))
    );
    Ok(())
}

#[tokio::test]
async fn a_track_file_is_refused_outside_the_roots_before_any_read_and_when_malformed() -> TestResult
{
    let workspace = Workspace::new()?;
    let mut session = Session::serve(testing::server(workspace.path())?);
    let outside = std::env::temp_dir().join("svarog-absent-hors-racine.json");
    let malformed = workspace.path().join("faux.json");
    fs::write(&malformed, r#"{"fps": 24, "keys": []}"#)?;
    for (path, code) in [
        (outside, "path_outside_roots"),
        (malformed, "invalid_track_file"),
    ] {
        let asked = json!({ "checks": true, "avoid": [{ "track_file": path.to_string_lossy() }] });
        let result = session.call("timeline_inspect", asked).await?;
        assert_eq!(result["structuredContent"]["code"], json!(code), "{result}");
    }
    session.end().await?;
    Ok(())
}
