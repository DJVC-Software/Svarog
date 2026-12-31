//! Le pourcentage vu relatif à la durée (SV-460), sur des exports CSV
//! écrits par l'épreuve, importés comme la fenêtre les importe, puis
//! analysés.

use std::error::Error;
use std::fmt::Write as _;

use super::engine::NOW;
use super::fdr::Draw;
use crate::buffer::tests::{account, post, survey};
use crate::insight::catalog::Catalog;
use crate::insight::engine::retention::Basis;
use crate::insight::engine::{Factor, Measure, Study, study};
use crate::insight::export::{Known, import};
use crate::insight::labels::{Axis, Tags};
use crate::insight::project::Video;
use crate::insight::traits::samples;
use crate::insight::watch::Watch;
use crate::insight::{Archive, Link};

type TestResult = Result<(), Box<dyn Error>>;

const DAY: i64 = 86_400;

/// Un post de l'épreuve : son accroche posée à la main, sa vidéo s'il
/// vient de Svarog, et ses cellules dans l'export, après son identifiant.
#[derive(Default)]
pub(super) struct Row {
    pub hook: Option<&'static str>,
    pub video: Option<Video>,
    pub cells: String,
}

/// Le lien du post `rank` sur `network`.
fn link(network: &str, rank: usize) -> String {
    match network {
        "youtube" => format!("https://www.youtube.com/shorts/vid{rank:04}"),
        _ => format!("https://instagram.com/reel/r{rank:04}"),
    }
}

/// L'export de `rows`, à la manière du réseau : `YouTube` Studio les dit
/// par identifiant, Meta par lien permanent.
fn export(network: &str, stats: &str, rows: &[Row]) -> String {
    let youtube = network == "youtube";
    let mut text = format!(
        "{},{stats}\n",
        if youtube { "Content" } else { "Permalink" }
    );
    for (rank, row) in rows.iter().enumerate() {
        let id = if youtube {
            format!("vid{rank:04}")
        } else {
            format!("https://www.instagram.com/reel/r{rank:04}/")
        };
        let _ = writeln!(text, "{id},{}", row.cells);
    }
    text
}

/// L'analyse d'un compte de `network` dont les posts sont `rows`, un par
/// jour, et l'export de colonnes `stats` importé.
pub(super) fn analysed(network: &str, stats: &str, rows: &[Row]) -> Result<Study, Box<dyn Error>> {
    let mut archive = Archive::default();
    let posts = (0..rows.len()).map(|rank| {
        let mut one = post("a", NOW - (4 + i64::try_from(rank)?) * DAY, 1_000.0, 1.0);
        one.sheet.id = format!("p-{rank}");
        one.sheet.link = link(network, rank);
        Ok(one)
    });
    let posts = posts.collect::<Result<Vec<_>, std::num::TryFromIntError>>()?;
    archive.record(&survey(NOW, Vec::new(), posts));
    let known: Vec<Known<'_>> = archive
        .entries
        .iter()
        .map(|entry| Known {
            key: &entry.key,
            network,
            at: entry.post.at,
            link: &entry.post.sheet.link,
            text: &entry.post.sheet.text,
        })
        .collect();
    let imported = import(export(network, stats, rows).as_bytes(), &known)?;
    if imported.matched.len() != rows.len() {
        return Err(format!("{} lignes reliées", imported.matched.len()).into());
    }
    archive.watched(imported.matched);
    dressed(&mut archive, rows);
    let found = samples(&archive, &[account("a", network)], &Catalog::shipped()?);
    Ok(study(found, NOW))
}

/// Pose l'accroche et la vidéo de chaque post.
fn dressed(archive: &mut Archive, rows: &[Row]) {
    for (rank, row) in rows.iter().enumerate() {
        let key = format!("p-{rank}");
        if let Some(hook) = row.hook {
            let mut tags = Tags::default();
            tags.set(Axis::Hook, Some(hook.into()));
            archive.relabel(|labels| {
                labels.hand.insert(key.clone(), tags);
            });
        }
        if let Some(video) = &row.video {
            archive.link(vec![Link {
                post: key,
                file: "final.mp4".into(),
                video: Some(video.clone()),
                print: None,
            }]);
        }
    }
}

/// La pente des moindres carrés de `y` sur `x`.
fn slope(points: &[(f64, f64)]) -> f64 {
    #[expect(clippy::cast_precision_loss, reason = "quelques dizaines de points")]
    let count = points.len() as f64;
    let (mx, my) = points
        .iter()
        .fold((0.0, 0.0), |(a, b), (x, y)| (a + x / count, b + y / count));
    let up: f64 = points.iter().map(|(x, y)| (x - mx) * (y - my)).sum();
    let down: f64 = points.iter().map(|(x, _)| (x - mx).powi(2)).sum();
    up / down
}

/// `count` vidéos de 10 s à 4 min dont le % vu ne dépend que de la durée :
/// `logit(% vu) = 1,5 − 0,9 ln(durée / 10)`, plus un bruit d'écart type
/// 0,3. Les cellules : durée moyenne vue, % moyen vu.
fn by_duration(draw: &mut Draw, count: usize) -> Vec<Row> {
    (0..count)
        .map(|_| {
            let length = 10.0 * 24_f64.powf(draw.next());
            let logit = 1.5 - 0.9 * (length / 10.0).ln() + 0.3 * draw.normal();
            let percent = 100.0 / (1.0 + (-logit).exp());
            Row {
                cells: format!("{:.2},{percent:.2}", length * percent / 100.0),
                ..Row::default()
            }
        })
        .collect()
}

const WATCHED: &str = "Average view duration,Average percentage viewed (%)";

#[test]
fn when_only_duration_plays_the_relative_percentage_has_no_slope() -> TestResult {
    for seed in 1..=8 {
        let study = analysed("youtube", WATCHED, &by_duration(&mut Draw(seed), 60))?;
        let (mut raw, mut relative) = (Vec::new(), Vec::new());
        for sample in &study.samples {
            let seen = sample.seen;
            let (Some(length), Some(percent)) = (seen.length, seen.percent) else {
                return Err("chaque post a sa durée et son % vu".into());
            };
            let ratio = seen.relative.ok_or("chaque post a son % relatif")?;
            assert_eq!(seen.basis, Some(Basis::Curve), "60 posts : la courbe");
            assert!(sample.knows(Factor::RelativeRetention));
            raw.push((length.ln(), percent.ln()));
            relative.push((length.ln(), ratio.ln()));
        }
        let (raw, relative) = (slope(&raw), slope(&relative));
        assert!(
            raw < -0.3,
            "graine {seed} : le % brut baisse avec la durée ({raw:.3})"
        );
        assert!(
            relative.abs() < 0.05,
            "graine {seed} : le % relatif n'a plus de pente ({relative:.3}, brut {raw:.3})"
        );
    }
    Ok(())
}

#[test]
fn with_few_posts_the_percentage_compares_within_its_duration_band() -> TestResult {
    let mut draw = Draw(7);
    let rows: Vec<Row> = (0..12)
        .map(|rank| {
            let (length, usual) = if rank % 2 == 0 {
                (12.0, 75.0)
            } else {
                (45.0, 40.0)
            };
            let percent: f64 = usual * (1.0 + 0.05 * draw.normal());
            Row {
                cells: format!("{:.2},{percent:.2}", length * percent / 100.0),
                ..Row::default()
            }
        })
        .collect();
    let study = analysed("youtube", WATCHED, &rows)?;
    for short in [true, false] {
        let ratios: Vec<f64> = study
            .samples
            .iter()
            .filter(|s| s.seen.length.is_some_and(|l| (l < 20.0) == short))
            .filter_map(|s| s.seen.relative)
            .collect();
        assert_eq!(ratios.len(), 6);
        let mean = ratios.iter().sum::<f64>() / 6.0;
        assert!(
            (mean - 1.0).abs() < 0.05,
            "les courtes ne gagnent rien ({mean:.3})"
        );
    }
    assert!(
        study
            .samples
            .iter()
            .all(|s| s.seen.basis == Some(Basis::Band)),
        "12 posts : les tranches"
    );
    Ok(())
}

#[test]
fn the_missing_percentage_or_duration_is_deduced_from_the_watch_time() {
    let tiktok = Watch {
        seconds: Some(15.0),
        ..Watch::default()
    };
    assert_eq!(tiktok.seen(Some(30.0)).percent, Some(50.0));
    assert_eq!(tiktok.seen(None).percent, None, "sans durée de vidéo, rien");
    let youtube = Watch {
        seconds: Some(24.0),
        percent: Some(80.0),
        chose: Some(70.0),
        ..Watch::default()
    };
    assert_eq!(youtube.seen(None).length, Some(30.0));
    assert_eq!(youtube.seen(None).hook, Some((Measure::Chose, 70.0)));
    let instagram = Watch {
        skip: Some(35.0),
        ..Watch::default()
    };
    assert_eq!(instagram.seen(None).hook, Some((Measure::Skip, 65.0)));
}
