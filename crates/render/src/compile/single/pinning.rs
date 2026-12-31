//! Le refus résiduel de l'aperçu : la fenêtre monte-t-elle une pièce que
//! le graphe ne saura pas épingler (SV-289) ?
//!
//! **Ce que ce module refuse, et rien d'autre.** Une **part** — une pièce
//! et les poignées que les fondus voisins lui ajoutent (`compile/fade.rs`)
//! — dont la durée ne vaut **aucun compte entier de trames**. C'est
//! exactement la condition `pin::frames(part.duration()?) == None` que le
//! ticket prescrit, et **jamais** une condition sur `D` : depuis SV-284,
//! `D` n'est plus ce qui décide de l'épinglage, et une garde sur `D`
//! refuserait des fondus épinglés tout en laissant passer celui-ci.
//!
//! **L'état que cela attrape est le seul qui reste, et c'est SV-286.**
//! Sur une timeline gardée, toute borne de pièce tombe sur la trame
//! (SV-266) et toute borne d'emprise aussi (`transitions/grid.rs`) : la
//! condition est vide, ce module ne refuse rien, et le calcul ne coûte
//! qu'une division exacte par pièce. Sur une timeline relue d'un fichier
//! antérieur à SV-266, une borne de pièce reste hors trame, la part n'a
//! pas de compte, et la branche perd `tpad` et son `trim` de queue
//! (`compile/pin.rs::a_legacy_bound_leaves_its_fade_piece_unpinned`). Le
//! rendu **entier** d'un tel montage rend alors plus de trames qu'il n'en
//! occupe, et « la trame d'index `n` » cesse de désigner la même image
//! des deux côtés : l'aperçu refuse plutôt que de montrer l'une pour
//! l'autre. Quand SV-286 calera ces bornes, la condition deviendra vide
//! partout et ce module partira — **SV-289 est le dernier à le porter**,
//! comme SV-286 l'annonce pour `compile/window.rs`.
//!
//! # Pourquoi `check_range` suffit à nommer la borne fautive
//!
//! Une part sans compte entier a **toujours** une borne de pièce hors
//! trame, et la démonstration se fait sur les trois formes qu'une part
//! peut prendre. Les bornes d'emprise calée sont sur la grille, et le
//! fondu de rang `k` pose sa queue sur la pièce qui **finit** à sa coupe
//! et sa tête sur celle qui y **commence** (`compile/fade.rs`) :
//!
//! - **deux poignées** : `durée = (pe − ps) + (ps − a) + (b − pe) = b − a`,
//!   différence de deux bornes d'emprise — **toujours** sur la grille,
//!   donc jamais refusée ici ;
//! - **tête seule** : `durée = pe − a`, hors grille si et seulement si
//!   `pe` l'est ;
//! - **queue seule** : `durée = b − ps`, hors grille si et seulement si
//!   `ps` l'est ;
//! - **aucune poignée** : `durée = pe − ps`, hors grille seulement si
//!   `ps` ou `pe` l'est.
//!
//! [`check_range`] juge précisément ces deux bornes, le début d'abord, et
//! porte la trame précédente pour que l'appelant ait une borne reprenable.
//! Aucune variante d'erreur neuve n'est donc nécessaire — `domain/error.rs`
//! franchit déjà sa limite de lignes (**SV-290**), et le refus qui manque
//! le moins est celui qu'on n'ajoute pas.
//!
//! **Ce que l'emprunt concède, et qui est écrit dans `domain/error.rs`.**
//! [`Error::RangeOffFrame`] est documentée pour une borne de
//! l'**intervalle à rendre**, et son champ `previous` se dit « une borne
//! que l'appelant peut reprendre telle quelle ». Sur le chemin
//! d'aperçu, l'appelant n'a demandé aucun intervalle : il a demandé un
//! **instant**, et la borne nommée est celle d'une **pièce** interne à
//! la fenêtre, qu'il n'a pas citée et qu'il ne peut pas reprendre. La
//! promesse de `previous` est donc vide ici ; le message reste un
//! constat exact — cette borne-là n'est pas sur la trame — mais il ne
//! propose rien. La variante le déclare depuis, dans sa propre
//! documentation ; lui en donner une à elle est l'affaire de **SV-290**,
//! qui découpe l'énumération.
//!
//! # La lecture est **large**, et c'est une marge délibérée
//!
//! [`checked`] juge **toutes** les parts de la fenêtre, y compris celles
//! qui suivent l'instant demandé. La règle stricte serait plus étroite :
//! l'index est consommé par `select=eq(n,index)` sur la sortie de la
//! fenêtre (`ffmpeg/frame/graph.rs`), donc la trame `n` ne dépend que de
//! ce qui la **précède**, et une part non épinglée postérieure ne peut
//! pas la déplacer. La marge est gardée : [`tests`] demande un instant
//! **avant** la pièce fautive et un **après**, si bien que resserrer la
//! boucle ferait tomber le premier. Elle est assumée parce que l'état
//! qu'elle refuse est un fichier relu sans ses règles, que **SV-286**
//! ferme entièrement : refuser un peu large sur un montage déjà
//! irrégulier coûte moins qu'une seconde règle d'index à tenir.

use svarog_timeline::{FrameRate, Segment, TimeRange, Timecode, TrackId};

use crate::compile::transitions::handles::handles;
use crate::compile::{fade, pin, window};
use crate::domain::{Error, check_range};

use super::chain::Chain;

/// Refuse `window` si elle monte une part sans compte entier de trames,
/// en nommant la borne de pièce qui est hors trame.
///
/// `duration` est celle de la timeline : elle ne sert qu'à
/// [`check_range`], dont le contrôle de bornes ne peut pas parler ici —
/// une pièce est incluse dans la fenêtre, elle-même déjà jugée.
///
/// # Errors
///
/// [`Error::RangeOffFrame`] portant la pièce fautive et sa borne hors
/// trame ; [`Error::TimeOverflow`] si un calcul sur le temps déborde.
pub(in crate::compile) fn checked(
    chain: &Chain,
    montage: (&[Segment], TimeRange),
    rate: FrameRate,
    duration: Timecode,
) -> Result<(), Error> {
    let (segments, window) = montage;
    let pieces = window::pieces(segments, Some(window))?;
    for &video in chain.videos() {
        for part in parts(chain, video, &pieces)? {
            if pin::frames(part.duration()?, rate)?.is_none() {
                check_range(part.range, duration, rate)?;
            }
        }
    }
    Ok(())
}

/// Les pièces de la fenêtre, chacune avec les poignées que les fondus de
/// la piste vidéo `video` lui posent.
///
/// **Rien n'est recalculé** : l'emprise vient de `transitions/grid.rs`,
/// les deux poignées de `transitions/handles.rs`, et la règle de pose est
/// celle de `compile/fade.rs` — le fondu de la coupe `C` pose sa queue
/// sur la pièce qui **finit** en `C` et sa tête sur celle qui y
/// **commence**. La queue demande donc qu'une pièce commence bien en `C`
/// **dans cette fenêtre** : sans elle, `transitions.rs` ne monte pas le
/// fondu, et il n'allonge rien.
fn parts(chain: &Chain, video: TrackId, pieces: &[TimeRange]) -> Result<Vec<fade::Part>, Error> {
    let mut parts = Vec::with_capacity(pieces.len());
    let last = pieces.len().saturating_sub(1);
    for (rank, &range) in pieces.iter().enumerate() {
        let opening = chain.video_reach(video, range.start());
        let closing = (rank < last)
            .then(|| chain.video_reach(video, range.end()))
            .flatten();
        parts.push(fade::Part {
            range,
            head: opening
                .map(|reach| handles(reach, range.start()))
                .transpose()?
                .map(|handles| handles.head),
            tail: closing
                .map(|reach| handles(reach, range.end()))
                .transpose()?
                .map(|handles| handles.tail),
        });
    }
    Ok(parts)
}

#[cfg(test)]
mod tests;
