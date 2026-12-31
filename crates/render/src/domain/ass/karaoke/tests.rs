use std::error::Error as StdError;

use svarog_timeline::{Entrance, GroupSize, Rgba, WordScale};

use super::*;
use crate::domain::srt;

type TestResult = Result<(), Box<dyn StdError>>;

/// Une réplique de cinq mots de 0 à 1 s, chacun de trois lettres : 20
/// centièmes chacun.
const FIVE: &str = "1\n00:00:00,000 --> 00:00:01,000\nUne Deu Tro Qua Cin\n";

/// Un karaoké de `size` mots par groupe, jaune, grossi à 120 %.
fn karaoke(size: i32, entrance: Entrance) -> Result<Karaoke, Box<dyn StdError>> {
    Ok(Karaoke {
        words_per_group: GroupSize::new(size)?,
        accent: Rgba {
            r: 0xff,
            g: 0xd4,
            b: 0x00,
            a: 0xff,
        },
        scale_percent: WordScale::new(120)?,
        entrance,
        uppercase: false,
        word_pop: false,
        max_width_percent: None,
    })
}

static NO_HEIGHTS: Heights = Heights::NONE;

static UNMEASURED: FaceMetrics = FaceMetrics {
    units_per_em: 0,
    line_units: 0,
    weight: 0,
    advances: std::collections::BTreeMap::new(),
};

/// Une image 1080 × 1920, un corps de 40, la marge du bas à 600.
fn wide() -> Room<'static> {
    Room {
        frame: (1080, 1920),
        size: 40,
        margin: 600,
        face: &UNMEASURED,
        heights: &NO_HEIGHTS,
    }
}

/// Les lignes `Dialogue:` que le script écrit de `srt`, l'ombre douce
/// `shade` dessous.
fn shaded(
    srt: &str,
    karaoke: Karaoke,
    room: &Room<'_>,
    shade: Option<&super::super::look::Shade>,
) -> Result<Vec<String>, Box<dyn StdError>> {
    let beats = beats(&srt::cues(srt)?, karaoke, room)?;
    let script: String = beats
        .iter()
        .map(|beat| super::super::write::lines(beat, shade))
        .collect();
    Ok(script.lines().map(str::to_owned).collect())
}

fn lines_in(
    srt: &str,
    karaoke: Karaoke,
    room: &Room<'_>,
) -> Result<Vec<String>, Box<dyn StdError>> {
    shaded(srt, karaoke, room, None)
}

fn lines(srt: &str, karaoke: Karaoke) -> Result<Vec<String>, Box<dyn StdError>> {
    lines_in(srt, karaoke, &wide())
}

#[test]
fn each_spoken_word_gives_its_line_with_a_reserve_and_the_word_alone_above() -> TestResult {
    let lines = lines(FIVE, karaoke(2, Entrance::Cut)?)?;
    // Cinq mots, un groupe par deux ou trois : une ligne et le mot seul.
    assert_eq!(lines.len(), 10);
    assert_eq!(
        lines[2],
        "Dialogue: 0,0:00:00.20,0:00:00.40,Default,,0,0,0,,\
         {\\an2\\pos(540,1320)\\q2}Une {\\alpha&HFF&}Deu{\\r} Tro"
    );
    assert!(
        lines[3].starts_with("Dialogue: 1,0:00:00.20,0:00:00.40,Default,,0,0,0,,{\\an5\\pos("),
        "{}",
        lines[3]
    );
    assert!(lines[3].ends_with("\\fscx103\\fscy120}Deu"), "{}", lines[3]);
    Ok(())
}

#[test]
fn the_words_not_spoken_keep_the_full_size() -> TestResult {
    let lines = lines(FIVE, karaoke(5, Entrance::Cut)?)?;
    assert!(!lines[0].contains("\\fscx"), "{}", lines[0]);
    Ok(())
}

#[test]
fn five_words_by_two_make_groups_of_three_and_two() -> TestResult {
    let lines = lines(FIVE, karaoke(2, Entrance::Cut)?)?;
    assert!(lines[0].ends_with("Deu Tro"), "{}", lines[0]);
    assert!(
        lines[6].ends_with("{\\alpha&HFF&}Qua{\\r} Cin"),
        "{}",
        lines[6]
    );
    Ok(())
}

#[test]
fn the_spoken_word_sits_on_the_middle_of_its_reserve() -> TestResult {
    let lines = lines(FIVE, karaoke(5, Entrance::Cut)?)?;
    // Sans mesure : 24 px par minuscule, 30 par capitale, 13 par espace.
    // L'écart est une espace, mot dit ou non. « Une Deu Tro Qua Cin » fait
    // 5 × 78 + 4 × 13 = 442 px, de 319 à 761 : « Une » est centré à
    // 319 + 39 ; le milieu de la ligne est 20 px au-dessus de son bas.
    assert!(lines[1].contains("{\\an5\\pos(358,1300)"), "{}", lines[1]);
    Ok(())
}

#[test]
fn a_group_wider_than_its_room_breaks_in_two_balanced_lines() -> TestResult {
    let srt = "1\n00:00:00,000 --> 00:00:01,000\nLAVA HATES CONFIDENCE\n";
    let mut big = wide();
    big.size = 120;
    let lines = lines_in(srt, karaoke(3, Entrance::Cut)?, &big)?;
    // Deux lignes et le mot seul, pour chacun des trois mots.
    assert_eq!(lines.len(), 9);
    assert!(lines[0].ends_with("LAVA{\\r} HATES"), "{}", lines[0]);
    assert!(
        lines[1].contains("\\pos(540,1320)\\q2}CONFIDENCE"),
        "{}",
        lines[1]
    );
    assert!(lines[0].contains("\\pos(540,1200)"), "{}", lines[0]);
    Ok(())
}

#[test]
fn a_narrower_line_width_breaks_sooner() -> TestResult {
    let srt = "1\n00:00:00,000 --> 00:00:01,000\nUne Deu Tro\n";
    let mut narrow = karaoke(3, Entrance::Cut)?;
    narrow.max_width_percent = Some(svarog_timeline::LineWidth::new(30)?);
    let mut big = wide();
    big.size = 80;
    let lines = lines_in(srt, narrow, &big)?;
    // 30 % de 1080 : une ligne par mot, et le mot seul par-dessus.
    assert_eq!(lines.len(), 12, "{lines:#?}");
    Ok(())
}

#[test]
fn a_highlight_lasts_until_the_next_word_of_its_group() -> TestResult {
    let srt = "1\n00:00:00,000 --> 00:00:00,300\nAh\n\n2\n00:00:00,400 --> 00:00:00,800\nOh\n";
    let lines = lines(srt, karaoke(2, Entrance::Cut)?)?;
    assert!(lines[0].contains("0:00:00.00,0:00:00.40"), "{}", lines[0]);
    Ok(())
}

#[test]
fn a_fade_opens_the_first_word_of_a_group_only() -> TestResult {
    let lines = lines(FIVE, karaoke(5, Entrance::Fade)?)?;
    let faded: Vec<bool> = lines
        .iter()
        .map(|line| line.contains("\\fad(120,0)"))
        .collect();
    assert_eq!(faded[..4], [true, true, false, false]);
    Ok(())
}

#[test]
fn a_pop_grows_the_group_and_the_spoken_word_to_their_scale() -> TestResult {
    let lines = lines(FIVE, karaoke(5, Entrance::Pop)?)?;
    insta::assert_snapshot!("karaoke_pop", lines.join("\n"));
    assert!(!lines[2].contains("\\t("), "{}", lines[2]);
    Ok(())
}

/// Six mots d'une réplique chacun, comme une transcription au mot : une
/// phrase de deux, puis une de quatre.
const SAID: &str = "1\n00:00:00,000 --> 00:00:00,200\nOn,\n\n\
                    2\n00:00:00,200 --> 00:00:00,400\nva.\n\n\
                    3\n00:00:00,400 --> 00:00:00,600\nTout\n\n\
                    4\n00:00:00,600 --> 00:00:00,800\nen\n\n\
                    5\n00:00:00,800 --> 00:00:01,000\nun\n\n\
                    6\n00:00:01,000 --> 00:00:01,200\ngeste\n";

#[test]
fn the_last_word_of_a_group_lingers_without_biting_the_next() -> TestResult {
    let lines = lines(SAID, karaoke(3, Entrance::Cut)?)?;
    // « va. » finit à 0,40, et « Tout » commence là : rien n'est ajouté.
    assert!(lines[2].contains("0:00:00.20,0:00:00.40"), "{}", lines[2]);
    // « geste », le dernier, reste 0,35 s de plus.
    assert!(lines[10].contains("0:00:01.00,0:00:01.55"), "{}", lines[10]);
    Ok(())
}

#[test]
fn capitals_write_the_words_without_punctuation() -> TestResult {
    let mut karaoke = karaoke(3, Entrance::Cut)?;
    karaoke.uppercase = true;
    let lines = lines(SAID, karaoke)?;
    assert!(lines[0].ends_with("ON{\\r} VA"), "{}", lines[0]);
    Ok(())
}

#[test]
fn a_word_pop_starts_the_spoken_word_bigger_and_settles_it() -> TestResult {
    let mut karaoke = karaoke(3, Entrance::Cut)?;
    karaoke.word_pop = true;
    let lines = lines(SAID, karaoke)?;
    // En hauteur, 120 % partie de 115 % d'elle : 138. En largeur, au plus
    // un cinquième d'espace : 13 × 20 / 78 px, 3 %, sans saut.
    assert!(
        lines[1].ends_with("\\fscx103\\fscy138\\t(0,90,\\fscx103\\fscy120)}On,"),
        "{}",
        lines[1]
    );
    Ok(())
}

#[test]
fn a_soft_shadow_doubles_every_line_shifted_blurred_and_without_accent() -> TestResult {
    let shade = super::super::look::Shade {
        fields: String::new(),
        offset: (3, 4),
        blur: 5,
    };
    let lines = shaded(FIVE, karaoke(5, Entrance::Cut)?, &wide(), Some(&shade))?;
    assert_eq!(lines.len(), 4 * 5);
    assert!(
        lines[0].starts_with(
            "Dialogue: 0,0:00:00.00,0:00:00.20,Shade,,0,0,0,,{\\an2\\pos(543,1324)\\q2\\blur5}"
        ),
        "{}",
        lines[0]
    );
    assert!(lines[0].contains("Une{\\r\\blur5}"), "{}", lines[0]);
    assert!(!lines[1].contains("\\1c"), "{}", lines[1]);
    assert!(
        lines[2].starts_with(
            "Dialogue: 1,0:00:00.00,0:00:00.20,Default,,0,0,0,,{\\an2\\pos(540,1320)\\q2}"
        ),
        "{}",
        lines[2]
    );
    assert!(lines[3].starts_with("Dialogue: 2,"), "{}", lines[3]);
    Ok(())
}

#[test]
fn the_spoken_word_widens_by_a_fifth_of_a_space_at_most() -> TestResult {
    let lines = lines(FIVE, karaoke(5, Entrance::Cut)?)?;
    // 78 px de large, 13 px d'espace : 13 × 20 / 78 = 3 %, 2 px en tout,
    // quand sa hauteur gagne ses 20 %.
    assert!(lines[1].ends_with("\\fscx103\\fscy120}Une"), "{}", lines[1]);
    Ok(())
}
