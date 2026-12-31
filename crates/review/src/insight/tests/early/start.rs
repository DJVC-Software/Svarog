//! « Démarre fort », « démarre lentement » (SV-459) : le centile de
//! trajectoire d'un post au même âge que les posts d'avant de son compte,
//! et sa vitesse.

use super::{Career, DAY, Draw, HOUR, foreseen, history, lived};
use crate::insight::engine::{Reading, Sample, Start, study};

/// Trente posts terminés d'environ 1 000 vues, et `young` ; sa prévision.
fn among(young: Sample) -> Result<(Option<f64>, Option<Start>), String> {
    let key = young.key.clone();
    let mut draw = Draw::new(13);
    let mut posts = history(("a", "tiktok"), 30, 1_000.0, &mut draw);
    posts.push(young);
    let forecast = foreseen(&study(posts, super::NOW), &key).ok_or("pas de prévision")?;
    Ok((forecast.centile, forecast.start))
}

#[test]
fn a_post_above_the_ninetieth_centile_that_keeps_its_pace_starts_strong() -> Result<(), String> {
    // Encore loin de son plafond : sa vitesse tient d'une heure à l'autre.
    let young = lived(
        ("a", "tiktok"),
        8 * HOUR,
        Career {
            last: 150_000.0,
            tau: 100.0,
        },
    );
    let (centile, start) = among(young)?;
    assert!(centile.is_some_and(|c| c >= 90.0), "{centile:?}");
    assert_eq!(start, Some(Start::Strong));
    Ok(())
}

#[test]
fn a_spike_that_falls_back_does_not_start_strong() -> Result<(), String> {
    // Très haut, mais presque plus rien depuis trois heures.
    let mut young = lived(
        ("a", "tiktok"),
        8 * HOUR,
        Career {
            last: 40_000.0,
            tau: 1.0,
        },
    );
    let top = young.views;
    for reading in &mut young.readings {
        let age = reading.at - young.at;
        reading.views = if age <= 2 * HOUR {
            top * 0.5
        } else {
            top * 0.98
        };
    }
    let (centile, start) = among(young)?;
    assert!(centile.is_some_and(|c| c >= 90.0), "{centile:?}");
    assert_eq!(start, None);
    Ok(())
}

#[test]
fn a_post_below_the_tenth_centile_starts_slowly() -> Result<(), String> {
    let young = lived(
        ("a", "tiktok"),
        8 * HOUR,
        Career {
            last: 20.0,
            tau: 8.0,
        },
    );
    let (centile, start) = among(young)?;
    assert!(centile.is_some_and(|c| c <= 10.0), "{centile:?}");
    assert_eq!(start, Some(Start::Slow));
    Ok(())
}

#[test]
fn a_post_seen_once_is_never_called_strong() -> Result<(), String> {
    let mut young = lived(
        ("a", "tiktok"),
        8 * HOUR,
        Career {
            last: 40_000.0,
            tau: 30.0,
        },
    );
    young.readings.clear();
    let (centile, start) = among(young)?;
    assert!(centile.is_some(), "le centile se dit, la pastille attend");
    assert_eq!(start, None);
    Ok(())
}

#[test]
fn an_account_with_few_posts_at_that_age_gives_no_centile() -> Result<(), String> {
    let mut draw = Draw::new(2);
    let mut posts = history(("a", "tiktok"), 6, 1_000.0, &mut draw);
    let young = lived(
        ("a", "tiktok"),
        8 * HOUR,
        Career {
            last: 40_000.0,
            tau: 30.0,
        },
    );
    let key = young.key.clone();
    posts.push(young);
    let forecast = foreseen(&study(posts, super::NOW), &key).ok_or("pas de prévision")?;
    assert_eq!((forecast.centile, forecast.start), (None, None));
    Ok(())
}

#[test]
fn older_posts_seen_late_do_not_count_at_an_age_they_were_not_seen() -> Result<(), String> {
    // Vingt posts relevés pour la première fois à dix jours : à huit
    // heures, on ne sait rien d'eux.
    let mut posts: Vec<Sample> = (0..20)
        .map(|rank| {
            let mut post = lived(
                ("a", "tiktok"),
                (12 + rank) * DAY,
                Career {
                    last: 10.0,
                    tau: 8.0,
                },
            );
            post.readings = vec![Reading {
                at: post.at + 10 * DAY,
                views: 10.0,
            }];
            post
        })
        .collect();
    let young = lived(
        ("a", "tiktok"),
        8 * HOUR,
        Career {
            last: 40_000.0,
            tau: 30.0,
        },
    );
    let key = young.key.clone();
    posts.push(young);
    let forecast = foreseen(&study(posts, super::NOW), &key).ok_or("pas de prévision")?;
    assert_eq!(forecast.centile, None);
    Ok(())
}
