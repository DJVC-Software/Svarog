//! L'oracle : une seconde session sur le même projet, qui lit ce que le
//! serveur en rend, et jamais ce que la fenêtre en garde.
//!
//! Ce que `timeline_inspect` rend se traduit ici en [`Drawing`] sans rien
//! emprunter à `svarog-review` : un clip se nomme du fichier que
//! `media_list` donne à son média, sinon de l'identifiant du média ; un
//! pavé va de sa position à sa fin rendue (`end`, `range.end`) ; un fondu
//! s'étend d'une demi-durée de chaque côté de sa coupe ; une piste est
//! verrouillée si son résumé le dit ; les pistes vont dans l'ordre de
//! l'image (SV-442) ; un temps `"num/den"` vaut
//! `num × 40 / den` pixels.

use std::collections::HashMap;
use std::error::Error as StdError;

use serde_json::{Value, json};

use super::Site;
use super::author::Author;
use super::drawing::{Drawing, Lane, ranks};

/// Ce que le serveur rend du projet de `site`, lu par une session à elle
/// qui l'ouvre, le lit page après page, puis le ferme.
pub fn read(site: &Site) -> Result<Drawing, Box<dyn StdError>> {
    let (timeline, media) = pages(site)?;
    drawing(&timeline, &media)
}

/// Chaque page de `timeline_inspect`, puis chaque page de `media_list`,
/// que rend du projet de `site` une session qui l'ouvre puis le ferme.
pub fn pages(site: &Site) -> Result<(Vec<Value>, Vec<Value>), Box<dyn StdError>> {
    let mut oracle = Author::start(site, "oracle.log")?;
    oracle.call("project_open", &json!({ "path": path(site)? }))?;
    let timeline = every_page(&mut oracle, "timeline_inspect")?;
    let media = every_page(&mut oracle, "media_list")?;
    oracle.call("project_close", &json!({}))?;
    oracle.finish()?;
    Ok((timeline, media))
}

/// Le refus que `project_open` oppose à une seconde session sur le projet
/// de `site` : son code, puis son message.
pub fn refusal(site: &Site) -> Result<Vec<String>, Box<dyn StdError>> {
    let mut oracle = Author::start(site, "oracle.log")?;
    let answer = oracle.answer("project_open", &json!({ "path": path(site)? }))?;
    oracle.finish()?;
    if answer["isError"] != true {
        return Err(format!("project_open n'a pas refusé : {answer}").into());
    }
    let refusal = &answer["structuredContent"];
    ["code", "message"]
        .into_iter()
        .map(|field| Ok(string(&refusal[field])?.to_owned()))
        .collect()
}

pub fn path(site: &Site) -> Result<String, &'static str> {
    let project = site.project();
    project
        .to_str()
        .map(str::to_owned)
        .ok_or("chemin hors UTF-8")
}

/// Chaque page de `tool`, la suivante nommée par le curseur de la
/// précédente.
fn every_page(oracle: &mut Author, tool: &str) -> Result<Vec<Value>, Box<dyn StdError>> {
    let mut pages = Vec::new();
    let mut arguments = json!({ "limit": 100 });
    loop {
        let page = oracle.call(tool, &arguments)?;
        let next = page["next_cursor"].clone();
        pages.push(page);
        if next.is_null() {
            return Ok(pages);
        }
        arguments["cursor"] = next;
    }
}

/// La [`Drawing`] des pages de la timeline, les médias nommés par celles
/// du catalogue : celles qu'une session à elle lit ([`read`]), ou une
/// session de l'agent sur le serveur partagé (`shared.rs`).
pub fn drawing(timeline: &[Value], media: &[Value]) -> Result<Drawing, Box<dyn StdError>> {
    let names = names(media);
    let tracks = timeline
        .first()
        .map(|page| entries(page, "tracks"))
        .unwrap_or_default();
    let mut table = Table::new(&stacked(&tracks))?;
    let mut markers = Vec::new();
    for page in timeline {
        table.blocks(page, &names)?;
        table.fades(page)?;
        for marker in entries(page, "markers") {
            markers.push((string(&marker["label"])?.to_owned(), pixels(&marker["at"])?));
        }
    }
    markers.sort_by(|a, b| a.1.total_cmp(&b.1));
    let lanes = table.lanes.into_iter().map(Lane::sorted).collect();
    Ok(Drawing { lanes, markers })
}

/// Les pistes du résumé dans l'ordre où la fenêtre les montre (SV-442),
/// celui de l'image : les pistes vidéo de la plus haute — la dernière du
/// résumé — à la plus basse, puis les titres de même, puis les sous-titres
/// et le son dans l'ordre du résumé.
fn stacked<'t>(tracks: &[&'t Value]) -> Vec<&'t Value> {
    let of = |kind: &'static str| {
        tracks
            .iter()
            .copied()
            .filter(move |track| track["kind"] == kind)
    };
    of("video")
        .rev()
        .chain(of("text").rev())
        .chain(of("subtitle"))
        .chain(of("audio"))
        .collect()
}

/// Les pistes du résumé, dans l'ordre montré, et le rang de chacune sous son
/// identifiant.
struct Table<'t> {
    lanes: Vec<Lane>,
    at: HashMap<&'t str, usize>,
}

impl<'t> Table<'t> {
    fn new(tracks: &[&'t Value]) -> Result<Self, Box<dyn StdError>> {
        let natures: Vec<&Value> = tracks.iter().map(|track| &track["kind"]).collect();
        let mut table = Self {
            lanes: Vec::new(),
            at: HashMap::new(),
        };
        for (&track, nature) in tracks.iter().zip(ranks(&natures)) {
            table
                .at
                .insert(string(&track["track_id"])?, table.lanes.len());
            table.lanes.push(Lane {
                name: string(&track["name"])?.to_owned(),
                locked: track["locked"].as_bool().ok_or("verrou absent du résumé")?,
                nature,
                blocks: Vec::new(),
                fades: Vec::new(),
            });
        }
        Ok(table)
    }

    /// Les clips et les calques de `page`, chacun sur sa piste.
    fn blocks(
        &mut self,
        page: &Value,
        names: &HashMap<&str, &str>,
    ) -> Result<(), Box<dyn StdError>> {
        for clip in entries(page, "clips") {
            let media = string(&clip["media_id"])?;
            let label = names.get(media).copied().unwrap_or(media).to_owned();
            let block = (label, pixels(&clip["position"])?, pixels(&clip["end"])?);
            self.lane(&clip["track_id"])?.blocks.push(block);
        }
        for layer in entries(page, "layers") {
            let (range, label) = (&layer["range"], string(&layer["content"])?.to_owned());
            let block = (label, pixels(&range["start"])?, pixels(&range["end"])?);
            self.lane(&layer["track_id"])?.blocks.push(block);
        }
        Ok(())
    }

    /// Les fondus de `page`, chacun sur sa piste.
    fn fades(&mut self, page: &Value) -> Result<(), Box<dyn StdError>> {
        for fade in entries(page, "transitions") {
            let (cut, half) = (pixels(&fade["at"])?, pixels(&fade["duration"])? / 2.0);
            self.lane(&fade["track_id"])?
                .fades
                .push((cut - half, cut + half));
        }
        Ok(())
    }

    /// La piste que `track` nomme.
    fn lane(&mut self, track: &Value) -> Result<&mut Lane, Box<dyn StdError>> {
        let index = self
            .at
            .get(string(track)?)
            .ok_or_else(|| format!("piste {track} hors résumé"))?;
        self.lanes
            .get_mut(*index)
            .ok_or_else(|| "rang de piste perdu".into())
    }
}

/// Le fichier de chaque média des pages du catalogue, sous son
/// identifiant.
pub fn names(media: &[Value]) -> HashMap<&str, &str> {
    media
        .iter()
        .flat_map(|page| entries(page, "media"))
        .filter_map(|medium| Some((medium["id"].as_str()?, medium["file_name"].as_str()?)))
        .collect()
}

/// Les entrées de la liste `field` d'une page ; aucune si elle manque.
pub fn entries<'p>(page: &'p Value, field: &str) -> Vec<&'p Value> {
    page[field]
        .as_array()
        .map(|list| list.iter().collect())
        .unwrap_or_default()
}

pub fn string(value: &Value) -> Result<&str, String> {
    value
        .as_str()
        .ok_or_else(|| format!("chaîne attendue : {value}"))
}

/// L'abscisse d'un temps `"num/den"`, à 40 pixels par seconde.
fn pixels(time: &Value) -> Result<f64, Box<dyn StdError>> {
    let written = string(time)?;
    let (num, den) = written
        .split_once('/')
        .ok_or_else(|| format!("temps {written}"))?;
    Ok(f64::from(num.parse::<i32>()?) * 40.0 / f64::from(den.parse::<u32>()?))
}
