//! Le contrôle des fausses découvertes (SV-457) : Benjamini-Hochberg, le
//! test hiérarchique des découpages, et des posts tirés au hasard sans
//! aucun effet, où rien ne doit survivre.

use super::engine::{NOW, sample};
use crate::insight::engine::fdr::{Ledger, bh};
use crate::insight::engine::{Factor, Sample, Trend, study};

#[test]
fn benjamini_hochberg_keeps_every_rank_up_to_the_last_under_its_line() {
    // Rangées : 0,01 ≤ 1/4 × 0,1 ; 0,03 ≤ 2/4 × 0,1 ; 0,04 ≤ 3/4 × 0,1 ;
    // 0,5 > 0,1.
    assert_eq!(bh(&[0.01, 0.04, 0.03, 0.5], 0.1), [true, true, true, false]);
    // Par le haut : 0,04 dépasse sa ligne (0,025), mais 0,045 passe la
    // sienne (0,05), et emmène 0,04 avec elle.
    assert_eq!(bh(&[0.04, 0.045], 0.05), [true, true]);
    assert_eq!(bh(&[0.04, 0.06], 0.05), [false, false]);
}

#[test]
fn a_test_whose_parents_are_all_rejected_is_not_retained() {
    let mut ledger = Ledger::default();
    let weak = ledger.test(0.9, Vec::new());
    let strong = ledger.test(1e-6, Vec::new());
    let orphan = ledger.test(1e-6, vec![weak]);
    let child = ledger.test(1e-6, vec![weak, strong]);
    let verdicts = ledger.verdicts();
    assert_eq!(
        (verdicts[orphan], verdicts[child]),
        (false, true),
        "un parent retenu sur deux suffit"
    );
    assert_eq!(ledger.len(), 4);
}

/// Le générateur des tirages de l'épreuve (`SplitMix64`), à part de celui
/// du moteur pour que l'épreuve ne partage rien avec ce qu'elle juge.
pub(super) struct Draw(pub(super) u64);

impl Draw {
    pub(super) fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        #[expect(clippy::cast_precision_loss, reason = "53 bits suffisent")]
        let unit = ((z ^ (z >> 31)) >> 11) as f64 / (1_u64 << 53) as f64;
        unit
    }

    /// Une normale centrée réduite (Box-Muller).
    pub(super) fn normal(&mut self) -> f64 {
        let (a, b) = (self.next().max(1e-12), self.next());
        (-2.0 * a.ln()).sqrt() * (std::f64::consts::TAU * b).cos()
    }

    pub(super) fn pick<'a>(&mut self, levels: &[&'a str]) -> &'a str {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss,
            reason = "un rang dans [0, longueur)"
        )]
        let rank = (self.next() * levels.len() as f64) as usize;
        levels[rank.min(levels.len() - 1)]
    }
}

/// Quatre comptes, deux réseaux, deux niches, 50 posts chacun : des vues
/// qui ne dépendent de rien, des accroches, formats et durées tirés à
/// part.
fn null_posts(seed: u64) -> Vec<Sample> {
    let mut draw = Draw(seed);
    let cells = [
        ("a", "tiktok", "food"),
        ("b", "tiktok", "tech"),
        ("c", "instagram", "food"),
        ("d", "instagram", "tech"),
    ];
    let mut posts = Vec::new();
    for (account, network, niche) in cells {
        for back in 3..53 {
            let views = 1_000.0 * (0.8 * draw.normal()).exp();
            let traits = [
                (Factor::Hook, draw.pick(&["question", "pov", "chiffre"])),
                (Factor::Format, draw.pick(&["tuto", "vlog", "liste"])),
                (Factor::Duration, draw.pick(&["court", "moyen", "long"])),
            ];
            let mut post = sample((account, network), back, views, &traits);
            post.niche = Some(niche.into());
            posts.push(post);
        }
    }
    posts
}

#[test]
fn posts_without_any_effect_keep_no_finding_in_nine_draws_out_of_ten() {
    const DRAWS: u64 = 100;
    let mut alarms = 0;
    let mut tested = 0;
    for draw in 0..DRAWS {
        let study = study(null_posts(0x5eed_0000 + draw), NOW);
        tested += study.tested;
        let alarm = !study.findings.is_empty() || study.trends.iter().any(Trend::holds);
        alarms += u64::from(alarm);
    }
    assert!(tested > 0, "des écarts ont été testés");
    assert!(
        alarms * 10 <= DRAWS,
        "{alarms} tirages sur {DRAWS} gardent un constat ({tested} écarts testés en tout)"
    );
}
