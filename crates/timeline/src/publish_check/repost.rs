//! L'originalité : la même vidéo déjà publiée telle quelle ailleurs.
//!
//! **Ce que Diffusion sait, pas plus** : les posts publiés depuis Svarog,
//! le projet d'où chacun vient et l'identité de son fichier
//! ([`Published`]). Un média du montage qui *est* un fichier déjà publié
//! se reconnaît à cette identité : la vidéo repart telle quelle. Un post
//! venu du projet ouvert dit que ce montage a déjà servi ; Svarog ne
//! compare pas les images, il ne sait pas ce qui a changé depuis. Les
//! posts publiés hors de Svarog ne sont pas connus : le conseil le dit.

use crate::error::Error;
use crate::timecode::Timecode;
use crate::timeline::Timeline;

use super::origin::{place, used};
use super::{Brief, Published, Tip, Topic, Verdict, tip};

/// La vidéo n'est pas un post déjà publié, d'après ce que Diffusion en
/// sait.
///
/// # Errors
///
/// [`Error::Overflow`] si une borne de clip sort de l'étendue des
/// instants.
pub(super) fn originality(timeline: &Timeline, brief: &Brief<'_>) -> Result<Tip, Error> {
    let Some(published) = brief.published.filter(|posts| !posts.is_empty()) else {
        let note = if brief.published.is_none() {
            "Diffusion n'a encore rien dit des posts publiés : l'originalité n'est pas vérifiée"
        } else {
            "Aucun post publié depuis Svarog n'est connu : l'originalité n'est pas vérifiée"
        };
        let verdict = Verdict::Unknown;
        return Ok(tip(
            Topic::Originality,
            verdict,
            note.to_owned(),
            Timecode::ZERO,
        ));
    };
    if let Some(found) = reused(timeline, brief, published)? {
        return Ok(found);
    }
    let (verdict, note) = match published.iter().find(|post| post.same_project) {
        Some(post) => (
            Verdict::Review,
            format!(
                "Ce projet a déjà donné le post {} du {} : publié tel quel ailleurs, il compte \
                 comme une reprise ; change au moins l'ouverture ou la légende (Svarog ne \
                 compare pas les images)",
                post.network, post.day
            ),
        ),
        None => (
            Verdict::Good,
            format!(
                "Ni ce projet ni ses médias ne sont l'un des {} posts publiés depuis Svarog ; \
                 ceux publiés hors de Svarog ne sont pas connus",
                published.len()
            ),
        ),
    };
    Ok(tip(Topic::Originality, verdict, note, Timecode::ZERO))
}

/// Le conseil d'un média du montage qui est le fichier d'un post déjà
/// publié, s'il y en a un.
fn reused(
    timeline: &Timeline,
    brief: &Brief<'_>,
    published: &[Published],
) -> Result<Option<Tip>, Error> {
    let used = used(timeline);
    let found = brief
        .sources
        .iter()
        .filter(|source| used.contains(&source.media))
        .find_map(|source| {
            let print = source.print.as_deref()?;
            let post = published
                .iter()
                .find(|post| post.print.as_deref() == Some(print))?;
            Some((source, post))
        });
    let Some((source, post)) = found else {
        return Ok(None);
    };
    let note = format!(
        "« {} » est le fichier du post {} du {}, tel quel : une reprise non transformée se fait \
         déclasser ; transforme-la (ouverture, texte, montage)",
        source.name, post.network, post.day
    );
    let mut found = tip(Topic::Originality, Verdict::Review, note, Timecode::ZERO);
    place(timeline, &mut found, |_, clip| clip.media == source.media)?;
    Ok(Some(found))
}
