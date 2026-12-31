//! Le fichier de prévision (SV-480) porte, pour chaque réseau, les
//! accroches du catalogue que ses posts peuvent recevoir : le commun,
//! puis celles des niches de ses comptes, avec leurs indices.

use serde_json::Value;

use super::engine::sample;
use crate::insight::catalog::Catalog;
use crate::insight::engine::model::bench::benches;
use crate::insight::forecasts::text;

#[test]
fn each_network_carries_the_hooks_its_posts_can_receive() -> Result<(), Box<dyn std::error::Error>>
{
    let catalog = Catalog::shipped()?;
    let mut funny = sample(("a", "tiktok"), 9, 1_000.0, &[]);
    funny.niche = Some("humor".to_owned());
    let plain = sample(("b", "youtube"), 9, 1_000.0, &[]);
    let samples = vec![funny, plain];
    let read: Value = serde_json::from_str(&text(&benches(&samples, None), &samples, &catalog))?;
    let ids = |network: &str| -> Vec<String> {
        let networks = read["networks"].as_array().into_iter().flatten();
        let bench = networks.filter(|bench| bench["network"] == network);
        let hooks = bench.flat_map(|bench| bench["hooks"].as_array().into_iter().flatten());
        hooks
            .filter_map(|hook| hook["id"].as_str().map(str::to_owned))
            .collect()
    };
    let common = catalog.hooks.len();
    let (tiktok, youtube) = (ids("tiktok"), ids("youtube"));
    assert_eq!(youtube.len(), common, "le commun seul : {youtube:?}");
    assert_eq!(tiktok[..common], youtube[..], "le commun d'abord");
    let humor = catalog.niche(Some("humor")).ok_or("humour")?;
    assert_eq!(tiktok.len(), common + humor.hooks.len(), "puis l'humour");
    let first = &read["networks"][0]["hooks"][0];
    assert_eq!(first["cues"]["question"], true, "{first}");
    assert!(first["name"].is_string());
    Ok(())
}
