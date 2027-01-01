//! `media_list` : la pagination, ce qu'une page pèse, ce que son schéma
//! publie, et les refus de la frontière.
//!
//! La pagination se juge deux fois. Sur des entrées bâties ici, pour ce
//! qu'aucune fixture ne donnerait — cent lignes au plus long, et une page
//! qui reprend exactement après la précédente —, et par le protocole sur
//! des médias réels, pour que le curseur qu'un test recopie soit celui
//! qu'un agent lirait.
//!
//! **Les bornes sont écrites en toutes lettres ici**, jamais importées de
//! `params` : asserter contre la constante que le code lit laisserait
//! passer un maximum abaissé, pendant que la description publiée
//! continuerait d'annoncer l'ancien. Seule la mesure d'une page pleine
//! part de `MAX_LIMIT`, parce que c'est la valeur configurée, quelle
//! qu'elle soit, qui doit tenir sous les 64 Kio.

use svarog_media::{Digest, MediaEntry, MediaFingerprint, MediaInfo, Stream};
use svarog_timeline::{FrameRate, MediaId, Timecode};

use super::super::params::{ListParams, MAX_LIMIT};
use super::super::report::{listed, listing};
use super::super::structured;
use super::*;

/// Vecteur de test publié par BLAKE3 : le condensé de l'entrée vide. Une
/// entrée bâtie ici ne lit aucun fichier, son empreinte non plus.
const EMPTY_DIGEST: &str = "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262";

/// Le média `id`, sous un nom de fichier long de `name_len` caractères.
fn entry(name_len: usize, duration: Timecode) -> Result<MediaEntry, Box<dyn StdError>> {
    let digest: Digest = EMPTY_DIGEST.parse()?;
    Ok(MediaEntry {
        path: PathBuf::from(format!("{}.mp4", "m".repeat(name_len.saturating_sub(4)))),
        fingerprint: MediaFingerprint {
            size: u64::MAX,
            head: digest,
            tail: digest,
            duration,
        },
        info: MediaInfo {
            container: "mov,mp4".to_owned(),
            duration,
            streams: vec![Stream::Video {
                codec: "h264".to_owned(),
                width: 1920,
                height: 1080,
                frame_rate: FrameRate::FPS_25,
                pixel_format: "yuv420p".to_owned(),
                color: None,
            }],
            sequence: None,
        },
        proxy: Some(PathBuf::from("proxy-540.mp4")),
        imported_at: 1_700_000_000,
    })
}

/// La page que ces paramètres demandent, sur `entries`.
fn page(
    entries: &[(MediaId, MediaEntry)],
    params: &ListParams,
) -> Result<Value, Box<dyn StdError>> {
    let page = params.page()?;
    Ok(listing(
        entries.iter().map(|(id, entry)| (*id, listed(*id, entry))),
        &page,
    ))
}

/// Une page pleine de ce qu'un média peut coûter de plus cher — un
/// identifiant de vingt chiffres, un nom de fichier de 255 caractères, une
/// durée sous ses deux formes — tient sous les 64 Kio d'une réponse
/// (ADR 0007). C'est ce qui borne `limit`, et rien d'autre.
#[test]
fn a_full_page_of_the_costliest_rows_fits_in_the_response_budget() -> TestResult {
    // Une fraction qu'aucun PGCD ne réduit, sur des entiers longs : la
    // durée la plus chère à écrire des deux façons.
    let duration = Timecode::new(1_000_000_007, 4_294_967_291)?;
    let costly = entry(255, duration)?;
    let entries: Vec<(MediaId, MediaEntry)> = (0..u64::from(MAX_LIMIT))
        .map(|rank| Ok((id(u64::MAX - rank)?, costly.clone())))
        .collect::<Result<_, Box<dyn StdError>>>()?;
    let params = ListParams {
        cursor: None,
        limit: Some(MAX_LIMIT),
        library: None,
        generated: false,
        nested_content: false,
    };
    let rendered = page(&entries, &params)?;
    let bytes = rendered.to_string().len();
    assert_eq!(
        rendered["media"].as_array().map(Vec::len),
        Some(usize::try_from(MAX_LIMIT)?),
        "la page est pleine"
    );
    assert!(bytes < 64 * 1024, "{bytes} octets");
    Ok(())
}

/// Une page reprend exactement après la précédente, et son curseur
/// s'éteint sur la dernière : l'agent lit tout le catalogue, sans
/// répétition ni saut, en suivant `next_cursor` jusqu'à `null`.
#[test]
fn each_page_resumes_after_the_previous_one_and_the_last_carries_no_cursor() -> TestResult {
    let duration = Timecode::new(5, 1)?;
    let entries: Vec<(MediaId, MediaEntry)> = (0..5)
        .map(|rank| Ok((id(rank)?, entry(12, duration)?)))
        .collect::<Result<_, Box<dyn StdError>>>()?;
    let mut cursor = None;
    let mut seen: Vec<String> = Vec::new();
    for _ in 0..3 {
        let params = ListParams {
            cursor: cursor.clone(),
            limit: Some(2),
            library: None,
            generated: false,
            nested_content: false,
        };
        let rendered = page(&entries, &params)?;
        let listed = rendered["media"].as_array().cloned().unwrap_or_default();
        seen.extend(
            listed
                .iter()
                .filter_map(|media| media["id"].as_str().map(ToOwned::to_owned)),
        );
        cursor = rendered["next_cursor"].as_str().map(ToOwned::to_owned);
    }
    assert_eq!(seen, ["0", "1", "2", "3", "4"]);
    assert_eq!(cursor, None, "la dernière page n'a pas de suite");
    Ok(())
}

/// Une limite hors des bornes est refusée avec la borne franchie :
/// rabattre en silence rendrait une page que l'agent lirait comme
/// complète (ADR 0007). Les deux bouts sont joués — zéro média par page
/// n'est pas une page.
#[tokio::test]
async fn a_limit_outside_its_bounds_is_refused_with_the_bound() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    let above = session.call("media_list", json!({ "limit": 101 })).await?;
    let none = session.call("media_list", json!({ "limit": 0 })).await?;
    let above = refusal(&above)?.clone();
    let none = refusal(&none)?.clone();
    session.end().await?;

    assert_eq!(above["code"], json!("invalid_limit"), "{above}");
    assert_eq!(above["details"]["maximum"], json!(100), "{above}");
    assert_eq!(above["details"]["parameter"], json!("limit"), "{above}");
    assert_eq!(none["code"], json!("invalid_limit"), "{none}");
    assert_eq!(none["details"]["minimum"], json!(1), "{none}");
    Ok(())
}

/// Une page dont l'agent ne dit pas la taille en porte cinquante : la
/// valeur par défaut est du contrat publié, et rien ne l'exerçait — la
/// ramener à un laissait toute la suite verte.
#[test]
fn a_page_whose_size_is_not_given_carries_fifty_media() -> TestResult {
    let duration = Timecode::new(5, 1)?;
    let entries: Vec<(MediaId, MediaEntry)> = (0..60)
        .map(|rank| Ok((id(rank)?, entry(12, duration)?)))
        .collect::<Result<_, Box<dyn StdError>>>()?;
    let params = ListParams {
        cursor: None,
        limit: None,
        library: None,
        generated: false,
        nested_content: false,
    };
    let rendered = page(&entries, &params)?;

    assert_eq!(
        rendered["media"].as_array().map(Vec::len),
        Some(50),
        "{rendered}"
    );
    assert!(rendered["next_cursor"].is_string(), "{rendered}");
    Ok(())
}

/// Un temps sort deux fois (ADR 0007) : `duration` dans la forme que le
/// domaine sérialise, que l'agent recopie telle quelle dans un paramètre,
/// et `duration_display` pour qu'il raisonne. Seule la seconde était
/// assurée : une `duration` rendue en nombre, en objet, ou en
/// `HH:MM:SS.mmm` serait passée.
#[test]
fn a_listed_medium_writes_its_duration_in_both_forms() -> TestResult {
    // Une fraction qui n'est pas un entier : les deux écritures ne se
    // ressemblent pas, et l'une ne peut pas tenir lieu de l'autre.
    let duration = Timecode::new(7, 2)?;
    let entries = vec![(id(1)?, entry(12, duration)?)];
    let params = ListParams {
        cursor: None,
        limit: Some(1),
        library: None,
        generated: false,
        nested_content: false,
    };
    let rendered = page(&entries, &params)?;
    let listed = &rendered["media"][0];

    assert_eq!(listed["duration"], json!("7/2"), "{listed}");
    assert_eq!(
        listed["duration_display"],
        json!("00:00:03.500"),
        "{listed}"
    );
    Ok(())
}

/// Les bornes et la valeur par défaut de `limit` sont dans le schéma
/// publié, pas seulement dans une phrase : un client qui valide avant
/// d'appeler refuse `0` et `100000` chez lui, au lieu de se les faire
/// refuser au retour (ADR 0007, « Pagination »). Le test écrit les trois
/// nombres, ce qui lie aussi la description aux constantes : abaisser
/// `MAX_LIMIT` fait tomber le schéma et laisse voir la phrase périmée.
#[tokio::test]
async fn the_published_schema_declares_the_bounds_and_the_default_of_limit() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    let tools = session.tools().await?;
    session.end().await?;

    let listed = tools
        .iter()
        .find(|tool| tool["name"] == json!("media_list"))
        .ok_or("media_list n'est pas publié")?;
    let limit = &listed["inputSchema"]["properties"]["limit"];
    assert_eq!(limit["minimum"], json!(1), "{limit}");
    assert_eq!(limit["maximum"], json!(100), "{limit}");
    assert_eq!(limit["default"], json!(50), "{limit}");
    let description = limit["description"].as_str().unwrap_or_default();
    assert!(description.contains("de 1 à 100"), "{limit}");
    assert!(description.contains("50 par défaut"), "{limit}");
    Ok(())
}

/// Un objet de réponse au-delà des 64 Kio de l'ADR est un refus, jamais
/// une troncature : une réponse tronquée est une réponse fausse que
/// l'agent lit comme complète. Les trois outils bornent ce qu'ils rendent,
/// mais un conteneur aux flux innombrables ferait déborder `media_info` ;
/// aucune fixture n'en donne un, et le plafond se juge donc sur la
/// fonction que les trois traversent.
#[test]
fn a_response_beyond_the_ceiling_is_refused_rather_than_truncated() -> TestResult {
    let overflowing = json!({ "container": "m".repeat(64 * 1024) });
    let refused = structured(overflowing).err().ok_or("refus attendu")?;
    assert_eq!(refused.code, "response_too_large");

    // Le plafond borne, il ne ferme pas : ce qui tient passe.
    let fitting = json!({ "container": "m".repeat(60 * 1024) });
    assert!(structured(fitting).is_ok());
    Ok(())
}

/// Un curseur qui n'a pas la forme que l'outil écrit n'est pas un curseur :
/// l'agent recopie `next_cursor`, il ne le compose pas.
#[tokio::test]
async fn a_forged_cursor_is_refused() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    let result = session.call("media_list", json!({ "cursor": "3" })).await?;
    let refused = refusal(&result)?;
    session.end().await?;

    assert_eq!(refused["code"], json!("invalid_cursor"), "{refused}");
    assert_eq!(
        refused["details"]["parameter"],
        json!("cursor"),
        "{refused}"
    );
    Ok(())
}

/// Un curseur de la bonne forme dont le média n'est plus dans l'index est
/// périmé : reprendre après un média retiré sauterait la ligne suivante
/// sans que rien ne le dise.
#[tokio::test]
async fn a_cursor_naming_a_medium_the_index_no_longer_has_is_refused() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let result = session
        .call("media_list", json!({ "cursor": "m:4096" }))
        .await?;
    let refused = refusal(&result)?;
    session.end().await?;

    assert_eq!(refused["code"], json!("invalid_cursor"), "{refused}");
    Ok(())
}

/// Sans projet ouvert, l'index est vide : rendre une liste vide dirait à
/// l'agent que son projet n'a pas de média, quand c'est son projet qui
/// n'est pas ouvert.
#[tokio::test]
async fn listing_without_an_open_project_is_refused() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    let result = session.call("media_list", json!({})).await?;
    let refused = refusal(&result)?;
    session.end().await?;

    assert_eq!(refused["code"], json!("no_project"), "{refused}");
    Ok(())
}

/// Le curseur d'une page réelle, recopié tel que l'agent le lirait : la
/// seconde page reprend après la première, et n'a pas de suite.
#[tokio::test]
async fn the_cursor_of_a_real_page_reads_the_next_one() -> TestResult {
    let Some(first) = fixture("testsrc-720p-noaudio-5s.mp4")? else {
        return Ok(());
    };
    let Some(second) = fixture("sine-440-10s.wav")? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    import(&mut session, &first).await?;
    import(&mut session, &second).await?;

    let head = success(&session.call("media_list", json!({ "limit": 1 })).await?)?.clone();
    let cursor = head["next_cursor"]
        .as_str()
        .ok_or_else(|| format!("curseur absent : {head}"))?;
    let tail = success(
        &session
            .call("media_list", json!({ "cursor": cursor }))
            .await?,
    )?
    .clone();
    session.end().await?;

    assert_eq!(head["media"].as_array().map(Vec::len), Some(1), "{head}");
    assert_eq!(tail["media"].as_array().map(Vec::len), Some(1), "{tail}");
    assert_ne!(head["media"][0]["id"], tail["media"][0]["id"]);
    assert_eq!(tail["next_cursor"], Value::Null, "{tail}");
    Ok(())
}
