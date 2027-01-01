//! Le schéma JSON publié (SV-118) contre le dépôt : le fichier commité, les
//! projets que le dépôt écrit, et ce que le lecteur refuse.
//!
//! Le critère du ticket demandait « vérifié en CI ». La CI de ce dépôt ne
//! démarre pas (facturation), donc ce sont ces épreuves qui le tiennent, et
//! rien d'autre. Elles jugent le fichier **commité**, jamais un fichier
//! qu'elles viendraient d'écrire : une épreuve qui régénère ce qu'elle compare
//! est verte sous toute mutation du domaine, et ne vaut rien.
//!
//! Deux épreuves, pas une, parce que chacune est aveugle là où l'autre voit :
//!
//! - [`le_schema_genere_est_le_fichier_commite`] voit un champ ajouté à un type
//!   du fichier. Elle ne voit pas une dérive entre ce qu'un type écrit et ce
//!   qu'il relit : le schéma est engendré sous le contrat de désérialisation,
//!   et `Timeline` porte `try_from` sans `into`, donc ses deux contrats peuvent
//!   divorcer sans qu'un octet du schéma bouge.
//! - [`le_schema_valide_chaque_projet_que_le_depot_ecrit`] voit exactement
//!   cela, et ne voit pas un champ ajouté à `MediaFingerprint` — le seul type
//!   du fichier sans `deny_unknown_fields`, donc le seul dont l'objet publié
//!   reste ouvert (SV-336).

use std::error::Error as StdError;

use svarog_project::Project;

use crate::cases::Verdict;
use crate::validator::Validator;

mod cases;
mod content;
mod corpus;
mod reach;
mod scalars;
mod validator;
mod variants;

type R<T> = Result<T, Box<dyn StdError>>;

/// Le fichier publié, tel qu'il est commité. `include_str!` le lit à la
/// compilation : l'épreuve n'a aucun moyen de l'écrire.
pub const PUBLISHED: &str = include_str!("../../../../docs/schema/svarog-v3.json");

/// T1 — le critère d'acceptation du ticket.
///
/// La comparaison est à l'octet, et dans ce sens : ce qui est commité est ce
/// que `schema_json` produit. Une régénération volontaire est un `git diff`
/// dans la PR ; un changement involontaire est cette épreuve en rouge.
#[test]
fn le_schema_genere_est_le_fichier_commite() -> R<()> {
    let generated = svarog_project::schema_json()?;
    assert_eq!(
        generated, PUBLISHED,
        "docs/schema/svarog-v3.json n'est plus ce que schema_json() produit ; \
         régénérer volontairement, ou reprendre le type qui a changé"
    );
    Ok(())
}

/// Le numéro du fichier publié est celui que le logiciel écrit.
///
/// Asserté contre le nom du fichier, pas contre la constante : `include_str!`
/// pointe un chemin littéral, donc monter `CURRENT_SCHEMA` sans ajouter le
/// fichier ne compile pas, et l'ajouter sans changer le chemin laisse cette
/// épreuve rouge.
#[test]
fn le_fichier_publie_porte_la_version_courante() {
    assert_eq!(svarog_project::CURRENT_SCHEMA, 3);
}

/// T2 — le schéma valide chaque projet que le dépôt sait écrire.
///
/// Douze fichiers, tous produits par `Project::to_json`. C'est l'épreuve que T1
/// ne remplace pas : elle seule voit une dérive entre ce que `Timeline` écrit
/// et ce que son `Stored` relit.
#[test]
fn le_schema_valide_chaque_projet_que_le_depot_ecrit() -> R<()> {
    let validator = Validator::whole(PUBLISHED)?;
    let mut refused = Vec::new();
    for (name, text) in corpus::files()? {
        let value = serde_json::from_str(&text)?;
        let refusals = validator.refusals(&value);
        if !refusals.is_empty() {
            refused.push(format!("{name} :\n{refusals}"));
        }
    }
    assert!(
        refused.is_empty(),
        "le schéma publié refuse {} des projets que le dépôt écrit :\n{}",
        refused.len(),
        refused.join("\n")
    );
    Ok(())
}

/// La fixture du dépôt revient à l'octet par son propre couple lecture /
/// écriture : sans cela, le corpus ne décrirait pas ce dépôt.
#[test]
fn la_fixture_du_depot_se_relit_et_se_reecrit_a_lidentique() -> R<()> {
    let reference = corpus::REFERENCE;
    assert_eq!(Project::from_json(reference)?.to_json()?, reference);
    Ok(())
}

/// T3 et T4 — le schéma refuse ce que le lecteur refuse, et ce qu'il ne peut
/// pas dire, il le dit.
///
/// Une seule table, jugée dans les deux sens. Un cas dont le couple attendu ne
/// se produit plus fait tomber l'épreuve, que ce soit le schéma qui s'ouvre
/// (un refus perdu), qui se ferme (un angle mort comblé sans que sa ligne
/// bouge) ou qui devienne plus strict que le lecteur.
#[test]
fn le_schema_et_le_lecteur_disent_la_meme_chose_de_chaque_texte_mute() -> R<()> {
    let validator = Validator::whole(PUBLISHED)?;
    let base = Project::from_json(corpus::REFERENCE)?.to_json()?;
    let rich = garni()?;

    let mut wrong = Vec::new();
    let mut blind = 0usize;
    for case in cases::all(&base, &rich)? {
        let reader = Project::from_json(&case.text).is_ok();
        let schema = validator.accepts(&case.text);
        match verdict_of(reader, schema) {
            Verdict::Blind(_) if matches!(case.verdict, Verdict::Blind(_)) => blind += 1,
            found if found == case.verdict => {}
            _ => wrong.push(reproach(case.name, case.verdict, reader, schema)),
        }
    }
    assert!(
        wrong.is_empty(),
        "{} cas ne disent plus ce qu'ils disaient :\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    assert_eq!(blind, 8, "le nombre d'angles morts a changé");
    Ok(())
}

/// Le projet garni du corpus : celui qui porte un média, un marqueur, un lien.
fn garni() -> R<String> {
    corpus::files()?
        .into_iter()
        .find(|(name, _)| *name == "rich")
        .map(|(_, text)| text)
        .ok_or_else(|| "le projet garni est absent du corpus".into())
}

/// Le couple que les deux juges viennent de former.
fn verdict_of(reader: bool, schema: bool) -> Verdict {
    match (reader, schema) {
        (true, true) => Verdict::BothAccept,
        (false, false) => Verdict::BothRefuse,
        // La raison n'est pas comparée : c'est le couple qui se juge.
        (false, true) => Verdict::Blind(""),
        (true, false) => Verdict::Mendacious,
    }
}

/// Ce qu'un cas devenu faux doit montrer au lecteur du journal.
fn reproach(name: &str, expected: Verdict, reader: bool, schema: bool) -> String {
    let said = |judge: bool| if judge { "accepte" } else { "refuse" };
    if reader && !schema {
        return format!("{name} : LE SCHÉMA MENT — le lecteur accepte, le schéma refuse");
    }
    format!(
        "{name} : attendu {expected:?}, lecteur={} schéma={}",
        said(reader),
        said(schema)
    )
}

/// T11 — les motifs disent oui et non là où le domaine dit oui et non.
///
/// L'oracle est `serde` sur le vrai type, jamais le schéma lui-même. Les deux
/// seules divergences admises sont les bornes d'entier qu'un motif ne peut pas
/// compter, et elles sont nommées : une divergence de plus, ou une de moins,
/// fait tomber l'épreuve.
#[test]
fn les_motifs_disent_oui_et_non_ou_le_domaine_dit_oui_et_non() -> R<()> {
    /// Les textes que le motif accepte et que le type refuse, par `$def`.
    const ADMITTED: &[(&str, &str)] = &[
        ("Timecode", "9223372036854775808/1"),
        ("Timecode", "1/4294967296"),
    ];
    let mut wrong = Vec::new();
    for corpus in scalars::all() {
        let validator = Validator::of_def(PUBLISHED, corpus.def)?;
        for text in corpus.texts {
            let by_schema = validator.accepts_value(&serde_json::Value::String((*text).to_owned()));
            let by_reader = scalars::reads(corpus.def, text)?;
            if by_schema == by_reader {
                continue;
            }
            let admitted = ADMITTED.contains(&(corpus.def, text));
            if !(admitted && by_schema && !by_reader) {
                wrong.push(format!(
                    "{} {text:?} : lecteur={by_reader} schéma={by_schema}",
                    corpus.def
                ));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} divergence(s) entre un motif et son type :\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    Ok(())
}
