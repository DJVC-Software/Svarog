//! Ce qu'un texte écrit à la main obtient à la relecture, et que `save` ne
//! produit jamais : les faits que le générateur ne peut pas atteindre, donc
//! que seules des épreuves nommées tiennent.
//!
//! Chacune existe pour empêcher une « simplification » de passer verte. La
//! première interdit de réduire un `Timecode` à la lecture — ce qui
//! supprimerait le seul axe sur lequel P2 mord. La deuxième dit que `Ratio`
//! et `FrameRate`, eux, réduisent : le domaine ne peut donc pas *produire*
//! une vitesse non réduite, et la normalisation n'est atteignable que par un
//! fichier écrit à la main. Les deux suivantes interdisent d'énoncer la
//! propriété comme `to_json(from_json(t)) == t` pour un `t` quelconque : une
//! clé optionnelle omise est acceptée et réécrite `null`, tandis qu'une carte
//! vide omise est refusée — l'asymétrie est mesurée, pas déduite. La
//! dernière consigne une perte silencieuse que `save` ne peut pas écrire, et
//! qu'un `Ord` comparant champ à champ ferait apparaître.

use svarog_project::Project;

use crate::TestResult;
use crate::forged;
use crate::oracle;

/// Le fragment de transition du texte canonique, tel que l'écriture
/// canonique l'indente : deux espaces par niveau.
const ONE_FADE: &str = concat!(
    "          \"96000/48000\": {\n",
    "            \"duration\": \"48000/48000\",\n",
    "            \"kind\": \"CrossFade\"\n",
    "          }"
);

/// Le même instant écrit deux fois, en deux graphies et avec deux valeurs.
const TWO_FADES: &str = concat!(
    "          \"2/1\": {\n",
    "            \"duration\": \"1/1\",\n",
    "            \"kind\": \"CrossFade\"\n",
    "          },\n",
    "          \"96000/48000\": {\n",
    "            \"duration\": \"48000/48000\",\n",
    "            \"kind\": \"DipToBlack\"\n",
    "          }"
);

/// Un `Timecode` garde la base que le fichier lui a donnée : `serialize.rs`
/// le reconstruit champ à champ, sans passer par `Timecode::new`, qui
/// diviserait par le PGCD. C'est ce fait qui rend P2 capable de tomber ; le
/// réduire à la lecture la rendrait verte et creuse.
#[test]
fn an_unreduced_base_in_the_text_is_not_rewritten() -> TestResult {
    let canonical = forged::canonical()?;
    for spelling in [
        "\"position\": \"96000/48000\"",
        "\"at\": \"48000/48000\"",
        "\"duration\": \"72000/48000\"",
        "\"start\": \"0/48000\"",
    ] {
        assert!(
            canonical.contains(spelling),
            "le projet forgé doit porter {spelling}"
        );
    }
    assert_eq!(oracle::rewrite(&canonical)?, canonical);
    assert!(
        forged::unreduced_project()?.timeline.validate().is_empty(),
        "le projet forgé est dans l'ensemble sur lequel la propriété porte"
    );
    Ok(())
}

/// Une vitesse et une cadence, elles, sont réduites à la lecture : leur
/// `try_from` passe par `new`. Le domaine ne peut donc pas produire une
/// vitesse non réduite, et ce n'est pas un défaut de la persistance — mais
/// c'est un point fixe en moins, et il doit rester dit.
#[test]
fn a_speed_and_a_frame_rate_are_reduced_when_read() -> TestResult {
    let canonical = forged::canonical()?;
    let hand = canonical
        .replace("\"speed\": \"3/2\"", "\"speed\": \"6/4\"")
        .replace("\"frame_rate\": \"25/1\"", "\"frame_rate\": \"50/2\"");
    assert!(
        hand != canonical,
        "les deux motifs doivent être dans le texte canonique"
    );
    let back = oracle::rewrite(&hand)?;
    assert!(
        back.contains("\"speed\": \"3/2\""),
        "« 6/4 » doit devenir 3/2"
    );
    assert!(
        back.contains("\"frame_rate\": \"25/1\""),
        "« 50/2 » doit devenir 25/1"
    );
    assert_eq!(back, canonical);
    Ok(())
}

/// Une clé optionnelle omise est acceptée et réécrite `null` : le texte relu
/// est le canonique, pas le texte édité. C'est pourquoi la propriété ne peut
/// s'énoncer que sur un texte que `to_json` a produit.
#[test]
fn an_omitted_optional_key_is_written_back_as_null() -> TestResult {
    let canonical = forged::canonical()?;
    for needle in [
        "\"glossary\": null",
        "\"source_language\": null",
        "\"note\": null",
    ] {
        let edited = forged::drop_line(&canonical, needle)
            .ok_or_else(|| format!("{needle} absent du texte canonique"))?;
        // Que le texte édité ne soit pas un point fixe découle de cette
        // égalité et d'une ligne retirée : l'asserter n'ajouterait rien.
        assert_eq!(
            oracle::rewrite(&edited)?,
            canonical,
            "{needle} : la clé doit revenir en null"
        );
    }
    Ok(())
}

/// Une carte vide, en revanche, ne s'omet pas : l'asymétrie avec la clé
/// optionnelle est mesurée. `#[serde(default)]` sur `transitions` ferait de
/// ce refus une acceptation.
#[test]
fn an_empty_map_cannot_be_omitted() -> TestResult {
    let canonical = forged::canonical()?;
    let edited = forged::drop_line(&canonical, "\"transitions\": {}")
        .ok_or("aucune carte de transitions vide dans le texte canonique")?;
    let error = Project::from_json(&edited)
        .err()
        .ok_or("une carte de transitions omise doit être refusée")?;
    assert!(
        error.to_string().contains("missing field `transitions`"),
        "{error}"
    );
    Ok(())
}

/// Deux graphies d'un même instant en clé de transition font disparaître une
/// transition en silence : la clé survivante garde la **première** graphie et
/// la **seconde** valeur. `save` ne peut pas l'écrire — `Ord for Timecode`
/// compare par produits croisés, donc un `BTreeMap<Timecode, Transition>`
/// n'a qu'une entrée par instant —, c'est donc hors du générateur et à la
/// main. Faire comparer cet `Ord` champ à champ ferait survivre les deux.
#[test]
fn two_spellings_of_one_cut_keep_one_transition() -> TestResult {
    let canonical = forged::canonical()?;
    let doubled = canonical.replace(ONE_FADE, TWO_FADES);
    assert!(
        doubled != canonical,
        "le fragment de transition doit être dans le texte canonique"
    );
    let back = oracle::rewrite(&doubled)?;
    assert!(
        back.contains("\"2/1\": {"),
        "la première graphie survit : {back}"
    );
    assert!(
        !back.contains("\"96000/48000\": {"),
        "la seconde graphie a disparu : {back}"
    );
    assert!(
        back.contains("\"kind\": \"DipToBlack\""),
        "et c'est la seconde valeur qui reste : {back}"
    );
    Ok(())
}

/// Une transformation animée (SV-422) traverse le texte telle quelle : un
/// membre fixe reste l'entier d'avant, un membre animé ses images clés,
/// et le texte relu se réécrit à l'identique.
#[test]
fn a_keyed_transform_is_a_fixpoint_of_the_text() -> TestResult {
    let canonical = forged::canonical()?;
    let keyed = concat!(
        "\"speed\": \"3/2\", \"transform\": {\"x\": -40, \"opacity\": {\"keys\": [",
        "{\"at\": \"0/48000\", \"value\": 0, \"ease\": \"ease\"}, ",
        "{\"at\": \"24000/48000\", \"value\": 100}]}}"
    );
    let hand = canonical.replacen("\"speed\": \"3/2\"", keyed, 1);
    assert!(
        hand != canonical,
        "le motif doit être dans le texte canonique"
    );
    let once = oracle::rewrite(&hand)?;
    assert!(once.contains("\"x\": -40"), "fixe : l'entier d'avant");
    assert!(once.contains("\"at\": \"24000/48000\""), "la base gardée");
    assert!(
        once.contains("\"ease\": \"linear\""),
        "l'interpolation écrite"
    );
    assert_eq!(oracle::rewrite(&once)?, once);
    Ok(())
}
