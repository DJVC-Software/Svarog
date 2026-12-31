//! Le plan des sous-titres incrustés (SV-479) : ce que le script ASS dit à
//! libass, en valeurs plutôt qu'en balises — l'apparence, puis chaque
//! instant, ses lignes à leur place et le mot dit seul par-dessus.
//!
//! **Un seul calcul, deux lecteurs.** Le script ASS s'écrit depuis ce plan
//! (`write.rs`), et la fenêtre le dessine pendant la lecture : la coupure,
//! les groupes, la place de chaque ligne et du mot dit, son échelle, ses
//! instants viennent d'ici, jamais d'une seconde mise en page.
//!
//! **Ce que libass compose encore** : le façonnage de chaque ligne et son
//! centrage sur le point donné (`\an2`), le mot dit centré sur le sien
//! (`\an5`). La fenêtre refait ces deux gestes comme lui
//! (`review/src/overlay/caption*`).

use std::ops::Range;

use svarog_timeline::{Entrance, Rgba};

/// Les sous-titres d'une langue, posés dans une image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptionPlan {
    /// La largeur et la hauteur de l'image, celles de `PlayRes`.
    pub frame: (u32, u32),
    /// La famille de la police.
    pub font: String,
    /// Le corps demandé : la hauteur du cadratin, en pixels.
    pub size: u32,
    /// Le `Fontsize` écrit : la hauteur de ligne que libass compose.
    pub ass_size: u32,
    /// L'apparence du texte.
    pub dress: CaptionDress,
    /// L'ombre douce, dessinée à part sous le texte.
    pub shade: Option<CaptionShade>,
    /// Chaque instant, dans l'ordre du script.
    pub beats: Vec<Beat>,
}

/// L'apparence du texte : son encre, son gras, son bord et son ombre
/// franche.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaptionDress {
    /// La couleur des glyphes.
    pub fill: Rgba,
    /// Le gras, que libass prend dans le fichier gras de la famille.
    pub bold: bool,
    /// Le contour ou le fond.
    pub edge: Edge,
    /// L'ombre franche : sa profondeur vers le bas et la droite, en
    /// pixels, et sa couleur.
    pub shadow: Option<(u16, Rgba)>,
}

/// Le bord du texte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    /// Rien autour des glyphes.
    Bare,
    /// Un contour de `width` pixels de part et d'autre du tracé.
    Outline {
        /// L'épaisseur.
        width: u16,
        /// La couleur.
        color: Rgba,
    },
    /// Une boîte autour de chaque ligne, débordant de `padding` pixels
    /// (`BorderStyle: 3`).
    Box {
        /// Le débord.
        padding: u16,
        /// La couleur.
        color: Rgba,
    },
}

/// L'ombre douce : les glyphes et leur contour de `width` pixels, dans sa
/// couleur, décalés et floutés de `blur` (`\blur`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaptionShade {
    /// La couleur.
    pub color: Rgba,
    /// Le décalage, en pixels.
    pub offset: (i16, i16),
    /// Le flou, tel que `\blur` le lit.
    pub blur: u16,
    /// Le contour des glyphes dans l'ombre.
    pub width: u16,
}

/// Ce qui s'affiche sur `[start, end)`, en centièmes de seconde.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Beat {
    /// Le début.
    pub start: u64,
    /// La fin.
    pub end: u64,
    /// Les rangs des répliques qu'il montre.
    pub cues: Range<usize>,
    /// Ses lignes, de haut en bas.
    pub lines: Vec<BeatLine>,
    /// Le mot dit, seul par-dessus ; `None` hors karaoké.
    pub spot: Option<Spot>,
    /// L'entrée qu'il ouvre : le premier mot d'un groupe seulement.
    pub entrance: Option<Entrance>,
    /// Faux si la police n'a pas tous ses glyphes, ou n'est pas mesurée :
    /// libass en prendrait d'une autre, ce que seul son rendu sait faire.
    pub drawable: bool,
    /// Vrai si Svarog a coupé la réplique : libass ne la replie plus.
    pub(super) broken: bool,
}

/// Une ligne : son texte, le milieu de son bas en pixels (`\an2\pos`), et
/// les octets du mot dit, qui y garde sa place sans s'y voir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BeatLine {
    /// Le texte, tel que libass le compose.
    pub text: String,
    /// Le milieu du bas de la ligne.
    pub at: (u32, u32),
    /// Le mot dit, invisible dans la ligne.
    pub hidden: Option<Range<usize>>,
}

/// Le mot dit : son texte, son milieu (`\an5\pos`), son échelle en largeur
/// et en hauteur, d'où elle part et en combien de millisecondes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spot {
    /// Le mot.
    pub text: String,
    /// Son milieu.
    pub at: (u32, u32),
    /// `\fscx` et `\fscy`, en pour cent.
    pub scale: (i32, i32),
    /// L'échelle d'où il part, et la durée qui l'amène à la sienne.
    pub swing: Option<((i32, i32), u32)>,
    /// La couleur d'accent.
    pub accent: Rgba,
}

/// La durée de l'entrée d'un groupe, fondu ou saut, en millisecondes.
pub const ENTRANCE_MS: u32 = 120;
/// L'échelle d'où part un groupe qui entre d'un saut, en pour cent.
pub const POP_FROM: i32 = 70;
