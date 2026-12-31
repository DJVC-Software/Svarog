//! Ce que le moteur veut d'un aperçu : **la** trame d'un instant de la
//! timeline, telle que le rendu final la produira. C'est ce qui permettra
//! à l'agent de voir (docs/INGENIERIE.md § 2.6) ; `preview_frame`
//! (SV-149) se pose par-dessus.
//!
//! **Un port à part de [`Renderer`](crate::Renderer), et l'argument n'est
//! pas esthétique.** [`Renderer::start`](crate::Renderer::start) porte un
//! [`RenderId`](crate::RenderId) que seule la file émet (SV-152), un
//! [`ProgressSink`](crate::ProgressSink), un [`Cancel`](crate::Cancel) et
//! une [`RenderHandle`](crate::RenderHandle) ; une trame n'a aucun des
//! quatre — ni progression, ni fichier de sortie, ni annulation. Et
//! `port.rs` porte déjà cinq fonctions publiques, la limite de
//! docs/INGENIERIE.md § 3.2 : le découpage par responsabilité est donné —
//! « lancer, suivre, annuler, attendre » d'un côté, « une trame,
//! synchrone, sans nom ni sortie » de l'autre.
//!
//! **La trame demandée est celle du montage, pas celle du média.** Le
//! ticket proposait un chemin rapide — déléguer à
//! [`FrameSource`](svarog_media::FrameSource) quand le segment ne tient
//! qu'un clip sans effet —, et il est **écarté** : mesuré, il rend
//! d'autres pixels pour deux raisons indépendantes. Le cadrage (une
//! source 4:3 dans une timeline 16:9 sort avec ses bandes noires côté
//! rendu, sans elles côté `FrameSource` : 8 294 400 octets contre
//! 6 220 800) et la grille (`compile/single.rs` : 12 désaccords sur 30 à
//! 30 i/s, 23 sur 30 à 12 i/s). Un aperçu qui ne montre pas ce que le
//! rendu produira est un mensonge livré à chaque appel ;
//! `render/tests/preview/divergence.rs` mesure l'écart plutôt que de
//! l'écrire.
//!
//! **Et il est bel et bien plus rapide** — 339 ms contre 563 à `t = 9 s`
//! sur la fixture 1080p du dépôt, dans la session qui a mesuré les deux
//! (les absolus dérivent d'une session à l'autre, l'écart non ;
//! `docs/perf/render.md`) —, parce qu'il cherche l'instant par `-ss`
//! avant le `-i` quand le graphe décode depuis le début du fichier. Cela ne le rachète pas : une réponse
//! fausse rendue vite reste fausse. Ce que la mesure dit, c'est où va le
//! temps, et c'est **SV-288** qui le récupérera pour le bon chemin.
//!
//! **`size` est une largeur en pixels du cadre de la timeline**, jamais
//! un [`FrameSize`](svarog_media::FrameSize) : ses trois classes se
//! calculent sur les dimensions de la **source**
//! (`media/src/ffmpeg_frames/geometry.rs`), et une timeline n'a pas de
//! source. SV-149 le confirme, qui écrit `small` = 480 px de large et
//! `large` = 1280. La mise à l'échelle se pose **après** le graphe et
//! jamais en compilant plus petit : `compile/text.rs` écrit `fontsize` en
//! pixels absolus et la position en relatif — mesuré, le même calque
//! occupe 53 % de la largeur compilé en 960 × 540 et 27 % en 1920 × 1080.

use std::fmt;
use std::num::NonZeroU32;
use std::sync::Arc;

use svarog_media::{Frame, FrameLayout, MediaIndex, PixelFormat};
use svarog_timeline::{Timecode, Timeline};

use crate::domain::{Error, Subtitles};

/// Largeur de la trame rendue, dans le cadre de la timeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameScale {
    /// La résolution du projet, telle quelle.
    Full,
    /// Cette largeur en pixels ; la hauteur suit le cadre du projet.
    Width(NonZeroU32),
}

impl FrameScale {
    /// La disposition RGBA rendue d'un cadre de `resolution`.
    ///
    /// La hauteur vaut `largeur × H / W`, arrondie au plus proche **et
    /// rien de plus**. `media::geometry` arrondit la sienne à l'entier
    /// pair supérieur parce qu'un proxy s'**encode**, en 4:2:0, qui
    /// refuse une dimension impaire ; ce chemin-ci écrit du `rawvideo`
    /// en `rgba` sur un tuyau (`ffmpeg/frame/graph.rs`) et n'a pas cette
    /// contrainte. L'y appliquer quand même déformerait l'aperçu de ce
    /// que le rendu produit — 481 × 272 au lieu de 481 × 271, une image
    /// 0,4 % trop haute —, c'est-à-dire le défaut même que ce ticket
    /// refuse, en plus petit. Les deux règles ayant cessé d'être la
    /// même, il n'y a plus rien à hisser hors de `media`.
    ///
    /// Une largeur au-delà du cadre ne l'agrandit pas : agrandir n'ajoute
    /// aucune information.
    ///
    /// # Errors
    ///
    /// [`Error::FrameTooNarrow`] si la hauteur retombe à zéro — 10 px de
    /// large sur un cadre 1920 × 64. Il n'y a pas d'image à cette
    /// échelle, et en rendre une d'un pixel de haut serait une
    /// déformation de plus.
    pub fn layout(self, resolution: (u32, u32)) -> Result<FrameLayout, Error> {
        let (width, height) = resolution;
        let (width, height) = match self {
            Self::Full => (width, height),
            Self::Width(asked) if asked.get() >= width => (width, height),
            Self::Width(asked) => match scaled(height, asked.get(), width) {
                0 => {
                    return Err(Error::FrameTooNarrow {
                        width: asked.get(),
                        resolution,
                    });
                }
                scaled => (asked.get(), scaled),
            },
        };
        Ok(FrameLayout {
            width,
            height,
            format: PixelFormat::Rgba8,
        })
    }
}

/// `side × target / other`, arrondi au plus proche.
///
/// En `u64` : `u32 × u32` ne tient pas dans `u32`. `other` est non nul —
/// l'appelant ne divise que par une largeur que `target` n'atteint pas.
fn scaled(side: u32, target: u32, other: u32) -> u32 {
    let other = u64::from(other);
    let rounded = (u64::from(side) * u64::from(target) * 2 + other) / (other * 2);
    // `target < other`, donc le résultat est plus petit que `side` et
    // tient dans `u32` ; saturer le dit sans arithmétique qui panique.
    u32::try_from(rounded).unwrap_or(u32::MAX)
}

/// Une trame à rendre : d'où, quand, à quelle largeur.
///
/// Empruntée et non portée en `Arc`, contrairement à
/// [`RenderJob`](crate::RenderJob) : l'appel bloque et ne survit pas à
/// son appelant, là où une tâche de rendu part dans l'adaptateur et
/// l'éditeur continue. Les champs sont publics, comme ceux de
/// [`Launch`](crate::Launch).
#[derive(Debug, Clone, Copy)]
pub struct FrameRequest<'a> {
    /// La timeline dont on veut voir une trame.
    pub timeline: &'a Timeline,
    /// Où sont les fichiers des médias qu'elle nomme.
    pub media: &'a MediaIndex,
    /// L'instant voulu ; il est calé sur la trame qui le contient, et la
    /// trame rendue porte l'instant calé ([`Frame::pts`]).
    pub at: Timecode,
    /// La largeur voulue, dans le cadre de la timeline.
    pub size: FrameScale,
    /// Les sous-titres que le rendu porterait (SV-455) : incrustés sur la
    /// trame comme sur le rendu si leur mode le dit, au cadre du projet
    /// et avant la mise à l'échelle ; rien en mode
    /// [`Sidecar`](crate::SubtitleMode::Sidecar), comme au rendu.
    pub subtitles: Option<&'a Subtitles>,
}

/// D'où la trame a été lue (SV-287).
///
/// Pas une ligne de journal : une interface de montage doit pouvoir dire
/// « ceci est un aperçu proxy », et un outil MCP ne lit pas le journal du
/// moteur. Un aperçu lu du proxy n'est pas la même image que celui de la
/// source — l'écart est borné et mesuré
/// (`render/tests/preview/proxy.rs`), il n'est pas nul —, et le taire
/// serait le mensonge que SV-082 refuse déjà sur le cadrage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Read {
    /// Au moins une entrée du graphe était un proxy de travail.
    Proxy,
    /// Tout a été lu des sources.
    Source,
}

/// Une trame d'aperçu, et le fichier qui a répondu.
#[derive(Debug, Clone)]
pub struct Previewed {
    /// L'image, telle que le rendu entier la produirait de ces fichiers.
    pub frame: Arc<Frame>,
    /// D'où elle vient.
    pub read: Read,
}

/// `proxy` ou `source` : ce que le journal de l'adaptateur écrit, et ce
/// qu'une interface affiche.
impl fmt::Display for Read {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Proxy => "proxy",
            Self::Source => "source",
        })
    }
}

/// Rend une trame de la timeline montée.
///
/// `Send + Sync` : le port se partage en `Arc<dyn FramePreview>` depuis
/// les binaires asynchrones, qui appellent hors de l'exécuteur
/// (`spawn_blocking`) — l'appel bloque le fil.
pub trait FramePreview: Send + Sync {
    /// La trame de `request.timeline` à `request.at`, telle que le rendu
    /// entier la produirait **des fichiers lus**, et lesquels l'ont été.
    ///
    /// Un média dont l'index porte un proxy de travail assez grand pour
    /// la disposition demandée est lu de son proxy (SV-287) : l'aperçu y
    /// gagne le décodage d'une image plus petite, et la trame rendue
    /// diffère de celle de la source d'un écart que
    /// `render/tests/preview/proxy.rs` borne. Un proxy trop petit, absent
    /// ou évincé laisse la source — [`Read`] le dit, et aucun de ces cas
    /// n'est un refus.
    ///
    /// # Errors
    ///
    /// Ce que [`compile()`](crate::compile()) refuse de la timeline, et
    /// notamment
    /// [`Unsupported::TransitionAcrossWindow`](crate::Unsupported::TransitionAcrossWindow)
    /// pour une trame d'un segment qu'un fondu précède (SV-289) ;
    /// [`Error::RangeOutsideTimeline`] hors de `[0, durée)` ;
    /// [`Error::FrameTooNarrow`] si la largeur demandée ne laisse aucune
    /// hauteur au cadre ; [`Error::File`] si le script de filtres ne
    /// s'écrit pas ;
    /// [`Error::Spawn`], [`Error::Follow`] et [`Error::Ffmpeg`] autour du
    /// processus ; [`Error::FrameSize`] si ffmpeg ne rend pas le compte
    /// d'octets de la disposition demandée.
    fn render_frame(&self, request: FrameRequest<'_>) -> Result<Previewed, Error>;
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = Result<(), Error>;

    /// Les dimensions rendues pour `size`, d'un cadre `resolution`.
    fn dimensions(size: FrameScale, resolution: (u32, u32)) -> Result<(u32, u32), Error> {
        let layout = size.layout(resolution)?;
        Ok((layout.width, layout.height))
    }

    fn width(pixels: u32) -> FrameScale {
        FrameScale::Width(NonZeroU32::new(pixels).unwrap_or(NonZeroU32::MIN))
    }

    #[test]
    fn full_keeps_the_project_frame_in_rgba() -> TestResult {
        let layout = FrameScale::Full.layout((1920, 1080))?;
        assert_eq!((layout.width, layout.height), (1920, 1080));
        assert_eq!(layout.format, PixelFormat::Rgba8);
        assert_eq!(layout.byte_len(), 8_294_400);
        Ok(())
    }

    #[test]
    fn a_width_takes_the_height_from_the_project_frame_not_from_a_source() -> TestResult {
        // Les deux tailles que SV-149 publie, sur un cadre 16:9 et sur un
        // cadre 4:3 : c'est le **projet** qui donne le rapport.
        assert_eq!(dimensions(width(480), (1920, 1080))?, (480, 270));
        assert_eq!(dimensions(width(1_280), (1920, 1080))?, (1_280, 720));
        assert_eq!(dimensions(width(480), (1440, 1080))?, (480, 360));
        Ok(())
    }

    #[test]
    fn the_height_is_rounded_to_the_nearest_pixel_and_stays_odd() -> TestResult {
        // 1080 × 481 / 1920 = 270,56 → 271, et non 272 : l'arrondi pair
        // de `media::geometry` sert un proxy encodé, pas un tuyau RGBA.
        assert_eq!(dimensions(width(481), (1920, 1080))?, (481, 271));
        // 1024 × 700 / 1366 = 524,74 → 525.
        assert_eq!(dimensions(width(700), (1366, 1024))?, (700, 525));
        Ok(())
    }

    #[test]
    fn a_width_beyond_the_project_frame_never_enlarges_it() -> TestResult {
        assert_eq!(dimensions(width(1_920), (1920, 1080))?, (1920, 1080));
        assert_eq!(dimensions(width(4_096), (1920, 1080))?, (1920, 1080));
        assert_eq!(dimensions(width(640), (320, 240))?, (320, 240));
        Ok(())
    }

    #[test]
    fn a_width_that_leaves_no_height_is_refused_not_rendered_flat() {
        // 64 × 10 / 1920 = 0,33 → 0. Sans ce refus, l'appel rendait `Ok`
        // sur une disposition 10 × 0 : `byte_len()` nul, capture bornée à
        // zéro octet, et `Frame::new` acceptait le tampon vide.
        let refused = width(10).layout((1920, 64));
        assert_eq!(
            refused.as_ref().err().map(ToString::to_string),
            Some("aperçu de 10 px de large : le cadre 1920 × 64 n'a plus de hauteur".to_owned()),
            "{refused:?}"
        );
        // Un pixel de plus en hauteur de cadre, et la même largeur passe.
        assert_eq!(dimensions(width(10), (1920, 96)).ok(), Some((10, 1)));
    }
}
