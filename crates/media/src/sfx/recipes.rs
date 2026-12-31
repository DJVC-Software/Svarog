//! Les recettes des bruitages, une fonction par nom, rangées par famille :
//! les souffles (`air.rs`), les coups (`hits.rs`), les jouets (`toys.rs`),
//! les matières (`texture.rs`).
//!
//! **Une variante est un réglage, pas un tirage.** Chaque recette reçoit
//! une [`Take`] : sa place parmi les variantes, de 0 à 1, qui règle durée,
//! hauteur et couleur, et un bruit semé par le nom et le rang. Rien ne
//! vient de l'horloge ni du système : la même variante rend les mêmes
//! échantillons, d'une génération à l'autre.

use super::dsp::Noise;
use super::finish;

mod air;
mod hits;
mod texture;
mod toys;

/// Combien de variantes chaque recette écrit.
pub(super) const VARIANTS: u32 = 4;

/// Ce qu'une recette reçoit pour une variante.
#[derive(Debug)]
pub(super) struct Take {
    /// La place de la variante, de 0 (la première) à 1 (la dernière).
    pub(super) s: f64,
    /// Le bruit de la variante, semé par le nom et le rang.
    pub(super) noise: Noise,
}

/// Un bruitage : son nom, et ce qui calcule ses échantillons bruts.
#[derive(Debug)]
pub(super) struct Recipe {
    pub(super) name: &'static str,
    make: fn(&mut Take) -> Vec<f64>,
}

impl Recipe {
    /// La variante `rank` (de 1 à [`VARIANTS`]), finie, en 16 bits.
    pub(super) fn render(&self, rank: u32) -> Vec<i16> {
        let place = rank.clamp(1, VARIANTS) - 1;
        let mut take = Take {
            s: f64::from(place) / f64::from(VARIANTS - 1),
            noise: Noise::new(seed(self.name, rank)),
        };
        finish::finished(&(self.make)(&mut take))
    }
}

/// La graine de `name` au rang `rank` : une somme FNV-1a, stable d'une
/// version de Rust à l'autre, contrairement au hachage de la bibliothèque
/// standard.
fn seed(name: &str, rank: u32) -> u64 {
    name.bytes()
        .chain(rank.to_le_bytes())
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        })
}

/// Les quinze bruitages, par ordre alphabétique.
pub(super) const RECIPES: [Recipe; 15] = [
    Recipe {
        name: "boing",
        make: toys::boing,
    },
    Recipe {
        name: "boom",
        make: hits::boom,
    },
    Recipe {
        name: "click",
        make: toys::click,
    },
    Recipe {
        name: "ding",
        make: toys::ding,
    },
    Recipe {
        name: "downlifter",
        make: air::downlifter,
    },
    Recipe {
        name: "glitch",
        make: texture::glitch,
    },
    Recipe {
        name: "impact",
        make: hits::impact,
    },
    Recipe {
        name: "pop",
        make: toys::pop,
    },
    Recipe {
        name: "riser",
        make: air::riser,
    },
    Recipe {
        name: "rumble",
        make: hits::rumble,
    },
    Recipe {
        name: "scratch",
        make: texture::scratch,
    },
    Recipe {
        name: "sizzle",
        make: texture::sizzle,
    },
    Recipe {
        name: "swoosh",
        make: air::swoosh,
    },
    Recipe {
        name: "thud",
        make: hits::thud,
    },
    Recipe {
        name: "whoosh",
        make: air::whoosh,
    },
];
