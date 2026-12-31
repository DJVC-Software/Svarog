//! Quel fichier l'aperçu donne à lire (SV-287) : le proxy de travail
//! quand il couvre la disposition demandée, la source sinon.
//!
//! # Le choix est ici, et nulle part ailleurs
//!
//! [`compile()`](crate::compile()) reste une fonction pure de la timeline
//! et de ses [`Assets`](crate::Assets) : il ne reçoit ni usage, ni
//! drapeau, ni champ de plus, et son graphe est fixé par instantané. Ce
//! qui change est **le contenu de l'index** qu'on lui présente, pas sa
//! forme — les entrées éligibles y portent leur proxy dans `path`, les
//! autres sont recopiées telles quelles. Le texte du graphe en est
//! identique mot pour mot : le compilateur ne lit aucune dimension de
//! l'index, seulement un chemin.
//!
//! **Et c'est ce qui tient le rendu final à l'écart.** L'index présenté
//! naît ici, dans un module `pub(super)` de `ffmpeg::frame` ;
//! `ffmpeg::prepare`, qui prépare le rendu final, en est un module
//! **frère** et ne peut pas le nommer. Il construit ses `Assets` sur
//! `job.media_index`, l'index vrai, et
//! `ffmpeg/prepare.rs::the_final_render_never_opens_a_proxy` le garde.
//! Il n'y a nulle part de valeur d'usage qu'un site d'appel pourrait
//! passer de travers : il y a un chemin déjà résolu, ou rien.
//!
//! **La visibilité de module ne protège pourtant que `render`.** Les
//! deux ingrédients — `MediaIndex::presented_by` et
//! `MediaEntry::proxy_view` — sont publics, et rien n'empêchait un
//! `crates/mcp` ou un `crates/cli` de proxifier un index puis de le
//! passer à un rendu final, ce que SV-149 fera de l'un des deux. La
//! garde est donc **positive et portée par la donnée** :
//! [`MediaIndex::is_presented`](svarog_media::MediaIndex::is_presented)
//! voyage avec l'index et
//! [`RenderJob::new`](crate::RenderJob::new) le refuse
//! ([`Error::PresentedMediaIndex`](crate::Error::PresentedMediaIndex)).
//!
//! # L'origine se lit sur le graphe
//!
//! [`Read`] dit à l'appelant ce qui a répondu, et une interface de
//! montage en fait un badge. Elle se calcule donc sur **les entrées du
//! graphe compilé** ([`Presented::read_by`]), jamais sur ce que l'index
//! porte : un projet qui mêle une rushe 4K proxifiée et des sources
//! 1080p qui ne le sont pas annoncerait sinon « proxy » pour une trame
//! lue intégralement de ses sources.
//!
//! # Ne pas grandir en silence
//!
//! Un proxy 540p étiré au cadre 1080p d'un projet donne une image floue,
//! et la donner sans le dire est le défaut que le ticket interdit. Le
//! graphe ramène **toute** branche au cadre du projet
//! (`compile/clip.rs::fit`, `scale` + `pad`), puis `previewed()` réduit
//! la trame retenue à la disposition demandée : le facteur total appliqué
//! au proxy vaut `min(W/wₚ, H/hₚ) × lw/W`.
//!
//! Il suffit d'exiger **`hₚ ≥ lh`**, et la démonstration tient en deux
//! lignes. Si la hauteur lie (`W·hₚ ≥ H·wₚ`), le facteur se réduit à
//! `lh/hₚ ≤ 1`. Si c'est la largeur (`W·hₚ < H·wₚ`), alors
//! `wₚ > hₚ·W/H ≥ lh·W/H = lw`, et le facteur `lw/wₚ` est lui aussi
//! sous 1. La règle ne demande donc que la **hauteur** du proxy — la
//! seule des deux qui se redérive à l'exact, `scale=-2:<H>` laissant
//! ffmpeg arrondir la largeur (`media/src/index/proxy_view.rs`).
//!
//! Elle est **suffisante, non nécessaire** : un proxy plus large que le
//! cadre du projet à hauteur égale — une source plus panoramique que le
//! projet — serait admissible et se voit refusé. Il retombe sur la
//! source, ce qui est lent, jamais faux. Aucun nombre deviné ne vaut
//! cela.
//!
//! **La largeur n'est pas seulement inutile, elle est illisible**, et
//! c'est le point : [`ProxyView`] ne porte que `{ path, height }`.
//! Aucune mutation de `covers` ne peut donc « comparer les largeurs
//! nues » — il n'y a pas de largeur à comparer —, et une épreuve qui
//! annoncerait cette mutation-là ne serait gardée par rien. Ce qui se
//! garde est que la hauteur soit celle du **fichier** et non celle de
//! la politique : `a_proxy_shorter_than_the_policy_is_judged_on_its_own_lines`.

use std::borrow::Cow;
use std::path::PathBuf;

use svarog_media::{FrameLayout, MediaIndex, ProxyView};
use svarog_timeline::{MediaId, Timeline};

use crate::graph::{FilterGraph, Input};
use crate::preview::Read;

use super::Wanted;

/// L'index que l'aperçu donne à lire à [`compile()`](crate::compile()),
/// et les proxys qu'on y a mis.
///
/// Les chemins substitués sont gardés parce que **l'origine se lit sur
/// le graphe, jamais sur l'index**. Un projet mêle une rushe 4K — la
/// seule population que la politique par défaut proxifie — et des
/// sources 1080p qui n'ont pas de proxy ; juger sur l'index annoncerait
/// « proxy » pour une trame lue à 100 % d'une source, à l'interface de
/// montage comme à la colonne « origine » de `docs/perf/render.md`.
/// C'est le mensonge à l'appelant que [`Read`] existe pour éviter.
pub(super) struct Presented<'a> {
    /// L'index à compiler : emprunté quand rien n'est substitué.
    index: Cow<'a, MediaIndex>,
    /// Les proxys mis à la place d'une source, dans l'ordre des entrées.
    proxies: Vec<PathBuf>,
}

impl<'a> Presented<'a> {
    /// L'index **nu**, celui du projet : aucune substitution, donc
    /// aucune origine à annoncer que la source.
    ///
    /// C'est ce que relit `frame.rs` quand un proxy n'a pas répondu.
    pub(super) const fn naked(media: &'a MediaIndex) -> Self {
        Self {
            index: Cow::Borrowed(media),
            proxies: Vec::new(),
        }
    }

    /// L'index à compiler.
    pub(super) fn index(&self) -> &MediaIndex {
        &self.index
    }

    /// Un proxy a-t-il été mis à la place d'une source ?
    ///
    /// Une substitution que le graphe n'ouvre pas compte ici : ce que la
    /// question garde est le **repli**, et il n'a de sens que s'il y
    /// avait quelque chose à quoi replier.
    pub(super) fn substituted(&self) -> bool {
        !self.proxies.is_empty()
    }

    /// D'où `graph` a lu : [`Read::Proxy`] si et seulement si l'une de
    /// ses entrées **est** l'un des proxys substitués.
    ///
    /// Sur ce que le graphe ouvre, et non sur ce que l'index porte :
    /// c'est la différence entre le contrat de [`Read::Proxy`] — « au
    /// moins une entrée du graphe » — et une lecture de l'index entier,
    /// qui répondrait « proxy » pour un aperçu intégralement lu des
    /// sources.
    pub(super) fn read_by(&self, graph: &FilterGraph) -> Read {
        let opened = graph.inputs.iter().any(|input| match input {
            Input::File(path) => self.proxies.iter().any(|proxy| proxy == path),
            // Une image fixe n'a jamais de proxy (`svarog_media`).
            // Une suite substituée par son proxy est devenue un fichier
            // (`MediaIndex::presented_by`) : celle qui reste est la source.
            Input::Still(_) | Input::Sequence { .. } | Input::Lavfi(_) => false,
        });
        if opened { Read::Proxy } else { Read::Source }
    }
}

/// L'index que l'aperçu présente à [`compile()`](crate::compile()).
///
/// `max_height` est la hauteur de la [`ProxyPolicy`](svarog_media::ProxyPolicy)
/// du moteur. Une entrée n'est présentée par son proxy que si elle est
/// **jouée par la fenêtre**, que le fichier est là, qu'il a été écrit
/// sous cette politique-là et qu'il couvre la disposition demandée ;
/// chaque média est jugé pour lui-même, un montage pouvant mêler une
/// source proxifiée et une autre qui ne l'est pas.
///
/// **La fenêtre d'abord, et c'est ce qui borne le coût.** `proxy_view`
/// fait un `Path::is_file()` par entrée examinée ; sans ce filtre, un
/// projet de deux cents médias importés paie deux cents `stat()` à
/// chaque trame d'aperçu, pour un budget de 300 ms, alors que la fenêtre
/// n'en ouvre qu'un ou deux.
pub(super) fn presented<'a>(
    on: (&Timeline, &'a MediaIndex),
    wanted: &Wanted,
    max_height: u32,
) -> Presented<'a> {
    let (timeline, media) = on;
    let played = played_by(timeline, wanted);
    let mut proxies = Vec::new();
    let index = media.presented_by(|id, entry| {
        if !played.contains(&id) {
            return None;
        }
        let view = entry.proxy_view(max_height)?;
        if !covers(&view, &wanted.layout) {
            return None;
        }
        proxies.push(view.path.clone());
        Some(view.path)
    });
    Presented {
        index: Cow::Owned(index),
        proxies,
    }
}

/// Les médias que la fenêtre joue.
///
/// **Une sur-approximation, et elle est assumée** : toutes les pistes,
/// tous les clips qui partagent un instant avec la fenêtre, quand le
/// graphe peut n'en ouvrir qu'une partie. En présenter un de trop ne
/// coûte qu'un `stat()`, et ne dit rien de faux — l'origine se lit sur
/// le graphe ([`Presented::read_by`]) et non sur cette liste. En
/// oublier un rendrait l'aperçu lent, jamais faux.
fn played_by(timeline: &Timeline, wanted: &Wanted) -> Vec<MediaId> {
    let mut played: Vec<MediaId> = timeline
        .tracks()
        .iter()
        .flat_map(|track| track.clips_in(wanted.single.window))
        .map(|clip| clip.media)
        .collect();
    played.sort_unstable();
    played.dedup();
    played
}

/// Le proxy couvre-t-il `layout` sans qu'un pixel soit inventé ?
///
/// La règle et sa démonstration sont dans l'en-tête. Une comparaison
/// d'entiers, sans division : `docs/INGENIERIE.md` interdit `f64` hors
/// affichage, et il n'y a pas de rapport à calculer.
fn covers(view: &ProxyView, layout: &FrameLayout) -> bool {
    view.height >= layout.height
}

#[cfg(test)]
mod tests;
