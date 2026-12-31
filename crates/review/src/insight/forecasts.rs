//! Le fichier de prévision (SV-463), écrit dans le dossier de l'analyse
//! à chaque analyse refaite, et que le serveur MCP lit quand
//! `timeline_inspect` contrôle un montage pour un réseau
//! (`cmd/svarog-mcp/src/main.rs` le câble sous le même cache).
//!
//! **Ni posts ni comptes** n'y sont : pour chaque réseau, le nombre de
//! posts terminés, ce que le modèle sait de chaque niveau des facteurs
//! que le montage fixe, et le meilleur levier de chacun
//! (`engine/model/bench.rs`). Le format est le contrat des deux côtés :
//! la fenêtre l'écrit, le serveur le relit avec ses propres types, comme
//! la fenêtre relit les réponses du serveur.
//!
//! **Et les accroches du catalogue** (SV-480) : le serveur n'a pas le
//! catalogue, livré avec Diffusion et complété par les niches de
//! l'utilisateur. Chaque réseau porte les accroches que ses posts
//! peuvent recevoir — le commun, puis celles des niches de ses comptes —
//! avec leur nom et leurs indices ; le serveur les cherche dans
//! l'ouverture du brouillon par les règles mêmes de Diffusion
//! (`svarog_timeline::guess_by_cues`).

use serde::Serialize;
use svarog_timeline::Cues;

use super::catalog::Catalog;
use super::engine::Sample;
use super::engine::model::bench::Bench;

/// Le nom du fichier, dans le dossier de l'analyse du cache.
pub(crate) const FILE: &str = "prevision.json";

/// Le contenu du fichier.
#[derive(Serialize)]
struct Forecasts<'a> {
    networks: Vec<Told<'a>>,
}

/// Un banc, et les accroches de son réseau.
#[derive(Serialize)]
struct Told<'a> {
    #[serde(flatten)]
    bench: &'a Bench,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    hooks: Vec<Hook<'a>>,
}

/// Une accroche du catalogue : son identifiant, son nom, ses indices.
#[derive(Serialize)]
struct Hook<'a> {
    id: &'a str,
    name: &'a str,
    cues: &'a Cues,
}

/// Le texte du fichier des bancs `benches`, avec les accroches de
/// `catalog` que peuvent recevoir les posts `samples` de chaque réseau.
pub(crate) fn text(benches: &[Bench], samples: &[Sample], catalog: &Catalog) -> String {
    let networks = (benches.iter())
        .map(|bench| Told {
            bench,
            hooks: hooks(catalog, samples, &bench.network),
        })
        .collect();
    serde_json::to_string(&Forecasts { networks }).unwrap_or_default()
}

/// Les accroches du commun, puis celles des niches des posts de
/// `network`, dans l'ordre du catalogue : celui où la première l'emporte
/// à égalité de points.
fn hooks<'a>(catalog: &'a Catalog, samples: &[Sample], network: &str) -> Vec<Hook<'a>> {
    let niched =
        |id: &str| (samples.iter()).any(|s| s.network == network && s.niche.as_deref() == Some(id));
    let own = (catalog.niches.iter())
        .filter(|niche| niched(&niche.id))
        .flat_map(|niche| &niche.hooks);
    (catalog.hooks.iter().chain(own))
        .map(|entry| Hook {
            id: &entry.id,
            name: &entry.fr.name,
            cues: &entry.cues,
        })
        .collect()
}
