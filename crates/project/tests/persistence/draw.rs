//! La description tirée au sort, en données pures, et la stratégie qui la
//! tire. Rien ici ne connaît le domaine : `assemble.rs` joue la description
//! par les écritures publiques, et une description que le domaine refuse
//! est un fait mesuré, pas un filtre (voir `assemble::assemble`).
//!
//! Ce que chaque axe achète : la base de temps est tirée parmi quatre, dont
//! 48 000 et 90 000 — c'est elle qui porte la fraction non réduite ; ce qui
//! se pose sur une piste se tire en trames, chaque borne de clip et de calque
//! étant sur la trame depuis SV-266 ; les écarts entre clips sont nuls trois
//! fois sur quatre, pour qu'une coupe, seule place d'un fondu, soit
//! fréquente ; les textes sont un jeu fixe, pas des chaînes quelconques dont
//! la minimisation ne rendrait rien, et l'un des cinq porte un anti-slash et
//! un guillemet droit, c'est-à-dire le seul échappement JSON que le
//! **tirage** mette sur le chemin — celui des métadonnées y est à chaque
//! cas, le nom du projet en portant un (`assemble::meta`).
//!
//! **Chaque axe d'ici a son plancher dans `coverage.rs`**, et les chiffres
//! relevés y sont écrits à côté de leur plancher, en un seul endroit :
//! réduire [`BASES`], [`SPEEDS`], [`TEXTS`], les cadences, les résolutions
//! ou les couleurs de marqueur y fait tomber une ligne nommée.

use proptest::prelude::*;

/// Les bases de temps tirées. `1` force la dégénérescence — une seconde
/// par tick, aucune trame tirée n'y tombe — et 48 000 et 90 000 portent
/// non réduite la trame de trois cadences sur quatre.
pub(crate) const BASES: [u32; 4] = [1, 25, 48_000, 90_000];

/// Les vitesses tirées. `24000/1001` est la plus rapide : à 23,976 i/s, une
/// trame de timeline y consomme une seconde de source (voir [`draw`]).
pub(crate) const SPEEDS: [(i64, u32); 5] = [(1, 1), (2, 1), (1, 2), (3, 2), (24_000, 1_001)];

/// Le plus grand écart et la plus longue durée tirés, en trames.
const FRAMES: u32 = 50;

/// Les textes tirés : vide, ASCII, accentué entre guillemets français,
/// anti-slash et guillemet droit à échapper, cyrillique hors latin-1. Seul
/// le quatrième porte un échappement JSON — serde ne touche ni aux
/// guillemets français ni au cyrillique —, et `coverage.rs` le compte.
pub(crate) const TEXTS: [&str; 5] = ["", "Titre", "« é »", "anti\\slash \"guillemet\"", "Наслов"];

/// Le nombre de cadences tirées ; `assemble::RATES` en porte exactement
/// autant, vérifié à la compilation. Un rang que le modulo ramènerait à zéro
/// rétrécirait l'axe sans rien rendre rouge.
pub(crate) const RATES: usize = 4;

/// Le nombre de résolutions tirées ; `assemble::RESOLUTIONS` de même.
pub(crate) const RESOLUTIONS: usize = 3;

/// Le nombre de couleurs de marqueur tirées ; `dress::COLORS` de même, et
/// c'est toute l'énumération du domaine.
pub(crate) const COLORS: usize = 8;

/// Un clip : sa source en millièmes de la durée du média, son écart avec le
/// clip précédent, sa vitesse et son état.
#[derive(Debug, Clone)]
pub(crate) struct ClipDraw {
    /// Rang du média, modulo ce que la description en porte.
    pub(crate) media: usize,
    /// Début de la source, en millièmes de la durée du média.
    pub(crate) start_permille: u32,
    /// Longueur, en millièmes des trames que la source fournit encore.
    pub(crate) len_permille: u32,
    /// Rang dans [`SPEEDS`].
    pub(crate) speed: usize,
    /// Écart, en trames, avec la fin du clip précédent ; `0` : une coupe.
    pub(crate) gap: u32,
    /// Ce que le rendu sort.
    pub(crate) enabled: bool,
}

/// Un calque texte : son écart avec le précédent, sa longueur, son texte.
#[derive(Debug, Clone)]
pub(crate) struct LayerDraw {
    /// Écart, en trames, avec la fin du calque précédent.
    pub(crate) gap: u32,
    /// Longueur, en trames.
    pub(crate) len: u32,
    /// Rang dans [`TEXTS`].
    pub(crate) text: usize,
}

/// Une piste. Le type interdit un calque ailleurs que sur une piste texte :
/// aucun filtre n'a à l'écarter.
#[derive(Debug, Clone)]
pub(crate) enum TrackDraw {
    /// Une piste qui porte des clips ; `fades[i]` vise la frontière entre
    /// le clip `i` et le clip `i + 1`, en huitièmes de la plus courte des
    /// deux durées timeline.
    Media {
        /// Rang du type de piste.
        kind: usize,
        /// Rang dans [`TEXTS`].
        name: usize,
        /// Piste muette.
        muted: bool,
        /// Piste verrouillée.
        locked: bool,
        /// Son volume, en centièmes.
        volume: u16,
        /// Les clips, posés bout à bout par pavage cumulatif.
        clips: Vec<ClipDraw>,
        /// Les fondus proposés aux coupes : les huitièmes, et le rang du
        /// genre. Le genre est **tiré**, pas dérivé du rang de la coupe :
        /// dérivé, le troisième genre demandait une quatrième coupe, et
        /// `coverage.rs` n'en relevait que 46 cas sur 1 000 contre 143 une
        /// fois tiré — deux tirages différents, la graine n'étant pas
        /// consommée pareil, mais l'ordre de grandeur est là.
        fades: Vec<Option<(u32, usize)>>,
    },
    /// Une piste texte : un calque n'est tirable que là.
    Text {
        /// Rang dans [`TEXTS`].
        name: usize,
        /// Les calques, posés bout à bout par pavage cumulatif.
        layers: Vec<LayerDraw>,
    },
}

/// Un marqueur : son instant, son libellé, sa couleur, sa note.
#[derive(Debug, Clone)]
pub(crate) struct MarkerDraw {
    /// Instant, en ticks de la base de la timeline.
    pub(crate) at: u32,
    /// Rang dans [`TEXTS`].
    pub(crate) label: usize,
    /// Rang de la couleur, tiré : une couleur dérivée du rang du marqueur
    /// n'en atteindrait que trois, et jamais celles de la fin de l'énumération.
    pub(crate) color: usize,
    /// Rang dans [`TEXTS`] ; `None` : aucune note, ce que le fichier écrit
    /// `null` et que `known.rs` épingle.
    pub(crate) note: Option<usize>,
}

/// Une région : son intervalle, son libellé, son genre.
#[derive(Debug, Clone)]
pub(crate) struct RegionDraw {
    /// Début, en ticks de la base de la timeline.
    pub(crate) start: u32,
    /// Longueur, en ticks ; jamais nulle.
    pub(crate) len: u32,
    /// Rang dans [`TEXTS`].
    pub(crate) label: usize,
    /// Rang du genre de région.
    pub(crate) kind: usize,
}

/// Tout ce qu'un cas décrit, avant que le domaine n'en fasse un projet.
#[derive(Debug, Clone)]
pub(crate) struct Draw {
    /// Base de temps de la timeline, tirée dans [`BASES`].
    pub(crate) base: u32,
    /// Rang de la cadence de la timeline (`assemble::RATES`) : sans ce
    /// tirage, `Shape.timeline` comparait `25/1` à `25/1` dans chaque cas.
    pub(crate) rate: usize,
    /// Rang de la résolution de la timeline (`assemble::RESOLUTIONS`), pour
    /// la même raison.
    pub(crate) resolution: usize,
    /// Les durées des médias, en ticks, d'une à quatre secondes ; au moins un.
    pub(crate) media: Vec<u32>,
    /// Les pistes, au moins une.
    pub(crate) tracks: Vec<TrackDraw>,
    /// Les marqueurs.
    pub(crate) markers: Vec<MarkerDraw>,
    /// Les régions.
    pub(crate) regions: Vec<RegionDraw>,
    /// Les groupes de liens : taille visée et rang de départ, résolus sur
    /// l'état bâti par `dress::link_groups`.
    pub(crate) links: Vec<(usize, usize)>,
}

/// Un écart entre deux clips, en trames : trois fois sur quatre nul, pour
/// qu'une coupe — la seule place d'un fondu — soit fréquente. Ce que cela
/// achète est relevé et borné par `coverage.rs`, ligne « au moins un fondu ».
fn gap() -> impl Strategy<Value = u32> {
    prop_oneof![
        3 => Just(0u32),
        1 => 1u32..=FRAMES,
    ]
}

fn clip() -> impl Strategy<Value = ClipDraw> {
    (
        0usize..3,
        0u32..=1_000,
        1u32..=1_000,
        0usize..SPEEDS.len(),
        gap(),
        any::<bool>(),
    )
        .prop_map(
            |(media, start_permille, len_permille, speed, gap, enabled)| ClipDraw {
                media,
                start_permille,
                len_permille,
                speed,
                gap,
                enabled,
            },
        )
}

fn layer() -> impl Strategy<Value = LayerDraw> {
    (gap(), 1u32..=FRAMES, 0usize..TEXTS.len()).prop_map(|(gap, len, text)| LayerDraw {
        gap,
        len,
        text,
    })
}

/// Trois pistes à clips pour une piste texte : les clips sont l'essentiel du
/// fichier, mais un calque doit rester fréquent — `coverage.rs` le relève et
/// le borne, ligne « au moins un calque texte ».
fn track() -> impl Strategy<Value = TrackDraw> {
    let media = (
        0usize..3,
        0usize..TEXTS.len(),
        any::<bool>(),
        any::<bool>(),
        0u16..=400,
        prop::collection::vec(clip(), 0..=4),
        prop::collection::vec(
            prop_oneof![1 => Just(None), 1 => (1u32..=8, 0usize..3).prop_map(Some)],
            0..=4,
        ),
    )
        .prop_map(
            |(kind, name, muted, locked, volume, clips, fades)| TrackDraw::Media {
                kind,
                name,
                muted,
                locked,
                volume,
                clips,
                fades,
            },
        );
    let text = (0usize..TEXTS.len(), prop::collection::vec(layer(), 0..=3))
        .prop_map(|(name, layers)| TrackDraw::Text { name, layers });
    prop_oneof![3 => media, 1 => text]
}

fn marker(base: u32) -> impl Strategy<Value = MarkerDraw> {
    (
        0u32..=(8 * base).max(1),
        0usize..TEXTS.len(),
        0usize..COLORS,
        prop::option::of(0usize..TEXTS.len()),
    )
        .prop_map(|(at, label, color, note)| MarkerDraw {
            at,
            label,
            color,
            note,
        })
}

fn region(base: u32) -> impl Strategy<Value = RegionDraw> {
    (
        0u32..=(8 * base).max(1),
        1u32..=(4 * base).max(1),
        0usize..TEXTS.len(),
        0usize..3,
    )
        .prop_map(|(start, len, label, kind)| RegionDraw {
            start,
            len,
            label,
            kind,
        })
}

/// La description complète. La base est tirée d'abord : médias et
/// annotations sont en ticks de cette base, le reste en trames. Un média
/// dure une seconde au moins, pour que la source d'un clip y trouve une
/// trame à toute vitesse tirée.
pub(crate) fn draw() -> impl Strategy<Value = Draw> {
    (0usize..BASES.len()).prop_flat_map(move |rank| {
        let base = BASES[rank];
        (
            Just(base),
            0usize..RATES,
            0usize..RESOLUTIONS,
            prop::collection::vec(base..=4 * base, 1..=3),
            prop::collection::vec(track(), 1..=4),
            prop::collection::vec(marker(base), 0..=3),
            prop::collection::vec(region(base), 0..=2),
            prop::collection::vec((2usize..=4, 0usize..16), 0..=2),
        )
            .prop_map(
                |(base, rate, resolution, media, tracks, markers, regions, links)| Draw {
                    base,
                    rate,
                    resolution,
                    media,
                    tracks,
                    markers,
                    regions,
                    links,
                },
            )
    })
}
