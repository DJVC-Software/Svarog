//! Le budget d'outils : trente noms, et le catalogue arrêté par l'ADR 0007
//! § Nommage est celui qui les nomme.
//!
//! Aucun de ces tests ne suffit seul. L'inégalité `<= 30` est muette tant
//! qu'un trente-et-unième outil n'arrive pas : sur vingt outils publiés,
//! elle passerait dix livraisons sans rien dire. Ce qui mord aujourd'hui
//! est le décompte exact, et ce qui applique l'arbitrage est l'appartenance
//! au catalogue — livrer un outil sous un nom qu'aucun ADR ne nomme tombe
//! dès la première livraison, en nommant le nom.
//!
//! Les nombres et les noms sont **écrits ici**, jamais importés d'une
//! constante de production ni dérivés de `router()` : un vérificateur bâti
//! depuis le vérifié ne garde rien. C'est la règle que `PATH_FORMAT`
//! applique déjà dans le module parent. Le tableau recopié est en revanche
//! confronté au document qui l'énonce ([`adr`]) : l'ADR est le contrat, pas
//! le vérifié.

mod adr;

use crate::testing::TestResult;
use crate::tools;

/// Le plafond de `docs/INGENIERIE.md` § 2.6, recopié à la main.
///
/// Il ne donne surtout **pas** son arité au catalogue ci-dessous : les deux
/// se comparent. Un trente-et-unième nom écrit au catalogue doit rendre ce
/// fichier rouge, non relever le plafond en silence parce qu'un tableau
/// `[&str; PLAFOND]` refusait de compiler autrement.
const PLAFOND: usize = 30;

/// Ce que le serveur publie aujourd'hui. Ce nombre se reprend à chaque
/// outil livré, et c'est voulu : il est la seule assertion qui tombe avant
/// le trente-et-unième nom.
const PUBLIES: usize = 22;

/// Le catalogue arrêté par l'ADR 0007 § Nommage, recopié à la main depuis
/// le texte de l'ADR — ni lu depuis `router()`, ni depuis l'instantané.
/// Trente noms, triés, sans doublon.
///
/// Sa longueur est libre : c'est `the_written_catalogue_is_sorted_and_free_of_duplicates`
/// qui la confronte à `PLAFOND`, et non le compilateur.
const CATALOGUE: &[&str] = &[
    "audio_edit",
    "generate",
    "localize_approve",
    "localize_run",
    "localize_status",
    "media_analyze",
    "media_import",
    "media_info",
    "media_list",
    "otio",
    "plan_edit",
    "preview",
    "project_close",
    "project_new",
    "project_open",
    "project_save",
    "render_cancel",
    "render_start",
    "render_status",
    "speech_fit",
    "speech_synthesize",
    "speech_transcribe",
    "speech_voices",
    "subtitles_get",
    "subtitles_set",
    "text_layer_edit",
    "timeline_edit",
    "timeline_inspect",
    "timeline_redo",
    "timeline_undo",
];

/// La liste fermée des domaines de l'ADR 0007 § Nommage, recopiée à la
/// main. Un domaine publié en un seul outil composé porte le nom du
/// domaine seul : `preview`, `otio`, `generate` sont leur propre domaine,
/// et non des noms hors liste.
const DOMAINES: [&str; 13] = [
    "audio",
    "generate",
    "localize",
    "media",
    "otio",
    "plan",
    "preview",
    "project",
    "render",
    "speech",
    "subtitles",
    "text_layer",
    "timeline",
];

/// Les noms que le serveur publie, lus sur le routeur de production.
fn published_names() -> Result<Vec<String>, crate::schema::SchemaError> {
    Ok(tools::router()?
        .list_all()
        .into_iter()
        .map(|tool| tool.name.to_string())
        .collect())
}

/// Le domaine d'un nom : le nom entier s'il est lui-même un domaine, sinon
/// le plus long préfixe `domaine_` qui en soit un. `text_layer_edit` se lit
/// sous `text_layer` et non sous `text`, que la liste ne porte pas.
fn domain_of(name: &str) -> Option<&'static str> {
    DOMAINES
        .into_iter()
        .filter(|domain| name == *domain || name.starts_with(&format!("{domain}_")))
        .max_by_key(|domain| domain.len())
}

#[test]
fn the_catalogue_stays_within_thirty_names() -> TestResult {
    let names = published_names()?;
    assert!(
        names.len() <= PLAFOND,
        "{} outils publiés pour un budget de {PLAFOND} : {}",
        names.len(),
        names.join(", ")
    );
    Ok(())
}

/// L'inégalité ci-dessus ne peut pas tomber avant le trente-et-unième nom.
/// Celui-ci tombe au premier outil livré, et son message dit combien de
/// places restent — c'est là que le catalogue se relit.
#[test]
fn the_published_count_is_the_one_the_adr_names() -> TestResult {
    let names = published_names()?;
    assert_eq!(
        names.len(),
        PUBLIES,
        "le décompte a changé : {} outils publiés, {PUBLIES} attendus, \
         {} places libres sur {PLAFOND}. Reprendre ce nombre, et vérifier \
         que le nom livré est au catalogue de l'ADR 0007 § Nommage.",
        names.len(),
        PLAFOND.saturating_sub(names.len()),
    );
    Ok(())
}

/// Le test qui applique l'arbitrage : un outil livré sous un nom que l'ADR
/// ne nomme pas tombe ici, en nommant ce nom. C'est ce qui empêche le
/// catalogue d'être tranché par une PR d'outil plutôt que par un
/// amendement du § Nommage.
#[test]
fn every_published_name_is_one_the_adr_catalogue_names() -> TestResult {
    let names = published_names()?;
    let strangers: Vec<&String> = names
        .iter()
        .filter(|name| !CATALOGUE.contains(&name.as_str()))
        .collect();
    assert!(
        strangers.is_empty(),
        "noms publiés hors du catalogue de l'ADR 0007 § Nommage : {strangers:?}"
    );
    Ok(())
}

/// Le catalogue recopié doit être ce qu'il prétend : trente noms distincts
/// et triés. Un doublon rendrait le test d'appartenance ci-dessus plus
/// permissif qu'il n'en a l'air, sans rien dire.
///
/// C'est ici que le budget mord sur le **catalogue arrêté**, et non sur le
/// seul publié : trente et un noms au tableau tombent ici, même si le
/// serveur n'en publie encore que vingt.
#[test]
fn the_written_catalogue_is_sorted_and_free_of_duplicates() {
    let mut sorted = CATALOGUE.to_vec();
    sorted.sort_unstable();
    assert_eq!(sorted, CATALOGUE.to_vec(), "le catalogue n'est pas trié");
    sorted.dedup();
    assert_eq!(
        sorted.len(),
        CATALOGUE.len(),
        "le catalogue porte un doublon"
    );
    assert_eq!(
        CATALOGUE.len(),
        PLAFOND,
        "le catalogue arrêté porte {} noms pour un budget de {PLAFOND}",
        CATALOGUE.len()
    );
}

/// Chaque nom publié tombe dans un domaine de la liste fermée.
///
/// Il n'est pas indépendant : tant que la garde du catalogue tient, tout
/// nom publié est un nom du catalogue, et `every_catalogue_name_falls_in_a_named_domain`
/// leur donne déjà un domaine à tous. Il ne garde pas non plus la forme
/// `domaine_action` — `domain_of` accepte n'importe quel suffixe après
/// `domaine_`. Ce qu'il porte est le jour où la garde du catalogue serait
/// relâchée : la liste fermée resterait alors le dernier filtre sur un nom
/// publié.
#[test]
fn every_published_name_falls_in_a_named_domain() -> TestResult {
    let names = published_names()?;
    for name in &names {
        assert!(
            domain_of(name).is_some(),
            "`{name}` ne tombe dans aucun domaine de la liste fermée de \
             l'ADR 0007 § Nommage : {DOMAINES:?}"
        );
    }
    Ok(())
}

/// Le contre-test du précédent : un outil composé porte le nom de son
/// domaine seul, et ne doit pas être lu comme un nom hors liste. Sans
/// cette assertion, une règle de domaine qui exigerait un `_` passerait
/// verte aujourd'hui et refuserait `preview` le jour de SV-149.
#[test]
fn a_domain_published_as_one_composed_tool_is_its_own_domain() {
    for name in ["preview", "otio", "generate"] {
        assert_eq!(
            domain_of(name),
            Some(name),
            "`{name}` devrait être un domaine"
        );
    }
    assert_eq!(domain_of("text_layer_edit"), Some("text_layer"));
    assert_eq!(domain_of("media_analyze"), Some("media"));
    assert_eq!(domain_of("waveform"), None);
}

/// Le catalogue de l'ADR est clos sur lui-même : chacun de ses trente noms
/// tombe dans un domaine de la liste. Un nom ajouté au § Nommage sans son
/// domaine tomberait ici, avant d'être livré.
#[test]
fn every_catalogue_name_falls_in_a_named_domain() {
    for name in CATALOGUE {
        assert!(
            domain_of(name).is_some(),
            "`{name}` du catalogue ne tombe dans aucun domaine : {DOMAINES:?}"
        );
    }
}

/// Le tableau recopié et la table de l'ADR sont la **même liste**. Sans ce
/// test, élargir le seul tableau élargissait le contrat sans amendement, et
/// amender le seul ADR laissait la garde appliquer un catalogue périmé.
#[test]
fn the_written_catalogue_is_the_one_the_adr_table_names() -> TestResult {
    let mut names: Vec<String> = adr::catalogue()?
        .into_iter()
        .flat_map(|row| row.noms)
        .collect();
    names.sort();
    let written: Vec<String> = CATALOGUE.iter().map(|name| (*name).to_owned()).collect();
    assert_eq!(
        names, written,
        "le tableau de `budget.rs` et la table de l'ADR 0007 § Nommage ont divergé"
    );
    Ok(())
}

/// Chaque rangée de la table annonce son compte dans sa troisième colonne :
/// un nom ajouté sans que le compte suive est une table qui se contredit.
#[test]
fn every_adr_row_counts_the_names_it_lists() -> TestResult {
    for row in adr::catalogue()? {
        assert_eq!(
            row.noms.len(),
            row.compte,
            "la rangée `{}` de l'ADR annonce {} noms et en liste {}",
            row.domaine,
            row.compte,
            row.noms.len()
        );
    }
    Ok(())
}

/// La liste fermée recopiée est celle que l'ADR ferme. L'ordre diffère —
/// le tableau d'ici est trié, la phrase de l'ADR est groupée par parenté —
/// donc la comparaison porte sur les ensembles.
#[test]
fn the_written_domains_are_the_ones_the_adr_closes_on() -> TestResult {
    let mut closed = adr::domaines()?;
    closed.sort();
    let written: Vec<String> = DOMAINES.iter().map(|name| (*name).to_owned()).collect();
    assert_eq!(
        closed, written,
        "la liste fermée de `budget.rs` et celle de l'ADR 0007 § Nommage ont divergé"
    );
    Ok(())
}
