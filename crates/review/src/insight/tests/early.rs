//! La prévision précoce (SV-459), sur des histoires simulées : chaque
//! post monte en `V(h) = F (1 − exp(−(h/τ)^0,8))`, relevé toutes les
//! heures pendant deux jours puis tous les jours, comme l'histoire le
//! garde. Tout est semé : les épreuves disent toujours la même chose.

mod replay;
mod start;

use super::engine::{NOW, sample};
use crate::insight::engine::{Forecast, Maturity, Reading, Sample, Study, study};

const HOUR: i64 = 3_600;
const DAY: i64 = 24 * HOUR;

/// Un générateur congruentiel, pour des tirages semés.
pub(super) struct Draw(u64);

impl Draw {
    pub(super) const fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// Un nombre dans `[0, 1)`.
    #[expect(clippy::cast_precision_loss, reason = "53 bits tiennent dans un f64")]
    pub(super) fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 11) as f64 / (1_u64 << 53) as f64
    }
}

/// Une carrière : vues finales et temps de montée, en heures.
#[derive(Clone, Copy)]
pub(super) struct Career {
    pub last: f64,
    pub tau: f64,
}

impl Career {
    #[expect(clippy::cast_precision_loss, reason = "un âge tient dans un f64")]
    pub(super) fn views(self, age: i64) -> f64 {
        let hours = age as f64 / 3_600.0;
        (self.last * (1.0 - (-(hours / self.tau).powf(0.8)).exp())).max(1.0)
    }
}

/// Un post du compte `on`, publié `age` secondes avant `NOW`, de carrière
/// `career`, relevé comme l'histoire le garde.
pub(super) fn lived(on: (&str, &str), age: i64, career: Career) -> Sample {
    let mut post = sample(on, 0, 0.0, &[]);
    post.at = NOW - age;
    post.key = format!("{}-{age}", on.0);
    let mut ages: Vec<i64> = (1..=48).map(|hours| hours * HOUR).collect();
    ages.extend((3..=30).map(|days| days * DAY));
    post.readings = ages
        .into_iter()
        .filter(|seen| *seen < age)
        .map(|seen| Reading {
            at: post.at + seen,
            views: career.views(seen),
        })
        .collect();
    post.views = career.views(age);
    post
}

/// `count` posts terminés du compte `on`, un tous les jours avant 10 j,
/// tirés par `draw` autour de `base` vues.
pub(super) fn history(on: (&str, &str), count: i64, base: f64, draw: &mut Draw) -> Vec<Sample> {
    (0..count)
        .map(|rank| {
            let career = Career {
                last: base * (2.0 * draw.next() - 1.0).exp(),
                tau: 3.0 * 10.0_f64.powf(draw.next()),
            };
            lived(on, (10 + rank) * DAY + 5 * HOUR, career)
        })
        .collect()
}

/// La prévision du post de clé `key`.
pub(super) fn foreseen(study: &Study, key: &str) -> Option<Forecast> {
    study
        .samples
        .iter()
        .find(|s| s.key == key)
        .and_then(|s| s.forecast.clone())
}

#[test]
fn a_young_post_is_foreseen_by_the_growth_of_its_account_at_its_age() -> Result<(), String> {
    // Tous les posts du compte montent de la même façon : la croissance
    // qui reste après six heures est connue, la prévision est exacte.
    let same = |last| Career { last, tau: 8.0 };
    let mut posts: Vec<Sample> = (0..30_i32)
        .map(|rank| {
            let age = (10 + i64::from(rank)) * DAY;
            lived(("a", "tiktok"), age, same(1_000.0 + 50.0 * f64::from(rank)))
        })
        .collect();
    posts.push(lived(("a", "tiktok"), 6 * HOUR, same(4_000.0)));
    let forecast =
        foreseen(&study(posts, NOW), &format!("a-{}", 6 * HOUR)).ok_or("pas de prévision")?;
    let truth = same(4_000.0).views(7 * DAY);
    assert!(
        (forecast.views / truth - 1.0).abs() < 0.01,
        "{} contre {truth}",
        forecast.views
    );
    Ok(())
}

#[test]
fn a_post_younger_than_an_hour_or_older_than_a_week_has_no_forecast() {
    let career = Career {
        last: 1_000.0,
        tau: 8.0,
    };
    let posts = vec![
        lived(("a", "tiktok"), HOUR / 2, career),
        lived(("a", "tiktok"), 8 * DAY, career),
    ];
    let study = study(posts, NOW);
    assert!(study.samples.iter().all(|s| s.forecast.is_none()));
}

#[test]
fn a_projected_post_takes_its_forecast_for_its_seventh_day() -> Result<(), String> {
    let mut draw = Draw::new(7);
    let mut posts = history(("a", "tiktok"), 30, 1_000.0, &mut draw);
    posts.push(lived(
        ("a", "tiktok"),
        4 * DAY,
        Career {
            last: 2_000.0,
            tau: 10.0,
        },
    ));
    let study = study(posts, NOW);
    let post = study
        .samples
        .iter()
        .find(|s| s.key == format!("a-{}", 4 * DAY))
        .ok_or("le post manque")?;
    let forecast = post.forecast.as_ref().ok_or("pas de prévision")?;
    assert_eq!(post.maturity, Maturity::Projected);
    assert_eq!(post.week, Some(forecast.views));
    Ok(())
}

/// La prévision d'un post de six heures du compte `petit`, qui a `count`
/// posts terminés lents, sur un réseau de posts rapides.
fn pulled(count: i64) -> Result<f64, String> {
    let mut draw = Draw::new(21);
    let mut careers = |tau: f64| Career {
        last: 1_000.0,
        tau: tau * (1.0 + draw.next()),
    };
    let mut posts: Vec<Sample> = (0..40)
        .map(|rank| lived(("grand", "tiktok"), (10 + rank) * DAY, careers(4.0)))
        .collect();
    posts.extend(
        (0..count).map(|rank| lived(("petit", "tiktok"), (10 + rank) * DAY, careers(40.0))),
    );
    posts.push(lived(
        ("petit", "tiktok"),
        6 * HOUR,
        Career {
            last: 1_000.0,
            tau: 60.0,
        },
    ));
    let key = format!("petit-{}", 6 * HOUR);
    foreseen(&study(posts, NOW), &key)
        .map(|forecast| forecast.views)
        .ok_or_else(|| "pas de prévision".to_owned())
}

#[test]
fn a_small_account_is_pulled_toward_its_network() -> Result<(), String> {
    // Les posts du petit compte montent lentement : il leur reste plus à
    // faire après six heures qu'à ceux du réseau. Sans post terminé, il
    // prend la croissance du réseau ; avec trois, il s'en écarte un peu ;
    // avec trente, beaucoup.
    let (none, few, many) = (pulled(0)?, pulled(3)?, pulled(30)?);
    assert!(none < few && few < many, "{none} < {few} < {many}");
    Ok(())
}

#[test]
fn a_faster_post_is_foreseen_higher_at_the_same_views() -> Result<(), String> {
    let mut draw = Draw::new(11);
    let mut posts = history(("a", "tiktok"), 60, 1_000.0, &mut draw);
    // Mêmes vues à six heures, mais l'un monte encore vite.
    let quick = lived(
        ("a", "tiktok"),
        6 * HOUR,
        Career {
            last: 3_000.0,
            tau: 40.0,
        },
    );
    let mut tired = lived(
        ("a", "tiktok"),
        6 * HOUR + 1,
        Career {
            last: 3_000.0,
            tau: 40.0,
        },
    );
    let level = quick.views;
    for reading in &mut tired.readings {
        reading.views = level * 0.97;
    }
    tired.views = level;
    posts.extend([quick, tired]);
    let study = study(posts, NOW);
    let quick = foreseen(&study, &format!("a-{}", 6 * HOUR)).ok_or("pas de prévision")?;
    let tired = foreseen(&study, &format!("a-{}", 6 * HOUR + 1)).ok_or("pas de prévision")?;
    assert!(
        quick.views > tired.views * 1.1,
        "{} contre {}",
        quick.views,
        tired.views
    );
    Ok(())
}

#[test]
fn the_forecast_is_the_same_each_time() {
    let mut draw = Draw::new(8);
    let mut posts = history(("a", "tiktok"), 40, 1_000.0, &mut draw);
    posts.push(lived(
        ("a", "tiktok"),
        5 * HOUR,
        Career {
            last: 900.0,
            tau: 4.0,
        },
    ));
    assert_eq!(study(posts.clone(), NOW), study(posts, NOW));
}
