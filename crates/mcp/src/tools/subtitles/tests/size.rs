//! Les deux bornes de taille, et leurs deux unités.
//!
//! Le schéma publie `maxLength` en **caractères** ; le plafond de l'ADR
//! 0007 compte les **octets** d'une réponse, échappement JSON compris. Le
//! serbe cyrillique pèse deux octets par lettre : il existait donc une
//! bande entière de textes qui respectaient la borne publiée et ne
//! ressortaient jamais par `subtitles_get`. Ces tests-là la mesurent, et
//! exigent que l'attache refuse au lieu de laisser le projet porter une
//! piste que l'outil ne sait plus rendre.

use std::fmt::Write as _;

use serde_json::json;

use crate::testing::{TestResult, Workspace};

use super::{GET, HAND_WRITTEN, SET, bench, get, refusal, set, srt_path, success};

/// Le plafond de l'ADR 0007, tel que `tools/subtitles.rs` le porte.
const CAP: usize = 64 * 1024;

/// `HH:MM:SS,mmm` à la seconde : la forme que le lecteur `SubRip` attend.
fn stamp(seconds: usize) -> String {
    format!(
        "{:02}:{:02}:{:02},000",
        seconds / 3600,
        (seconds / 60) % 60,
        seconds % 60
    )
}

/// Ce que pèserait la réponse de `subtitles_get` pour ce texte-là, sous
/// `sidecar`.
///
/// **Oracle indépendant** : l'objet est écrit ici, champ par champ, depuis
/// ce que la description publiée promet — et non demandé à `report::read`,
/// qui est le code mesuré. Une enveloppe qui changerait d'un côté sans
/// l'autre ferait tomber ces tests, ce qui est le but.
fn response_bytes(language: &str, srt: &str) -> usize {
    json!({ "language": language, "mode": "sidecar", "style": null, "srt": srt })
        .to_string()
        .len()
}

/// Deux `SubRip` serbes cyrilliques : le plus long dont la réponse tienne
/// encore sous le plafond, et le premier qui n'y tienne plus.
fn around_the_cap(language: &str) -> Result<(String, String), std::fmt::Error> {
    let mut fitting = String::new();
    let mut text = String::new();
    for index in 1_usize.. {
        write!(
            text,
            "{index}\n{} --> {}\nПрва линија реплике, довољно дуга,\nи друга линија испод ње.\n\n",
            stamp(index - 1),
            stamp(index)
        )?;
        if response_bytes(language, &text) > CAP {
            return Ok((fitting, text));
        }
        fitting.clone_from(&text);
    }
    unreachable!("la boucle rend dès que le plafond est franchi")
}

/// **Le constat bloquant, mesuré.** Un `SubRip` cyrillique très en dessous de
/// la borne publiée ne ressortirait pas : l'attache le refuse, et rien
/// n'entre dans le répertoire frère.
///
/// Les trois mesures ci-dessous disent l'écart en entier, et il est plus
/// large que le constat ne l'annonçait : le texte fait environ la moitié de
/// la borne publiée **en caractères**, il tient même sous les 64 Ki
/// **octets** d'UTF-8 brut, et c'est l'échappement JSON des fins de ligne
/// qui le fait franchir le plafond de la réponse. Aucune des deux lectures
/// naïves — compter les caractères, compter les octets du texte — ne le
/// voit ; seule la réponse formée le voit.
///
/// Sans ce refus, `subtitles_set` créait lui-même l'état où le critère
/// d'acceptation du ticket — « aller-retour set → get identique » — cesse
/// de tenir, et sur la langue de sortie du cas fondateur.
///
/// **La mutation qu'il tue** : retirer l'appel à `fits` dans
/// `subtitles_set`, c'est-à-dire l'état livré avant ce correctif. L'attache
/// aboutirait, le fichier resterait sur le disque, et c'est `subtitles_get`
/// qui refuserait — trop tard.
#[tokio::test]
async fn set_refuses_a_cyrillic_srt_that_get_could_never_return() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("projet.svarog");
    let mut session = bench(&workspace, &path).await?;
    let (_, over) = around_the_cap("sr-Cyrl")?;
    assert!(
        over.chars().count() < CAP,
        "{} caractères : sous la borne publiée en maxLength",
        over.chars().count()
    );
    assert!(
        over.len() < CAP,
        "{} octets : même l'UTF-8 brut tient sous le plafond",
        over.len()
    );
    assert!(
        response_bytes("sr-Cyrl", &over) > CAP,
        "{} octets de réponse : c'est l'enveloppe qui décide",
        response_bytes("sr-Cyrl", &over)
    );

    let refused = session
        .call(
            SET,
            json!({ "language": "sr-Cyrl", "mode": "sidecar", "srt": over }),
        )
        .await?;
    let refusal = refusal(&refused)?;
    assert_eq!(refusal["code"], json!("subtitles_too_large"), "{refused}");
    assert_eq!(refusal["details"], json!({ "parameter": "srt" }));
    assert!(
        !srt_path(&path, "sr-Cyrl").exists(),
        "un texte refusé ne laisse rien dans le répertoire frère"
    );
    session.end().await?;
    Ok(())
}

/// La borne n'est pas serrée au point d'interdire ce qu'elle devrait
/// laisser passer : le plus long texte dont la réponse tienne fait
/// l'aller-retour entier, octet pour octet.
///
/// Les deux tests vont par paire : celui d'au-dessus seul serait satisfait
/// par un refus de tout, celui-ci seul par un refus de rien.
#[tokio::test]
async fn a_cyrillic_srt_at_the_cap_still_makes_the_round_trip() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("projet.svarog");
    let mut session = bench(&workspace, &path).await?;
    let (fitting, _) = around_the_cap("sr-Cyrl")?;
    assert!(fitting.len() > CAP / 2, "{} octets", fitting.len());
    success(&set(&mut session, "sr-Cyrl", &fitting).await?)?;
    assert_eq!(get(&mut session, "sr-Cyrl").await?, fitting);
    session.end().await?;
    Ok(())
}

/// La même borne vaut pour le texte lu par `path`, qui n'en publiait
/// aucune : un fichier trop gros est refusé, et le refus nomme `path`.
///
/// Celui-ci ne distingue pas *quand* la taille est jugée — lire puis
/// mesurer donnerait le même refus. C'est le test suivant qui le fait.
#[tokio::test]
async fn set_refuses_a_file_that_get_could_never_return() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("projet.svarog");
    let source = workspace.path().join("trop-long.srt");
    let (_, over) = around_the_cap("sr-Cyrl")?;
    std::fs::write(&source, &over)?;
    let mut session = bench(&workspace, &path).await?;
    let refused = session
        .call(
            SET,
            json!({
                "language": "sr-Cyrl",
                "mode": "sidecar",
                "path": source.to_string_lossy(),
            }),
        )
        .await?;
    let refusal = refusal(&refused)?;
    assert_eq!(refusal["code"], json!("subtitles_too_large"), "{refused}");
    assert_eq!(
        refusal["details"],
        json!({ "parameter": "path" }),
        "le refus nomme le champ que l'agent a écrit"
    );
    assert!(!srt_path(&path, "sr-Cyrl").exists());
    session.end().await?;
    Ok(())
}

/// La taille est jugée **avant** que le fichier soit chargé : elle ne
/// dépend pas de ce qu'il contient, ni même de son décodage.
///
/// Sans cette précédence, `read_to_string` charge un fichier d'un
/// gigaoctet en mémoire pour le refuser après coup — ce qu'aucun test ne
/// peut observer directement. Le discriminant est un fichier **trop gros et
/// hors UTF-8** : jugé sur sa taille, il est `subtitles_too_large` ; lu
/// d'abord, son décodage échoue et le refus devient `unreadable`, qui dit à
/// l'agent de corriger un encodage là où c'est la longueur qui est en
/// cause.
///
/// **La mutation qu'il tue** : retirer la comparaison de `metadata().len()`
/// dans `read_file` et ne garder que la mesure faite sur le texte lu.
#[tokio::test]
async fn set_judges_the_size_of_a_file_before_decoding_it() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("projet.svarog");
    let source = workspace.path().join("binaire.srt");
    std::fs::write(&source, vec![0xFF_u8; CAP + 1])?;
    let mut session = bench(&workspace, &path).await?;
    let refused = session
        .call(
            SET,
            json!({
                "language": "sr-Cyrl",
                "mode": "sidecar",
                "path": source.to_string_lossy(),
            }),
        )
        .await?;
    let refusal = refusal(&refused)?;
    assert_eq!(
        refusal["code"],
        json!("subtitles_too_large"),
        "{refused} : la longueur avant le contenu"
    );
    assert_eq!(refusal["details"], json!({ "parameter": "path" }));
    session.end().await?;
    Ok(())
}

/// Le plafond de la **réponse** garde encore ce que l'attache ne peut pas
/// garder : le fichier du répertoire frère a pu grandir depuis, à la main
/// ou par une passe de localisation. La réponse est alors **refusée**,
/// jamais tronquée — une réponse tronquée est une réponse fausse que
/// l'agent lit comme complète, et un `.srt` amputé passerait au rendu.
///
/// C'est ce qui reste de l'ancien test une fois que l'attache a cessé
/// d'accepter l'infaisable : il ne mesure plus une bande d'entrées
/// acceptées et irrécupérables — elle n'existe plus —, mais le seul état
/// qui puisse encore la produire.
#[tokio::test]
async fn a_file_grown_past_the_cap_on_disk_is_refused_and_not_truncated() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("projet.svarog");
    let mut session = bench(&workspace, &path).await?;
    success(&set(&mut session, "fr", HAND_WRITTEN).await?)?;

    let (_, grown) = around_the_cap("fr")?;
    std::fs::write(srt_path(&path, "fr"), &grown)?;
    let read = session.call(GET, json!({ "language": "fr" })).await?;
    assert_eq!(
        refusal(&read)?["code"],
        json!("response_too_large"),
        "{read}"
    );
    assert_eq!(
        std::fs::read_to_string(srt_path(&path, "fr"))?,
        grown,
        "le fichier est entier : c'est la réponse qui est refusée"
    );
    session.end().await?;
    Ok(())
}
