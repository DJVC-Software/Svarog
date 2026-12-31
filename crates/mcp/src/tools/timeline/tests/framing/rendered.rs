//! Le recadrage mesuré sur des images rendues par `preview`, et le
//! punch-in sur une réplique.

use std::fs;

use super::*;

/// L'image de `at`, rendue sous `workspace` : sa largeur, sa hauteur, et
/// la luminosité de chaque pixel.
async fn frame_at(
    session: &mut Session,
    workspace: &Workspace,
    at: &str,
) -> Result<(u32, u32, Vec<u8>), Box<dyn StdError>> {
    let output = workspace.path().join(format!("image-{at}.png"));
    let asked = json!({ "op": "frame", "at": at, "output": output.to_string_lossy() });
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

/// Le centre des pixels blancs, en fractions de l'image.
fn white_center((width, height, gray): &(u32, u32, Vec<u8>)) -> Option<(f64, f64)> {
    let (mut sum, mut count) = ((0.0, 0.0), 0.0);
    for (rank, value) in gray.iter().enumerate() {
        if *value > 200 {
            let rank = u32::try_from(rank).ok()?;
            sum.0 += f64::from(rank % width) + 0.5;
            sum.1 += f64::from(rank / width) + 0.5;
            count += 1.0;
        }
    }
    (count > 0.0).then(|| {
        (
            sum.0 / count / f64::from(*width),
            sum.1 / count / f64::from(*height),
        )
    })
}

/// Vrai si un pixel des quatre bords est noir.
fn black_edge((width, height, gray): &(u32, u32, Vec<u8>)) -> bool {
    let (width, height) = (*width as usize, *height as usize);
    let dark = |x: usize, y: usize| gray[y * width + x] < 60;
    (0..width).any(|x| dark(x, 0) || dark(x, height - 1))
        || (0..height).any(|y| dark(0, y) || dark(width - 1, y))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn on_rendered_frames_the_subject_sits_in_the_zone_with_no_black_edge() -> TestResult {
    let Some(machine) = Machine::detect().await? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let (mut session, clip) = framed(&machine, &workspace).await?;
    let path = track_file(workspace.path())?;
    let answer = follow(&mut session, &clip, json!({ "track_file": path })).await?;
    assert_ne!(answer["isError"], json!(true), "{answer}");
    for at in ["0", "0.48", "1", "1.6"] {
        let image = frame_at(&mut session, &workspace, at).await?;
        let (x, y) = white_center(&image).ok_or("le sujet est à l'image")?;
        assert!(
            within(x, (0.45, 0.55)) && within(y, (0.45, 0.55)),
            "à {at} : {x}, {y}"
        );
        assert!(!black_edge(&image), "à {at} : un bord noir se voit");
    }
    session.end().await?;
    Ok(())
}

/// Deux répliques : la seconde de 0,8 à 1,6 s.
const SRT: &str = "1\n00:00:00,000 --> 00:00:00,600\nAvant\n\n\
                   2\n00:00:00,800 --> 00:00:01,600\nLe punch\n";

/// L'échelle de `transform` : la base avant la réplique 2, ×1,5 pendant,
/// une entrée progressive qui commence au début de la réplique, la base
/// après.
fn assert_punched(transform: &Transform) -> TestResult {
    let scale_at = |seconds: (i64, u32)| -> Result<i32, Box<dyn StdError>> {
        Ok(transform
            .at(Timecode::new(seconds.0, seconds.1)?)?
            .scale
            .value())
    };
    let (base, peak) = (scale_at((2, 5))?, scale_at((6, 5))?);
    assert!(
        (peak * 2 - base * 3).abs() <= 3,
        "zoom ×1,5 : {base} puis {peak}"
    );
    assert_eq!(scale_at((19, 10))?, base, "revenu après la réplique");
    let entering = scale_at((9, 10))?;
    assert!(
        base < entering && entering < peak,
        "l'entrée est progressive"
    );
    let keys = transform.scale.keys();
    assert_eq!(keys.first().map(|key| key.at), Some(Timecode::new(4, 5)?));
    assert!(
        keys.iter()
            .any(|key| key.ease == svarog_timeline::Ease::Ease)
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_punch_in_zooms_on_the_subject_for_its_cue_and_eases_in_and_out() -> TestResult {
    let Some(machine) = Machine::detect().await? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let (mut session, clip) = framed(&machine, &workspace).await?;
    let set = json!({ "language": "fr", "mode": "sidecar", "srt": SRT });
    let attached = session.call("subtitles_set", set).await?;
    assert_ne!(attached["isError"], json!(true), "{attached}");
    let path = track_file(workspace.path())?;
    let punch = json!({ "cue": 2, "zoom": 150, "ease": "0.2" });
    let answer = follow(
        &mut session,
        &clip,
        json!({ "track_file": path, "punch_in": punch }),
    )
    .await?;
    assert_ne!(answer["isError"], json!(true), "{answer}");
    let transform = transform(&mut session).await?;
    let image = frame_at(&mut session, &workspace, "1.2").await?;
    session.end().await?;
    assert_punched(&transform)?;
    for frame in 0..2 * FPS {
        let ((x, y), covered) = landing(&transform, frame)?;
        assert!(
            within(x, (0.45, 0.55)) && within(y, (0.45, 0.55)),
            "image {frame}"
        );
        assert!(covered, "image {frame}");
    }
    let (x, _) = white_center(&image).ok_or("le sujet est à l'image")?;
    assert!(
        within(x, (0.45, 0.55)) && !black_edge(&image),
        "rendu à 1,2 s : {x}"
    );
    Ok(())
}
