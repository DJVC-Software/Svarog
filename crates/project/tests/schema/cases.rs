//! Les textes mutés, et ce que chacun des deux juges en dit.
//!
//! Le lecteur du dépôt (`Project::from_json`) et le schéma publié (boon) jugent
//! le même texte. Chaque cas déclare le couple attendu, et l'épreuve le vérifie
//! des deux côtés : c'est ce qui la rend capable de tomber dans les deux sens —
//! un schéma qui s'ouvre, et un schéma qui devient plus strict que le lecteur.
//!
//! [`Verdict::Blind`] nomme ce qu'un schéma de forme ne peut pas dire, avec sa
//! raison. Ces lignes ne sont pas des échecs : elles sont le prix, mesuré, de
//! décrire une forme et non un domaine. Rendre une de ces règles exprimable
//! sans déplacer sa ligne vers [`Verdict::BothRefuse`] fait tomber l'épreuve,
//! et c'est voulu.
//!
//! Trois [`Verdict::BothAccept`] portent un numéro de ticket : ils disent que
//! les deux juges sont d'accord sur quelque chose que l'ADR 0005 voulait
//! interdire. Le schéma ne peut pas mentir sur une règle que le lecteur ne
//! tient pas ; c'est le lecteur qu'il faut reprendre (SV-336, SV-337).

use std::error::Error as StdError;

use serde_json::Value;

type R<T> = Result<T, Box<dyn StdError>>;

/// Ce que les deux juges doivent dire d'un texte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Les deux acceptent : le schéma n'est pas plus exigeant que le lecteur.
    BothAccept,
    /// Les deux refusent : le schéma tient la règle.
    BothRefuse,
    /// Le lecteur refuse, le schéma accepte. La raison dit pourquoi aucun
    /// JSON Schema 2020-12 ne peut l'écrire.
    Blind(&'static str),
    /// Le schéma refuse ce que le lecteur accepte. Aucun cas ne l'attend : un
    /// schéma qui refuse un fichier valide ment sur le format, et le dire ainsi
    /// rend l'épreuve capable de tomber dans ce sens-là aussi.
    Mendacious,
}

/// Un cas : son nom, le texte muté, le couple attendu.
pub struct Case {
    /// Ce que la mutation fait, en quelques mots.
    pub name: &'static str,
    /// Le texte à juger.
    pub text: String,
    /// Ce que les deux juges doivent en dire.
    pub verdict: Verdict,
}

/// Une mutation par substitution : son nom, ce qu'elle remplace, par quoi, et
/// ce que les deux juges doivent dire du résultat.
type Row = (&'static str, &'static str, &'static str, Verdict);

mod subtitles;
mod tables;

use Verdict::{BothAccept, BothRefuse};
use subtitles::ON_SUBTITLES;
use tables::{ON_RICH, RATIONALS, SCALARS, VERSION_AND_ROOT};
/// Remplace la première occurrence, et crie si elle n'est pas là.
///
/// Une mutation qui ne mute rien rendrait l'épreuve muette au lieu de fausse :
/// elle jugerait le texte intact et le trouverait bon.
fn sub(text: &str, from: &str, to: &str) -> String {
    assert!(
        text.contains(from),
        "mutation absente du texte de base : {from}"
    );
    text.replacen(from, to, 1)
}

/// Les cas d'une table, appliqués à un texte.
fn applied(text: &str, rows: &[Row], out: &mut Vec<Case>) {
    for &(name, from, to, verdict) in rows {
        out.push(Case {
            name,
            text: sub(text, from, to),
            verdict,
        });
    }
}

/// Remplace la valeur de `glossary` : le bloc est trop gros pour une
/// substitution de texte lisible.
fn glossary_is(text: &str, value: &str) -> R<String> {
    let mut root: Value = serde_json::from_str(text)?;
    let replacement: Value = serde_json::from_str(value)?;
    let fields = root.as_object_mut().ok_or("racine non objet")?;
    fields.insert("glossary".to_owned(), replacement);
    Ok(serde_json::to_string_pretty(&root)?)
}

/// Les cas qu'une substitution littérale n'exprime pas : les deux textes
/// intacts, un glossaire remplacé en entier, un contenu trop long à écrire ici.
fn special(base: &str, rich: &str, out: &mut Vec<Case>) -> R<()> {
    let long = format!("\"content\": \"{}\"", "a".repeat(2001));
    let cases = [
        ("intact", base.to_owned(), BothAccept),
        ("garni intact", rich.to_owned(), BothAccept),
        ("glossaire nul", glossary_is(base, "null")?, BothAccept),
        ("glossaire vide", glossary_is(base, "{}")?, BothAccept),
        (
            "contenu de 2001 caractères",
            sub(base, "\"content\": \"Titre\"", &long),
            BothRefuse,
        ),
    ];
    for (name, text, verdict) in cases {
        out.push(Case {
            name,
            text,
            verdict,
        });
    }
    Ok(())
}

/// Tous les cas, dans l'ordre où ils se lisent.
///
/// `base` est le projet de référence, `rich` le projet garni.
///
/// # Errors
///
/// Remonte un texte de base qui n'est pas du JSON, ou dont la racine n'est pas
/// un objet.
pub fn all(base: &str, rich: &str) -> R<Vec<Case>> {
    let mut cases = Vec::new();
    applied(base, VERSION_AND_ROOT, &mut cases);
    applied(base, RATIONALS, &mut cases);
    applied(base, SCALARS, &mut cases);
    applied(base, ON_SUBTITLES, &mut cases);
    applied(rich, ON_RICH, &mut cases);
    special(base, rich, &mut cases)?;
    Ok(cases)
}
