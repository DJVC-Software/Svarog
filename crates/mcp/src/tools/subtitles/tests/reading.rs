//! Ce que `subtitles_get` lit du disque, et ce qu'il refuse de rendre.
//!
//! Les bornes de taille sont à côté (`size.rs`) : ce qui se mesure ici est
//! la lecture — le fichier relu à chaque appel, celui qui a disparu, et le
//! nom du paramètre qu'un refus rend.

use serde_json::json;

use crate::testing::{TestResult, Workspace};

use super::{GET, HAND_WRITTEN, SET, bench, get, refusal, set, srt_path, success};

/// Le fichier est relu du disque à chaque appel, jamais gardé en mémoire à
/// l'attache : une correction faite à côté — à la main, ou par une passe de
/// localisation — est vue par la lecture suivante.
///
/// La mutation : retenir le texte reçu par `subtitles_set`. L'agent lirait
/// alors ce qu'il a envoyé, et non ce que le rendu incrustera.
#[tokio::test]
async fn get_reads_the_file_again() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("projet.svarog");
    let mut session = bench(&workspace, &path).await?;
    success(&set(&mut session, "fr", HAND_WRITTEN).await?)?;
    let corrected = "1\n00:00:00,000 --> 00:00:02,000\nCorrigé à la main.\n\n";
    std::fs::write(srt_path(&path, "fr"), corrected)?;
    assert_eq!(get(&mut session, "fr").await?, corrected);
    session.end().await?;
    Ok(())
}

/// Une étiquette malformée envoyée à `subtitles_get` nomme `language`, et
/// non le `subtitle_language` de `render_start`.
///
/// **La mutation qu'il tue** : n'importe quel autre nom passé à
/// `language::read` dans `params.rs`. Le test de `tools/language.rs` ne la
/// voit pas — il donne le littéral à la porte et lui redemande le même
/// littéral, si bien que son vérificateur porte la constante de l'appel.
/// Seul un appel par le protocole mesure ce que l'**appelant** a écrit.
#[tokio::test]
async fn get_names_its_own_parameter_when_the_tag_is_malformed() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("projet.svarog");
    let mut session = bench(&workspace, &path).await?;
    let result = session.call(GET, json!({ "language": "xx-YY-zz" })).await?;
    let refusal = refusal(&result)?;
    assert_eq!(refusal["code"], json!("invalid_language"), "{result}");
    assert_eq!(refusal["details"], json!({ "parameter": "language" }));
    session.end().await?;
    Ok(())
}

/// Une piste **attachée** dont le fichier a disparu du répertoire frère
/// n'est pas une piste inconnue, et le refus ne dit pas où le fichier était.
///
/// Le chemin dérivé est ce que toute la conception cache à l'agent ; le
/// message du domaine, `lire {path} : {source}`, l'imprimait en clair —
/// chemin du projet et de son répertoire frère compris.
///
/// **La mutation qu'il tue** : rendre le refus du service tel quel
/// (`map_err(ToolError::from)`), c'est-à-dire l'état livré avant ce
/// correctif. Le code deviendrait `unreadable`, et le message porterait le
/// chemin.
#[tokio::test]
async fn get_refuses_an_attached_track_whose_file_vanished_without_naming_it() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("projet.svarog");
    let mut session = bench(&workspace, &path).await?;
    success(&set(&mut session, "fr", HAND_WRITTEN).await?)?;
    std::fs::remove_file(srt_path(&path, "fr"))?;

    let result = session.call(GET, json!({ "language": "fr" })).await?;
    let refusal = refusal(&result)?;
    assert_eq!(refusal["code"], json!("unreadable_subtitles"), "{result}");
    assert_eq!(
        refusal["message"],
        json!("les sous-titres attachés à la langue « fr » ne se lisent plus")
    );
    assert_eq!(
        refusal["details"],
        json!({ "language": "fr", "parameter": "language" })
    );
    assert!(
        !result.to_string().contains("projet.svarog"),
        "{result} : aucun chemin ne sort de la réponse"
    );
    session.end().await?;
    Ok(())
}

/// Le modèle d'un sous-titre incrusté (SV-423) se relit sous le nom que
/// l'agent a écrit, et un modèle inconnu est hors schéma.
#[tokio::test]
async fn a_preset_comes_back_under_the_name_it_was_given() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("projet.svarog");
    let mut session = bench(&workspace, &path).await?;
    let style = json!({ "font": "DejaVu Sans", "size": 48, "margin": 40, "preset": "tiktok" });
    let arguments = json!({ "language": "fr", "mode": "burn_in", "style": style,
        "srt": HAND_WRITTEN });
    success(&session.call(SET, arguments).await?)?;
    let body = super::get_body(&mut session, "fr").await?;
    assert_eq!(body["style"]["preset"], json!("tiktok"), "{body}");
    let mut unknown = style.clone();
    unknown["preset"] = json!("comic");
    let arguments = json!({ "language": "fr", "mode": "burn_in", "style": unknown,
        "srt": HAND_WRITTEN });
    let refused = session.call(SET, arguments).await?;
    assert_eq!(refusal(&refused)?["code"], json!("invalid_params"));
    session.end().await?;
    Ok(())
}

/// Le karaoké d'un sous-titre incrusté (SV-424) se relit sous les mots
/// que l'agent a écrits, ses défauts posés ; hors bornes, il est refusé
/// en nommant son champ, et rien n'est attaché.
#[tokio::test]
async fn a_karaoke_comes_back_as_written_and_out_of_bounds_is_refused() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("projet.svarog");
    let mut session = bench(&workspace, &path).await?;
    let karaoke = json!({ "words_per_group": 3, "accent": "#ffd400ff" });
    let style = json!({ "font": "DejaVu Sans", "size": 48, "margin": 40, "karaoke": karaoke });
    let arguments = json!({ "language": "fr", "mode": "burn_in", "style": style,
        "srt": HAND_WRITTEN });
    success(&session.call(SET, arguments).await?)?;
    let body = super::get_body(&mut session, "fr").await?;
    let expected = json!({ "words_per_group": 3, "accent": "#ffd400ff",
        "scale_percent": 100, "entrance": "none", "uppercase": false, "word_pop": false,
        "max_width_percent": 80 });
    assert_eq!(body["style"]["karaoke"], expected, "{body}");
    let mut six = style.clone();
    six["karaoke"]["words_per_group"] = json!(6);
    let arguments = json!({ "language": "sr-Latn", "mode": "burn_in", "style": six,
        "srt": HAND_WRITTEN });
    let refused = session.call(SET, arguments).await?;
    let body = refusal(&refused)?;
    assert_eq!(body["code"], json!("invalid_params"), "{body}");
    assert_eq!(
        body["details"]["parameter"],
        json!("style.karaoke.words_per_group")
    );
    session.end().await?;
    Ok(())
}

/// Des mots horodatés (SV-424) s'attachent sans `SubRip` écrit par
/// l'agent : `subtitles_get` relit une réplique par mot ; donnés avec
/// `srt`, ils sont refusés en se nommant.
#[tokio::test]
async fn timed_words_attach_one_cue_each_and_exclude_an_srt() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("projet.svarog");
    let mut session = bench(&workspace, &path).await?;
    let words = json!([
        { "text": "On", "start": "00:00:00.100", "end": "00:00:00.400" },
        { "text": "monte.", "start": "00:00:00.400", "end": "00:00:00.900" },
    ]);
    let arguments = json!({ "language": "fr", "mode": "sidecar", "words": words });
    success(&session.call(SET, arguments).await?)?;
    let body = super::get_body(&mut session, "fr").await?;
    let expected = "1\n00:00:00,100 --> 00:00:00,400\nOn\n\n\
                    2\n00:00:00,400 --> 00:00:00,900\nmonte.\n\n";
    assert_eq!(body["srt"], json!(expected), "{body}");
    let both = json!({ "language": "fr", "mode": "sidecar", "words": words,
        "srt": HAND_WRITTEN });
    let refused = session.call(SET, both).await?;
    let body = refusal(&refused)?;
    assert_eq!(body["code"], json!("exclusive_params"), "{body}");
    assert_eq!(body["details"]["parameter"], json!("words"));
    session.end().await?;
    Ok(())
}
