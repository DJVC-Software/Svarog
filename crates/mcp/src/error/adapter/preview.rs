//! Les refus de l'image d'un média : la vignette du cache, l'instant que
//! `preview` demande, et l'image qu'il enregistre (SV-149, SV-448).

/// La vignette que le cache vient de rendre ne se lit pas.
///
/// Ce n'est pas `media_unreadable`, qui dit d'un fichier **source** qu'il
/// est illisible et demande à l'agent d'en changer : ici la source va
/// bien, c'est l'entrée de cache qui a disparu entre sa production et sa
/// lecture, et rappeler l'outil la refait.
pub(crate) const THUMBNAIL_UNREADABLE: &str = "thumbnail_unreadable";

/// Un instant que `preview` demande d'un média hors de sa durée : négatif,
/// ou qui l'atteint (SV-149).
///
/// Ce n'est pas `unsupported`, que la table des médias donne aussi à un
/// média sans image : l'agent changerait de média, quand il lui suffit de
/// changer d'instant. Ce n'est pas `range_outside_timeline` non plus, qui
/// borne la timeline, et dont la durée n'est pas celle du média.
pub(crate) const INSTANT_OUTSIDE_MEDIA: &str = "instant_outside_media";

/// L'image que `preview` enregistre (`output`, SV-448) ne s'écrit pas :
/// un répertoire absent, un disque plein, un fichier en lecture seule.
///
/// Ce n'est pas `unwritable`, celui du projet, ni `output_unwritable`,
/// celui d'une voix rendue : leurs tables les tiennent, et un même code
/// dans deux tables serait deux refus que l'agent lirait pareil.
pub(crate) const IMAGE_UNWRITABLE: &str = "image_unwritable";
