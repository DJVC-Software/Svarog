//! Les paramètres de `timeline_inspect` : `snake_case`,
//! `deny_unknown_fields`, une description par champ (ADR 0007).
//!
//! Ce que le schéma ne sait pas exprimer est déclaré `string` et jugé ici :
//! la forme d'un identifiant (`invalid_id`), celle d'un temps
//! (`invalid_time`, dans `tools/time.rs`), et la borne d'une page
//! (`invalid_limit`). Le curseur, lui, ne se juge qu'une fois la suite
//! connue : seule elle dit s'il en vient.
//!
//! Le ticket écrit `{ track, range, cursor, limit }` ; l'ADR 0007 nomme
//! `<famille>_id` tout paramètre qui désigne une entité, et c'est lui qui
//! tranche — l'agent recopie le `track_id` d'un résumé dans le `track_id`
//! d'un appel, sans le traduire.

use rmcp::schemars;
use serde::Deserialize;
use svarog_timeline::{MixThresholds, Timeline};

use crate::error::ToolError;
use crate::tools::tracks::{TRACK, TrackRef};

use super::checks::{Aim, AvoidParams, Guard, NetworkParams, SlotParams, ThresholdsParams};
use super::entries::Filter;

mod page;
mod range;
mod refusal;

use self::page::{LEAST, MOST, limit};
pub(in crate::tools) use self::range::RangeParams;
use self::refusal::{exclusive, only};

/// Paramètres de `timeline_inspect`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct InspectParams {
    /// Piste à lire, forme décimale de son identifiant : `"12"`. Toutes par
    /// défaut ; une piste nommée, la réponse ne porte qu'elle, et les
    /// marqueurs, qui n'appartiennent à aucune piste, en sortent.
    #[serde(default)]
    track_id: Option<String>,
    /// Piste à lire, par son nom exact (`"Voix"`), à la place de
    /// `track_id`.
    #[serde(default)]
    track: Option<String>,
    /// Intervalle à lire ; toute la timeline par défaut.
    #[serde(default)]
    range: Option<RangeParams>,
    /// Curseur de la page suivante, recopié tel quel du `next_cursor` de la
    /// page précédente ; absent pour la première page.
    #[serde(default)]
    cursor: Option<String>,
    /// Nombre d'éléments par page, de 1 à 100 ; 50 par défaut.
    // Les bornes sont publiées parce que `schemars` écrirait sinon le seul
    // `minimum: 0` du type entier, et l'agent lirait un zéro admis que
    // l'outil refuse. Ce sont les constantes que l'outil applique, non deux
    // littéraux qui leur ressemblent. Ce n'est qu'une annotation : `rmcp`
    // ne valide pas le schéma, et le refus reste celui de l'outil,
    // `invalid_limit`. La phrase ci-dessus, elle, ne se génère pas : un
    // test relit ses trois nombres du schéma publié et les éprouve sur
    // l'outil (`tests::contract`).
    #[schemars(range(min = LEAST, max = MOST))]
    #[serde(default)]
    limit: Option<u32>,
    /// Vrai : la réponse est la liste des chapitres `YouTube` des marqueurs
    /// nommés, à la place de la page — `chapters` (instant et titre),
    /// `text` à coller dans la description, une ligne `MM:SS Titre` par
    /// chapitre à partir de `00:00`, et `warnings`, `too_few_chapters`
    /// sous trois chapitres et `short_chapter` sous dix secondes, sans
    /// refus. Faux par défaut. Seul : aucun autre paramètre ne
    /// l'accompagne.
    #[serde(default)]
    chapters: bool,
    /// Vrai : la réponse est le contrôle du mix (SV-450), à la place de la
    /// page — `alerts`, chacune `{ code, start, end, track_ids?,
    /// clip_ids?, … }` par début, les temps en secondes ; `count`, leur
    /// nombre ; `integrated_lufs` et `true_peak_dbtp` du son rendu.
    /// Codes : `voice_overlap`, `dialogue_gap`, `music_not_ducked`
    /// (`drop_db`), `effect_off_marker` (`offset`, début du clip moins
    /// marqueur), `loudness` (`lufs`), `true_peak` (`dbtp`). Rend le son
    /// du montage s'il ne l'est pas, comme `preview` op `play`, puis le
    /// mesure (`ebur128`). Faux par défaut ; seul, avec `thresholds`.
    #[serde(default)]
    checks: bool,
    /// Les seuils du contrôle, avec `checks` seulement.
    #[serde(default)]
    thresholds: Option<ThresholdsParams>,
    /// Le réseau visé, avec `checks` seulement (SV-439) : la réponse porte
    /// en plus `network` et `advice`, les conseils avant de publier, chacun
    /// `{ code, verdict, source, note, at, clip_ids?, layer_ids? }` —
    /// `verdict` `ok`, `review` ou `unknown`, `source` `consensus` (sources
    /// de 2026, pas une règle officielle). Codes : `opening`, `silent_text`,
    /// `keyword`, `duration`, `loop` (facultatif), `safe_zone`, `watermark`
    /// (nom et métadonnées des médias, pas l'image), `originality` (posts
    /// publiés depuis Svarog que Diffusion liste : projet ou fichier
    /// repris tel quel ; `unknown` sans liste), `ai_label` (voix, pistes
    /// `synthetic`, médias marqués).
    /// Et `forecast` (SV-463), la prévision du brouillon d'après les posts
    /// que Diffusion a analysés sur ce réseau : `{ median, interval: [bas,
    /// haut], posts, explained, levers }`, la performance relative (×1 :
    /// l'ordinaire du compte) qu'un post comme ce montage fait 8 fois sur
    /// 10, et `explained` la part des écarts que le modèle prédit ; chaque
    /// levier `{ factor, from, to, effect, interval, word, at?, track_ids?,
    /// clip_ids?, slot? }`, `factor` parmi `duration`, `cuts`, `subtitles`,
    /// `music`, `hook`, `opening_text`, `opening_voice`, `opening_cut`
    /// (`at` 0 : l'ouverture), `slot` (le créneau vers lequel aller,
    /// `{ day, hour }`), `word` `probable` ou `solide`, l'intervalle à 80 %.
    /// Sinon `{ silent, posts? }`, `silent` parmi `no_network`,
    /// `no_analysis`, `too_few_posts` (moins de 30 posts terminés),
    /// `no_model`, `empty_timeline`. Ce qui va avec, jamais ce qui fera.
    #[serde(default)]
    network: Option<NetworkParams>,
    /// Le mot-clé du sujet, avec `network` : cherché dans les titres et
    /// sous-titres des 3 premières secondes et dans `caption`.
    #[serde(default)]
    keyword: Option<String>,
    /// La légende du post, avec `network` : sa première ligne et les
    /// textes des 3 premières secondes désignent l'accroche du `forecast`.
    #[serde(default)]
    caption: Option<String>,
    /// Le créneau prévu, avec `network` (SV-480) : `{ day: "tuesday",
    /// hour: 19 }`, heure de Paris. Le `forecast` le prend au lieu de la
    /// moyenne des posts, et le levier `slot` part de lui.
    #[serde(default)]
    slot: Option<SlotParams>,
    /// Les zones qu'aucun texte ne doit couvrir, avec `checks` seulement
    /// (SV-478) : le sujet d'un plan, en pour cent de l'image, `{ x, y, w,
    /// h, clip_id? }`, `clip_id` le plan pendant lequel elle compte ; ou
    /// un sujet qui bouge, `{ track_file, media_id? }` (SV-486), son cadre
    /// image par image. Un titre posé dessus donne l'alerte
    /// `text_over_subject` (`layer_id`), des sous-titres incrustés
    /// `subtitles_over_subject` ; avec `network`, `safe_zone` l'évite aussi.
    #[serde(default)]
    avoid: Option<Vec<AvoidParams>>,
    /// Vrai : pose les places conseillées de `safe_zone`, avec `network`
    /// ou `avoid` (SV-477, SV-486). Sous un `track_file`, chaque réplique
    /// incrustée prend une hauteur pour toute sa durée, la plus proche de
    /// la sienne hors du sujet, écrite sous `style.positions` ; `warnings`
    /// nomme celles qu'aucune place des zones sûres ne dégage. Chaque titre va à son `suggested`, une écriture
    /// que `timeline_history` défait ; les sous-titres incrustés gardent
    /// leur style, la marge changée. La réponse dit `fixed`, le nombre de
    /// textes déplacés. Faux par défaut.
    #[serde(default)]
    fix: bool,
}

/// Ce qu'un appel lit : une page, les chapitres, ou le contrôle du mix.
pub(super) enum Mode {
    /// Une page de la timeline.
    Page,
    /// Les chapitres `YouTube` (SV-448).
    Chapters,
    /// Le contrôle du mix, sous ces seuils (SV-450) — ceux qui manquent
    /// tirés du master (SV-475) —, les conseils pour un réseau visé
    /// (SV-439) et les zones à éviter (SV-478).
    Checks(Option<ThresholdsParams>, Option<Aim>, Guard),
}

/// Ce qu'un appel demande, une fois jugé.
pub(super) struct Query {
    /// La piste et l'intervalle à lire.
    pub(super) filter: Filter,
    /// La page demandée, absente pour la première.
    pub(super) cursor: Option<String>,
    /// Le nombre d'éléments de la page.
    pub(super) limit: usize,
    /// La piste nommée par son nom, que l'état seul résout.
    pub(super) named: Option<String>,
}

impl InspectParams {
    /// Ce que l'appel lit (SV-448, SV-450).
    ///
    /// # Errors
    ///
    /// `exclusive_params` si `chapters` et `checks` vont ensemble, si un
    /// paramètre de la page accompagne l'un d'eux — chacun lit toute la
    /// timeline —, ou si `thresholds` vient sans `checks` ;
    /// `invalid_time` si un seuil de durée est mal écrit.
    pub(super) fn mode(&self) -> Result<Mode, ToolError> {
        self.aimed()?;
        let whole = match (self.chapters, self.checks) {
            (true, true) => return Err(exclusive("chapters", "checks")),
            (true, false) => "chapters",
            (false, true) => "checks",
            (false, false) if self.thresholds.is_some() => {
                return Err(only("thresholds", "checks"));
            }
            (false, false) if self.network.is_some() => return Err(only("network", "checks")),
            (false, false) if self.avoid.is_some() => return Err(only("avoid", "checks")),
            (false, false) => return Ok(Mode::Page),
        };
        self.whole(whole)?;
        if self.chapters {
            return Ok(Mode::Chapters);
        }
        // Jugés ici, avant le projet ; posés sur le master du projet par
        // le contrôle (`checks.rs`).
        if let Some(thresholds) = &self.thresholds {
            thresholds.thresholds(MixThresholds::default())?;
        }
        let slot = self.slot.map(SlotParams::slot).transpose()?;
        let aim = self.network.map(|network| Aim {
            network: network.network(),
            keyword: self.keyword.clone(),
            caption: self.caption.clone(),
            slot,
        });
        let zones = self.avoid.iter().flatten().map(AvoidParams::zone);
        let guard = Guard {
            zones: zones.collect::<Result<_, _>>()?,
            fix: self.fix,
        };
        Ok(Mode::Checks(self.thresholds.clone(), aim, guard))
    }

    /// Aucun paramètre de la page avec `whole`, qui lit toute la
    /// timeline, ni de ceux du contrôle avec les chapitres.
    fn whole(&self, whole: &str) -> Result<(), ToolError> {
        let paged = [
            ("track_id", self.track_id.is_some()),
            ("track", self.track.is_some()),
            ("range", self.range.is_some()),
            ("cursor", self.cursor.is_some()),
            ("limit", self.limit.is_some()),
            ("thresholds", self.chapters && self.thresholds.is_some()),
            ("network", self.chapters && self.network.is_some()),
            ("avoid", self.chapters && self.avoid.is_some()),
        ];
        match paged.iter().find(|(_, written)| *written) {
            Some((parameter, _)) => Err(exclusive(whole, parameter)),
            None => Ok(()),
        }
    }

    /// `keyword`, `caption`, `slot` et `fix` ne vont qu'avec `network`.
    fn aimed(&self) -> Result<(), ToolError> {
        if self.network.is_some() {
            return Ok(());
        }
        let written = [
            ("keyword", self.keyword.is_some()),
            ("caption", self.caption.is_some()),
            ("slot", self.slot.is_some()),
            ("fix", self.fix && self.avoid.is_none()),
        ];
        match written.iter().find(|(_, value)| *value) {
            Some((parameter, _)) => Err(only(parameter, "network")),
            None => Ok(()),
        }
    }

    /// Les paramètres jugés par les règles du domaine et de l'ADR 0007.
    ///
    /// # Errors
    ///
    /// `invalid_id` si `track_id` n'est pas la forme décimale d'un `u64` ;
    /// `exclusive_params` avec `track_id` et `track` ensemble ;
    /// `invalid_time` si une borne de `range` n'est écrite dans aucune des
    /// deux formes admises ; `empty_range` ou `overflow` si le domaine
    /// refuse l'intervalle ; `invalid_limit` hors des bornes publiées.
    pub(super) fn query(self) -> Result<Query, ToolError> {
        // Une piste est facultative ici : sans `track_id` ni `track`, tout
        // se lit, et `missing_track` ne s'applique pas.
        let (track, named) = match (self.track_id, self.track) {
            (None, None) => (None, None),
            (id, name) => match TrackRef::read(id.as_deref(), name, TRACK)? {
                TrackRef::Id(id) => (Some(id), None),
                TrackRef::Name(name) => (None, Some(name)),
            },
        };
        let range = self.range.map(RangeParams::range).transpose()?;
        Ok(Query {
            filter: Filter { track, range },
            cursor: self.cursor,
            limit: limit(self.limit)?,
            named,
        })
    }
}

impl Query {
    /// La piste nommée par son nom, trouvée sur `timeline` (SV-430).
    ///
    /// # Errors
    ///
    /// `unknown_track_name` et `ambiguous_track_name` du domaine.
    pub(super) fn resolve(&mut self, timeline: &Timeline) -> Result<(), ToolError> {
        if let Some(name) = &self.named {
            self.filter.track = Some(timeline.track_named(name)?);
        }
        Ok(())
    }
}
