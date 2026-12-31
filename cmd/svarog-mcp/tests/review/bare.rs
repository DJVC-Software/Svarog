//! Le client de la fenêtre, mené sans elle contre le vrai `svarog-mcp` :
//! il lit les outils publiés et les préréglages de `render_start`, et
//! survit au journal d'un serveur bavard.

use std::fs;

use svarog_review::{Call, Delivery};

use super::{Bounded, Site, TestResult, next, ready};

/// Deux fois la capacité par défaut d'un tube sous Linux `x86_64` :
/// `pipe(7)` la donne à seize pages, soit 65 536 octets. Celle des tubes
/// de macOS et de Windows n'est pas vérifiée ici ; qu'un tube non lu y
/// fige le serveur est mesuré sous Windows (`client/child.rs` de
/// svarog-review).
const PIPE_BOUND: usize = 2 * 65_536;

/// Un serveur bavard ne se fige jamais sur sa sortie d'erreur.
///
/// Sous `RUST_LOG=debug`, `svarog-mcp` journalise chaque message qu'il
/// reçoit et envoie. L'épreuve exige que deux cents appels écrivent plus
/// de [`PIPE_BOUND`] octets : sinon, un tube que personne ne lit ne se
/// remplirait pas, et elle ne prouverait rien. Si le client laissait
/// cette sortie dans un tube qu'il ne lit pas, le serveur s'y bloquerait
/// en écrivant, et la réponse suivante ne viendrait jamais.
///
/// Les mutations qu'il tue, dans `crates/review/src/client/child.rs` :
/// `.stderr(Stdio::piped())` à la place du journal et le tube rendu par
/// rmcp gardé ouvert sans lecteur, et le serveur se fige — mesuré sous
/// Windows, l'épreuve tombe sur « appel 42 » ; le même tube lâché
/// aussitôt, qui ne fige rien mais dont l'attache ne passe pas
/// `initialize`, et l'épreuve tombe sur `Ready` ;
/// `.stderr(Stdio::inherit())` ou `Stdio::null()`, et le journal reste
/// vide.
#[test]
fn a_chatty_server_never_blocks_on_its_error_output() -> TestResult {
    const CALLS: usize = 200;
    let site = Site::new("stderr")?;
    let journal = site.dir.join("svarog-mcp.log");
    let mut command = site.server();
    command.env("RUST_LOG", "debug");
    let runtime = Bounded::new()?;
    // Aucun projet à ce chemin : chaque lecture s'arrête sur le refus de
    // `project_open`, qui traverse le serveur et son journal comme une
    // réponse, et rien n'est ouvert, donc rien n'est fermé.
    let (mut link, rings) = ready(command, &journal, site.project(), &runtime)?;
    for _ in 0..CALLS {
        link.send(Call::Read);
    }
    for answered in 0..CALLS {
        let delivery =
            next(&mut link, &rings).map_err(|error| format!("appel {answered} : {error}"))?;
        let refused =
            matches!(&delivery, Delivery::Refused(refusal) if refusal.code == "unreadable");
        assert!(refused, "appel {answered} : {delivery:?}");
    }
    let written = fs::read_to_string(&journal)?;
    assert!(
        written.contains("project_open"),
        "journal de {} octets",
        written.len()
    );
    assert!(
        written.len() > PIPE_BOUND,
        "journal de {} octets",
        written.len()
    );
    Ok(())
}

/// Le client de la fenêtre lit par `tools/list` le nom de chaque outil
/// que `svarog-mcp` publie : vingt depuis SV-149, qui ajoute `preview`.
///
/// Le nombre et les noms attendus sont des littéraux : pris à une liste
/// que l'épreuve lirait ailleurs, ils s'accorderaient avec ce qu'ils
/// mesurent. Le modèle de la fenêtre ne garde pas ces noms, seulement les
/// préréglages de `render_start` (`crates/review/src/domain.rs`) : c'est
/// le client qui est éprouvé ici, pas ce que la fenêtre montre.
///
/// Les mutations qu'il tue : un client qui ne rend pas les noms qu'il lit
/// (`tools: Vec::new()` dans `crates/review/src/client/listing.rs`), qui
/// les rend deux fois, ou qui en rend d'autres ; un serveur qui en publie
/// moins (les trois `render_*` retirés du routeur de
/// `crates/mcp/src/tools.rs`).
#[test]
fn the_window_sees_the_twenty_tools_svarog_mcp_publishes() -> TestResult {
    let site = Site::new("outils")?;
    let runtime = Bounded::new()?;
    let journal = site.dir.join("svarog-mcp.log");
    let (mut link, rings) = ready(site.server(), &journal, site.project(), &runtime)?;
    link.send(Call::ListTools);
    let tools = match next(&mut link, &rings)? {
        Delivery::Listed(listing) => listing.tools,
        other => return Err(format!("tools/list : {other:?}").into()),
    };
    assert_eq!(tools.len(), 22, "{tools:?}");
    let mut names: Vec<&str> = tools.iter().map(String::as_str).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "audio_edit",
            "media_analyze",
            "media_import",
            "media_info",
            "media_list",
            "preview",
            "project_close",
            "project_new",
            "project_open",
            "project_save",
            "render_cancel",
            "render_start",
            "render_status",
            "speech_synthesize",
            "speech_voices",
            "subtitles_get",
            "subtitles_set",
            "text_layer_edit",
            "timeline_edit",
            "timeline_inspect",
            "timeline_redo",
            "timeline_undo",
        ]
    );
    Ok(())
}

/// Le client lit, du schéma de `render_start` que `svarog-mcp` publie, les
/// préréglages que le serveur accepte, dans l'ordre du schéma
/// (SV-352) : ceux que le panneau d'export offre, jamais recopiés dans la
/// fenêtre. Les noms attendus sont des littéraux.
///
/// La mutation qu'il tue, dans `crates/review/src/client/listing.rs` : le
/// `$ref` lu dans la forme d'un autre dialecte, `#/definitions/`, que le
/// serveur n'écrit pas ; aucun préréglage n'est lu.
#[test]
fn the_window_reads_the_presets_render_start_accepts() -> TestResult {
    let site = Site::new("prereglages")?;
    let runtime = Bounded::new()?;
    let journal = site.dir.join("svarog-mcp.log");
    let (mut link, rings) = ready(site.server(), &journal, site.project(), &runtime)?;
    link.send(Call::ListTools);
    let presets = match next(&mut link, &rings)? {
        Delivery::Listed(listing) => listing.presets,
        other => return Err(format!("tools/list : {other:?}").into()),
    };
    let published = [
        "youtube_1080p",
        "youtube_2160p",
        "prores_proxy",
        "tiktok",
        "reels",
        "shorts",
        "square_1080",
    ];
    assert_eq!(presets, published);
    Ok(())
}
