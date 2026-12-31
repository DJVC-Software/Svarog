//! Les bornes de l'énoncé : ce que le générateur ne doit pas atteindre, ce
//! qui sépare les trois définitions de « valide », et le point fixe qu'un
//! fichier migré n'a pas.
//!
//! **Le texte canonique n'est pas unique.** Deux annotations au même instant
//! gardent l'ordre du fichier : l'aller-retour du texte canonique est
//! identique à l'octet, et le même texte aux deux entrées permutées à la main
//! l'est **aussi**, tout en différant du canonique. « JSON canonique » veut
//! dire « une écriture par état », pas « un texte par projet ».
//!
//! **Un fichier migré n'est pas un point fixe.** `CURRENT_SCHEMA` vaut 3
//! depuis SV-512, et `migrations::CHAIN` porte les étapes des schémas 2 et
//! 3 : un texte du schéma 1 se relit, mais `to_json(from_json(texte_v1))`
//! rend du schéma 3, et ne **doit pas** rendre le texte lu. `tests/migrations.rs` l'épingle —
//! la réécriture de chaque fixture commence par `"schema_version": 3` — et la
//! propriété ne part que d'un texte au schéma courant.

use svarog_timeline::{Error, FrameRate, Ratio, Timecode, ViolationKind};

use crate::TestResult;
use crate::assemble::base;
use crate::forged;
use crate::oracle;

/// Les deux marqueurs du projet forgé, au même instant en deux graphies,
/// dans l'ordre canonique.
const CANONICAL_ORDER: &str = concat!(
    "        \"at\": \"48000/48000\",\n",
    "        \"color\": \"Red\",\n",
    "        \"id\": 9,\n",
    "        \"label\": \"repère\",\n",
    "        \"note\": \"\"\n",
    "      },\n",
    "      {\n",
    "        \"at\": \"1/1\",\n",
    "        \"color\": \"White\",\n",
    "        \"id\": 10,\n",
    "        \"label\": \"\",\n",
    "        \"note\": null\n",
    "      }"
);

/// Les mêmes, permutés à la main.
const SWAPPED_ORDER: &str = concat!(
    "        \"at\": \"1/1\",\n",
    "        \"color\": \"White\",\n",
    "        \"id\": 10,\n",
    "        \"label\": \"\",\n",
    "        \"note\": null\n",
    "      },\n",
    "      {\n",
    "        \"at\": \"48000/48000\",\n",
    "        \"color\": \"Red\",\n",
    "        \"id\": 9,\n",
    "        \"label\": \"repère\",\n",
    "        \"note\": \"\"\n",
    "      }"
);

/// L'ordre des annotations d'un même instant est porté par le fichier, jamais
/// normalisé : `Markers` est une carte d'instants vers une liste, relue par
/// `insert` dans l'ordre de la liste. Trier cette liste par identifiant
/// ferait cesser le texte permuté d'être un point fixe.
#[test]
fn two_annotations_at_one_instant_keep_their_file_order() -> TestResult {
    let canonical = forged::canonical()?;
    assert_eq!(oracle::rewrite(&canonical)?, canonical);
    let swapped = canonical.replace(CANONICAL_ORDER, SWAPPED_ORDER);
    assert!(
        swapped != canonical,
        "les deux marqueurs doivent être dans le texte canonique"
    );
    assert_eq!(
        oracle::rewrite(&swapped)?,
        swapped,
        "le texte permuté est un point fixe lui aussi"
    );
    Ok(())
}

/// `Project::from_json` accepte un générateur en deçà de ce que l'état porte ;
/// `Timeline::validate` le rapporte. Les deux portes ne définissent donc pas
/// le même « valide », et c'est pourquoi la propriété nomme la seconde : P0
/// tomberait sur un générateur qui prend ses identifiants ailleurs, là où P1
/// et P2 resteraient vertes.
#[test]
fn from_json_accepts_a_generator_below_what_the_state_carries() -> TestResult {
    let canonical = forged::canonical()?;
    let lowered =
        forged::replace_next(&canonical, 1).ok_or("aucun générateur dans le texte canonique")?;
    let project = svarog_project::Project::from_json(&lowered)?;
    let violations = project.timeline.validate();
    assert_eq!(
        violations.len(),
        11,
        "chaque entité porte un identifiant au-dessus du générateur : {violations:?}"
    );
    assert!(
        violations
            .iter()
            .all(|found| matches!(found.kind, ViolationKind::IdAboveGenerator { .. })),
        "{violations:?}"
    );
    assert_eq!(
        project.to_json()?,
        lowered,
        "et le fichier que from_json accepte est un point fixe"
    );
    Ok(())
}

/// La durée d'un fondu dérivée des deux voisins ne peut pas être trop longue
/// — c'est une fraction de la plus courte des deux —, mais son **dénominateur**
/// déborde : à la base 48 000 avec la vitesse `24000/1001`, un tick de source
/// dure `1001/1152000000`, et le multiplier par un huitième demanderait
/// 9 216 000 000 > `u32::MAX`. Une telle durée est hors trame : avant SV-266,
/// `assemble::assemble` la rencontrait et sautait le cas ; depuis, le
/// générateur ne pose que des durées sur la trame, et l'épreuve suivante dit
/// pourquoi le saut n'a plus de cas.
#[test]
fn a_derived_fade_duration_can_overflow_the_time_base() -> TestResult {
    let speed = Ratio::new(24_000, 1_001)?;
    let tick = Timecode::new(1, 48_000)?.checked_div(speed)?;
    assert_eq!((tick.num(), tick.den().get()), (1_001, 1_152_000_000));
    tick.checked_mul_ratio(Ratio::new(4, 8)?)?;
    assert!(
        matches!(
            tick.checked_mul_ratio(Ratio::new(1, 8)?),
            Err(Error::Overflow { .. })
        ),
        "un huitième de ce tick déborde le dénominateur u32"
    );
    let wide = Timecode::new(1, 90_000)?.checked_div(speed)?;
    assert_eq!((wide.num(), wide.den().get()), (1_001, 2_160_000_000));
    assert!(
        matches!(
            wide.checked_mul_ratio(Ratio::new(4, 8)?),
            Err(Error::Overflow { .. })
        ),
        "à la base 90 000, la moitié déborde déjà"
    );
    Ok(())
}

/// Sur la trame, le même huitième ne déborde pas : une durée timeline de clip
/// est un nombre entier de trames depuis SV-266, et le dénominateur le plus
/// grand des cadences tirées, `1001/30000`, n'en fait que 240 000. C'est ce
/// qui retire à `dress::plan_fades` le seul saut qu'il faisait : un
/// débordement y est désormais un échec dur.
#[test]
fn an_eighth_of_a_duration_on_the_frame_does_not_overflow() -> TestResult {
    let frame = Timecode::from_frames(1, FrameRate::FPS_29_97)?;
    let eighth = frame.checked_mul_ratio(Ratio::new(1, 8)?)?;
    assert_eq!((eighth.num(), eighth.den().get()), (1_001, 240_000));
    Ok(())
}

/// Une base non réduite ne survit pas à une addition : `checked_add` passe par
/// `fit`, qui divise par le PGCD. C'est **cette épreuve** qui dit pourquoi un
/// générateur bâti sur les seules opérations du domaine n'atteindrait jamais
/// l'axe de P2, et pourquoi `assemble::in_base` reporte chaque position dans
/// la base après l'avoir calculée. La déduction se lit ici ; aucun banc hors
/// dépôt n'est invoqué pour l'appuyer.
#[test]
fn an_unreduced_base_does_not_survive_an_addition() -> TestResult {
    let scaled = Timecode::new(1, 4)?.rescale(base(48_000)?)?;
    assert_eq!((scaled.num(), scaled.den().get()), (12_000, 48_000));
    let summed = scaled.checked_add(Timecode::new(0, 1)?)?;
    assert_eq!(
        (summed.num(), summed.den().get()),
        (1, 4),
        "ajouter zéro suffit à réduire"
    );
    Ok(())
}
