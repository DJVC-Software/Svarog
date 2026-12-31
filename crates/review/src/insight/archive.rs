//! L'histoire des posts (SV-435) : chaque relève y ajoute, pour chaque
//! post, un point (instant, compteurs), et la fiche la plus récente du
//! post remplace l'ancienne. Gardée dans le cache de Diffusion (SV-416),
//! elle survit aux relèves qui ne voient plus un post assez ancien.
//!
//! **Bornée** : un post s'oublie 90 jours après sa publication. Ses
//! points sont au plus un par heure pendant ses deux premiers jours, où
//! ses vues bougent vite, puis au plus un par jour : la vitesse à +1 h,
//! +24 h et +7 j reste lisible, et un post suivi trois mois ne garde
//! qu'environ cent trente points.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use std::collections::BTreeMap;

use super::labels::{Labels, Tags};
use super::link::Link;
use super::project::Video;
use super::watch::Watch;
use crate::buffer::{Post, Survey};

const HOUR: i64 = 3_600;
const DAY: i64 = 24 * HOUR;
/// Ce qu'un post se garde, après sa publication.
pub(crate) const KEPT: i64 = 90 * DAY;
/// L'âge en deçà duquel un post garde un point par heure.
const YOUNG: i64 = 2 * DAY;

/// Les compteurs d'un post à un instant ; noms courts, le fichier en
/// porte des milliers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Point {
    #[serde(rename = "t")]
    pub at: i64,
    #[serde(rename = "v")]
    pub views: f64,
    /// Réactions, commentaires, partages et enregistrements ensemble.
    #[serde(rename = "e", default)]
    pub engaged: f64,
}

/// Un post et son histoire.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Entry {
    pub key: String,
    pub post: Post,
    #[serde(default)]
    pub points: Vec<Point>,
}

/// Les vues d'un post à +1 h, +24 h et +7 j de sa publication, quand une
/// relève les a vues assez tôt : entre l'âge visé et une fois et demie
/// cet âge.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Velocity {
    pub hour: Option<f64>,
    pub day: Option<f64>,
    pub week: Option<f64>,
}

/// Les posts connus, leur histoire, les liens vers leurs projets, et
/// leurs étiquettes (SV-438).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Archive {
    #[serde(default)]
    pub entries: Vec<Entry>,
    #[serde(default)]
    pub links: Vec<Link>,
    #[serde(default)]
    pub labels: Labels,
    /// Les statistiques détaillées importées des exports des réseaux
    /// (SV-440), par clé de post.
    #[serde(default)]
    pub watch: BTreeMap<String, Watch>,
    /// Les courbes de rétention seconde par seconde importées (SV-464),
    /// par clé de post : la part restée à chaque seconde, depuis 0.
    #[serde(default)]
    pub curves: BTreeMap<String, Vec<f64>>,
    /// Compte les changements des liens et des étiquettes : le fichier se
    /// réécrit quand il bouge.
    #[serde(skip)]
    pub revision: u64,
}

impl Archive {
    /// Ajoute ce que `survey` a vu ; rien de ce qui est plus vieux que
    /// son dernier point ne s'ajoute, une relève relue ne compte qu'une
    /// fois.
    pub(crate) fn record(&mut self, survey: &Survey) {
        let mut index: HashMap<String, usize> = self
            .entries
            .iter()
            .enumerate()
            .map(|(rank, entry)| (entry.key.clone(), rank))
            .collect();
        for post in &survey.posts {
            let key = post.sheet.key(&post.account, post.at);
            let rank = *index.entry(key.clone()).or_insert_with(|| {
                self.entries.push(Entry {
                    key,
                    post: post.clone(),
                    points: Vec::new(),
                });
                self.entries.len() - 1
            });
            if let Some(entry) = self.entries.get_mut(rank) {
                entry.post = post.clone();
                entry.observe(survey.at);
            }
        }
        let horizon = survey.at - KEPT;
        self.entries.retain(|entry| entry.post.at >= horizon);
        self.entries
            .sort_by_key(|entry| std::cmp::Reverse(entry.post.at));
        let entries = &self.entries;
        self.watch
            .retain(|key, _| entries.iter().any(|entry| &entry.key == key));
        self.curves
            .retain(|key, _| entries.iter().any(|entry| &entry.key == key));
    }

    /// Ajoute à chaque post de `matched` ce que son export dit de lui.
    pub(crate) fn watched(&mut self, matched: Vec<(String, Watch)>) {
        for (key, watch) in matched {
            self.watch.entry(key).or_default().merge(watch);
        }
        self.revision += 1;
    }

    /// Garde la courbe de rétention `curve` du post de clé `key`, à la
    /// place de celle qu'il avait.
    pub(crate) fn curved(&mut self, key: &str, curve: Vec<f64>) {
        self.curves.insert(key.to_owned(), curve);
        self.revision += 1;
    }

    /// Ajoute `links`, chacun remplaçant celui du même post.
    pub(crate) fn link(&mut self, links: Vec<Link>) {
        for link in links {
            self.links.retain(|kept| kept.post != link.post);
            self.links.push(link);
        }
        self.revision += 1;
    }

    /// La vidéo du post de clé `key`, s'il a été publié depuis Svarog et
    /// que son projet a été lu.
    pub(crate) fn video_of(&self, key: &str) -> Option<&Video> {
        let link = self.links.iter().find(|link| link.post == key)?;
        link.video.as_ref()
    }

    /// Change les étiquettes par `change`.
    pub(crate) fn relabel(&mut self, change: impl FnOnce(&mut Labels)) {
        change(&mut self.labels);
        self.revision += 1;
    }

    /// Remplace les étiquettes de l'agent des posts de `tags`.
    pub(crate) fn label_by_agent(&mut self, tags: BTreeMap<String, Tags>) {
        self.relabel(|labels| labels.agent.extend(tags));
    }
}

impl Entry {
    /// Ajoute le point de l'instant `at`, sauf s'il suit le dernier de
    /// moins d'une heure, ou d'un jour pour un post de plus de deux
    /// jours : le premier point de chaque pas reste, c'est lui qui dit la
    /// vitesse. Les compteurs du moment sont, eux, toujours dans le post.
    fn observe(&mut self, at: i64) {
        let harvest = &self.post.harvest;
        let point = Point {
            at,
            views: harvest.views,
            engaged: harvest.reactions + harvest.comments + harvest.shares + harvest.saves,
        };
        if at > self.post.at + KEPT {
            return;
        }
        let step = if at - self.post.at < YOUNG { HOUR } else { DAY };
        if self.points.last().is_none_or(|last| at - last.at >= step) {
            self.points.push(point);
        }
    }

    /// Ses vues à +1 h, +24 h et +7 j.
    pub(crate) fn velocity(&self) -> Velocity {
        let at = |age: i64| {
            let (from, to) = (self.post.at + age, self.post.at + age * 3 / 2);
            self.points
                .iter()
                .find(|point| (from..=to).contains(&point.at))
                .map(|point| point.views)
        };
        Velocity {
            hour: at(HOUR),
            day: at(DAY),
            week: at(7 * DAY),
        }
    }
}
