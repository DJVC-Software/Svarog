//! L'épreuve qui juge le générateur : des quatre propriétés et d'elle, elle
//! seule tombe quand il dégénère.
//!
//! Les quatre propriétés de `main.rs` restent vertes sur un générateur qui ne
//! produit plus rien : une timeline sans piste est un point fixe, et
//! `validate` n'a rien à dire d'elle. Ce fichier compte ce que le générateur
//! atteint vraiment (`count.rs`) et l'asserte contre des planchers écrits à
//! la main.
//!
//! Le tirage est déterministe : graine fixe, échelle fixe, indépendante de
//! `PROPTEST_CASES`. Les planchers ont été relevés sur cette échelle-là ; la
//! laisser varier les rendrait faux au premier passage d'un autre nombre.
//!
//! **Les vingt bornes et les deux constats se relèvent sans patcher
//! l'épreuve** : elle les imprime, et `cargo nextest run -p svarog-project -E
//! 'test(the_generator_reaches)' --no-capture` les montre. Ils sont
//! reproductibles — graine fixe, échelle fixe, `proptest` épinglé à
//! `=1.11.0` —, ce qui est la seule raison d'écrire des planchers à la main
//! plutôt que des bornes inventées.
//!
//! Relevé par cette commande, sur 1 000 tirages, le générateur tirant en
//! trames (SV-266) ; le plancher est la marge, pas la mesure :
//!
//! | forme | relevé | borne |
//! |---|---|---|
//! | au moins un fondu | 393 | ≥ 250 |
//! | au moins un marqueur | 765 | ≥ 600 |
//! | au moins une région | 668 | ≥ 500 |
//! | au moins un groupe de liens | 324 | ≥ 200 |
//! | au moins deux pistes portant des clips | 469 | ≥ 300 |
//! | au moins un calque texte | 393 | ≥ 250 |
//! | au moins un texte à échapper | 727 | ≥ 500 |
//! | le nom de projet échappé, à chaque cas | 1 000 | ≥ 1 000 |
//! | au moins une fraction non réduite | 697 | ≥ 600 |
//! | au moins une vitesse ≠ `1/1` | 807 | ≥ 600 |
//! | la vitesse `24000/1001` | 489 | ≥ 300 |
//! | la base de temps `1` | 253 | ≥ 150 |
//! | un fondu du troisième genre | 155 | ≥ 80 |
//! | une région du troisième genre | 304 | ≥ 200 |
//! | une teinte de marqueur tardive | 627 | ≥ 400 |
//! | la cadence `25/1` | 230 | ≥ 130 |
//! | la cadence `30000/1001` | 255 | ≥ 130 |
//! | la résolution 1920 × 1080 | 320 | ≥ 200 |
//! | la résolution 1280 × 720 | 357 | ≥ 200 |
//! | aucun clip du tout | 169 | ≤ 250 |
//!
//! `validate()` non vide **0** et point fixe rompu **0**, en constats.
//!
//! Ce que chaque plancher garde, mutation par mutation. La première est
//! mesurée, pas supposée : retirer les deux `rescale` du générateur —
//! `assemble::ticks` et `assemble::in_base` — met la fraction non réduite à
//! **0 sur 1 000**, vide P2 de son seul axe, et **15 des 16 épreuves restent
//! vertes** ; cette ligne-ci est la seule qui parle. Le `rescale` de `ticks`
//! retiré seul en laisse **553** : c'est ce relevé qui met le plancher à
//! 600 et non à 500, où ce retrait-là passait vert. Ensuite :
//! `fades` figé à `Just(None)` fait tomber le fondu ; `tracks`
//! ramené à `1..=1` fait tomber les deux pistes porteuses et, avec elles, les
//! groupes de liens ; `clips` ramené à `0..=0` crève le plafond des cas sans
//! clip ; chaque table réduite à sa première entrée — `BASES`, `SPEEDS`,
//! `TEXTS`, `RATES`, `RESOLUTIONS`, `COLORS` — fait tomber la ligne qui la
//! nomme. Le nom de projet est échappé dans chaque cas : son plancher valait
//! 950, les mille cas moins le plafond des sauts, et aucun cas ne saute plus.

// Le relevé s'imprime : sans cela, il faut patcher l'épreuve pour le revoir,
// et un chiffre qu'un lecteur ne peut pas relever ne vaut rien.
#![allow(clippy::print_stdout)]

use std::error::Error as StdError;

use proptest::prelude::*;
use proptest::test_runner::{RngAlgorithm, TestRng, TestRunner};

use svarog_project::Project;

use crate::assemble::assemble;
use crate::draw::{Draw, draw};
use count::Tally;

mod count;

/// L'échelle sur laquelle les planchers ont été relevés.
const CASES: u32 = 1_000;

/// Les descriptions tirées, à graine fixe : deux exécutions comptent les
/// mêmes cas.
fn sample() -> Result<Vec<Draw>, Box<dyn StdError>> {
    let config = ProptestConfig {
        cases: CASES,
        ..ProptestConfig::default()
    };
    let mut runner =
        TestRunner::new_with_rng(config, TestRng::deterministic_rng(RngAlgorithm::ChaCha));
    let strategy = draw().boxed();
    let mut drawn = Vec::new();
    for _ in 0..CASES {
        match strategy.new_tree(&mut runner) {
            Ok(tree) => drawn.push(tree.current()),
            Err(reason) => return Err(format!("tirage refusé : {reason}").into()),
        }
    }
    Ok(drawn)
}

fn tally() -> Result<Tally, Box<dyn StdError>> {
    let mut tally = Tally::default();
    for spec in sample()? {
        let built = assemble(&spec)?;
        let text = built.project.to_json()?;
        count::count(&mut tally, &built, &text);
        tally.violations += u32::from(!built.project.timeline.validate().is_empty());
        tally.broken += u32::from(Project::from_json(&text)?.to_json()? != text);
    }
    Ok(tally)
}

/// Une ligne sous son plancher nomme ce que le générateur a perdu et imprime
/// le relevé entier : c'est là qu'on voit lequel des vingt a bougé.
fn below(rows: &[(u32, u32, &str)], t: &Tally) -> Result<(), String> {
    for &(count, floor, what) in rows {
        if count < floor {
            return Err(format!(
                "{what} : {count} cas sur {CASES}, plancher {floor} — le générateur s'est dégradé, et les propriétés de main.rs n'en diront rien : {t:?}"
            ));
        }
    }
    Ok(())
}

/// Les formes que le générateur prétend poser, c'est-à-dire ce que le fichier
/// porte de plus qu'une timeline vide.
fn shapes(t: &Tally) -> Result<(), String> {
    below(
        &[
            (t.transition, 250, "au moins un fondu"),
            (t.marker, 600, "au moins un marqueur"),
            (t.region, 500, "au moins une région"),
            (t.link, 200, "au moins un groupe de liens"),
            (t.two_tracks, 300, "au moins deux pistes portant des clips"),
            (t.layer, 250, "au moins un calque texte"),
            (t.escaped, 500, "au moins un texte à échapper"),
            (
                t.meta_escaped,
                1_000,
                "l'échappement du nom de projet, à chaque cas",
            ),
        ],
        t,
    )
}

/// Les axes dont la dégénérescence se cacherait derrière une constante : une
/// table réduite à une seule valeur laisse la forme en place et l'axe mort.
fn variety(t: &Tally) -> Result<(), String> {
    below(
        &[
            (t.unreduced, 600, "au moins une fraction non réduite"),
            (t.speed, 600, "au moins une vitesse différente de 1/1"),
            (t.ntsc_speed, 300, "la vitesse 24000/1001"),
            (t.base_one, 150, "la base de temps 1"),
            (t.dip_to_white, 80, "un fondu du troisième genre"),
            (t.chapter, 200, "une région du troisième genre"),
            (t.late_color, 400, "une teinte de marqueur tardive"),
            (t.rate_pal, 130, "la cadence 25/1"),
            (t.rate_ntsc, 130, "la cadence 30000/1001"),
            (t.res_hd, 200, "la résolution 1920 × 1080"),
            (t.res_wide, 200, "la résolution 1280 × 720"),
        ],
        t,
    )
}

/// Le plafond : il dénonce un générateur qui ne pose plus rien. Celui des
/// sauts n'a plus d'objet — aucun cas ne saute, `assemble::assemble`.
fn cap(t: &Tally) -> Result<(), String> {
    let (count, cap) = (t.no_clip, 250);
    if count > cap {
        return Err(format!(
            "aucun clip du tout : {count} cas sur {CASES}, plafond {cap} — {t:?}"
        ));
    }
    Ok(())
}

/// Les vingt bornes relevées, écrites à la main : un générateur qui cesse
/// d'atteindre une forme le dit ici, et nulle part ailleurs.
#[test]
fn the_generator_reaches_every_shape_it_claims_to() -> Result<(), Box<dyn StdError>> {
    let tally = tally()?;
    println!("SV-120 couverture, {CASES} tirages à graine fixe : {tally:?}");
    shapes(&tally)?;
    variety(&tally)?;
    cap(&tally)?;
    // Deux constats, pas des planchers : ils valent zéro, et P0 et P2 les
    // épuisent déjà cas par cas. Ils sont ici pour que le rapport d'un
    // échec de couverture dise aussi lequel des deux a bougé.
    assert_eq!(tally.violations, 0, "{tally:?}");
    assert_eq!(tally.broken, 0, "{tally:?}");
    Ok(())
}
