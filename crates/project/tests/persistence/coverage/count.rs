//! Ce qu'un cas atteint : le compteur de `coverage.rs` et les motifs qu'il
//! cherche dans le texte canonique.
//!
//! **Chaque compteur échoue fermé.** Un `!text.contains("\"markers\": []")`
//! dirait « présent » d'une clé renommée, imbriquée ailleurs, ou d'une
//! collection vide qui cesserait de s'écrire `[]` — et le plancher passerait
//! à vide sur mille cas. La comparaison des deux comptes, elle, lit 0 dès que
//! la clé n'y est plus. Le risque n'est pas théorique : `Markers` et
//! `Regions` se sérialisent par `try_from`/`into` (`crates/timeline/src/`
//! `marker.rs`, `region.rs`), c'est-à-dire précisément la représentation
//! qu'une évolution touche. Dans la seule épreuve dont le métier est de voir
//! une dégradation, l'asymétrie serait le défaut.
//!
//! **Deux compteurs par axe de réglage.** Un seul dirait « varié » d'un
//! générateur figé sur une valeur qui n'est pas celle par défaut : figé sur
//! `29,97`, un compteur « cadence ≠ 25/1 » lirait 1 000. Deux valeurs
//! nommées, chacune sous son plancher, ne se tiennent que si l'axe est
//! réellement tiré.

use svarog_timeline::FrameRate;

use crate::assemble::Built;

/// `TEXTS[3]` tel que serde l'échappe : l'anti-slash de la chaîne en fait
/// deux dans le fichier, et le guillemet droit y prend le sien. Le motif est
/// écrit en entier : réduit dans `draw.rs`, il ne se trouve plus et le
/// plancher tombe. Les guillemets français et le cyrillique, eux,
/// n'achètent aucun échappement — serde ne touche pas au non-ASCII.
const ESCAPED_TEXT: &str = "anti\\\\slash \\\"guillemet\\\"";

/// Les cinq teintes qu'une couleur dérivée du rang du marqueur n'atteignait
/// pas : `MarkerColor` en porte huit, et le tirage doit les voir toutes.
const LATE_COLORS: [&str; 5] = ["Orange", "Yellow", "Cyan", "Purple", "White"];

/// Le nom de projet d'`assemble::meta`, tel que serde l'échappe. Il est écrit
/// ici à la main, et c'est voulu : le jour où ce nom perd son anti-slash ou son
/// guillemet, le motif ne se trouve plus et le plancher tombe — au lieu que
/// « l'échappement des métadonnées est sur le chemin de chaque cas » redevienne
/// faux en silence, comme il l'était.
const ESCAPED_NAME: &str = "Projet « é » \\\\ \\\"cas\\\"";

/// Ce que les 1 000 tirages ont atteint.
#[derive(Debug, Default)]
pub(crate) struct Tally {
    /// Cas portant au moins un fondu.
    pub(crate) transition: u32,
    /// Cas portant au moins un marqueur.
    pub(crate) marker: u32,
    /// Cas portant au moins une région.
    pub(crate) region: u32,
    /// Cas portant au moins un groupe de liens.
    pub(crate) link: u32,
    /// Cas dont au moins deux pistes portent des clips.
    pub(crate) two_tracks: u32,
    /// Cas portant au moins un calque texte.
    pub(crate) layer: u32,
    /// Cas dont le texte porte au moins une fraction non réduite.
    pub(crate) unreduced: u32,
    /// Cas portant au moins une vitesse différente de `1/1`.
    pub(crate) speed: u32,
    /// Cas portant la vitesse `24000/1001`, la plus rapide.
    pub(crate) ntsc_speed: u32,
    /// Cas portant un texte à échapper.
    pub(crate) escaped: u32,
    /// Cas dont le nom de projet porte son échappement : tous, par
    /// construction.
    pub(crate) meta_escaped: u32,
    /// Cas à la base de temps `1`, celle qui force la dégénérescence.
    pub(crate) base_one: u32,
    /// Cas portant un fondu du troisième genre.
    pub(crate) dip_to_white: u32,
    /// Cas portant une région du troisième genre.
    pub(crate) chapter: u32,
    /// Cas portant un marqueur d'une des cinq teintes tardives.
    pub(crate) late_color: u32,
    /// Cas à la cadence `25/1`.
    pub(crate) rate_pal: u32,
    /// Cas à la cadence `30000/1001`.
    pub(crate) rate_ntsc: u32,
    /// Cas en 1920 × 1080.
    pub(crate) res_hd: u32,
    /// Cas en 1280 × 720.
    pub(crate) res_wide: u32,
    /// Cas dont aucune piste ne porte de clip.
    pub(crate) no_clip: u32,
    /// Cas dont `Timeline::validate` rapporte quelque chose.
    pub(crate) violations: u32,
    /// Cas dont le texte n'est pas un point fixe.
    pub(crate) broken: u32,
}

/// Ce que le cas atteint, lu sur son texte canonique — là où le lecteur du
/// fichier le verrait — et, pour ce que le texte ne dit pas d'une ligne, sur
/// l'état bâti.
pub(crate) fn count(tally: &mut Tally, built: &Built, text: &str) {
    let non_empty =
        |key: &str, empty: &str| u32::from(text.matches(key).count() > text.matches(empty).count());
    let seen = |needle: &str| u32::from(text.contains(needle));
    tally.transition += non_empty("\"transitions\": {", "\"transitions\": {}");
    tally.layer += non_empty("\"layers\": [", "\"layers\": []");
    tally.speed += non_empty("\"speed\": \"", "\"speed\": \"1/1\"");
    tally.marker += non_empty("\"markers\": [", "\"markers\": []");
    tally.region += non_empty("\"regions\": [", "\"regions\": []");
    tally.link += non_empty("\"links\": [", "\"links\": []");
    tally.ntsc_speed += seen("\"speed\": \"24000/1001\"");
    tally.escaped += seen(ESCAPED_TEXT);
    tally.meta_escaped += seen(ESCAPED_NAME);
    tally.dip_to_white += seen("\"kind\": \"DipToWhite\"");
    tally.chapter += seen("\"kind\": \"Chapter\"");
    tally.late_color += u32::from(
        LATE_COLORS
            .iter()
            .any(|color| text.contains(&format!("\"color\": \"{color}\""))),
    );
    tally.two_tracks += u32::from(built.tracks_with_clips >= 2);
    tally.no_clip += u32::from(built.tracks_with_clips == 0);
    tally.unreduced += u32::from(text.lines().any(unreduced_in));
    settings(tally, built);
}

/// Les trois axes des réglages de la timeline, lus sur l'état : le couple de
/// la résolution s'écrit sur trois lignes en JSON indenté, et un motif qui
/// dépend de l'indentation cesserait de dire quoi que ce soit le jour où
/// elle change.
fn settings(tally: &mut Tally, built: &Built) {
    let settings = built.project.timeline.settings();
    tally.base_one += u32::from(settings.time_base().get() == 1);
    tally.rate_pal += u32::from(settings.frame_rate() == FrameRate::FPS_25);
    tally.rate_ntsc += u32::from(settings.frame_rate() == FrameRate::FPS_29_97);
    tally.res_hd += u32::from(settings.resolution() == (1_920, 1_080));
    tally.res_wide += u32::from(settings.resolution() == (1_280, 720));
}

/// Une fraction `num/den` écrite avec `num != 0` et `pgcd(num, den) != 1` :
/// ce que seul un `rescale` stocké sans arithmétique ensuite produit.
///
/// Le zéro est exclu, et ce n'est pas un détail : `pgcd(0, den)` vaut `den`,
/// donc `"0/48000"` — la graphie que `known.rs` épingle lui-même — comptait
/// comme non réduite. Or un zéro est produit dès que l'écart est nul, trois
/// fois sur quatre : le plancher pouvait rester tenu par des zéros seuls
/// pendant que l'axe qui mord, `96000/48000`, disparaissait.
fn unreduced_in(line: &str) -> bool {
    line.split('"').any(|token| match token.split_once('/') {
        Some((num, den)) => match (num.parse::<i64>(), den.parse::<i64>()) {
            (Ok(num), Ok(den)) if den > 0 && num != 0 => gcd(num.abs(), den) != 1,
            _ => false,
        },
        None => false,
    })
}

fn gcd(mut a: i64, mut b: i64) -> i64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}
