//! Le texte d'un export et ses cellules (SV-440). Un export passe souvent
//! par un tableur avant d'arriver ici : UTF-8 avec ou sans BOM, UTF-16
//! d'un « texte Unicode », Windows-1252 d'un Excel français ; virgule,
//! point-virgule ou tabulation. Les guillemets suivent la RFC 4180 : `""`
//! dans un champ entre guillemets est un guillemet, un saut de ligne y
//! reste dans la cellule.
//!
//! **Pas de crate CSV** : ce qu'il faut tient ici en quelques dizaines de
//! lignes, et deviner le séparateur et l'encodage resterait à écrire.

/// Le texte de `bytes`, quel que soit l'encodage que le tableur a pris.
pub(super) fn decode(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    let units = |big: bool| {
        bytes.as_chunks::<2>().0.iter().skip(1).map(move |pair| {
            if big {
                u16::from_be_bytes(*pair)
            } else {
                u16::from_le_bytes(*pair)
            }
        })
    };
    match bytes {
        [0xFF, 0xFE, ..] => char::decode_utf16(units(false))
            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect(),
        [0xFE, 0xFF, ..] => char::decode_utf16(units(true))
            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect(),
        _ => match std::str::from_utf8(bytes) {
            Ok(text) => text.to_owned(),
            // Pas de l'UTF-8 : un Excel l'a écrit en Windows-1252, dont
            // les lettres accentuées sont celles du Latin-1.
            Err(_) => bytes.iter().map(|&byte| char::from(byte)).collect(),
        },
    }
}

/// Le séparateur de `text` : celui que sa première ligne non vide porte
/// le plus, hors guillemets.
fn separator(text: &str) -> char {
    let line = text.lines().find(|line| !line.trim().is_empty());
    let mut counts = [(',', 0), (';', 0), ('\t', 0)];
    let mut quoted = false;
    for c in line.unwrap_or_default().chars() {
        if c == '"' {
            quoted = !quoted;
        }
        if let Some(count) = counts.iter_mut().find(|(sep, _)| *sep == c && !quoted) {
            count.1 += 1;
        }
    }
    counts
        .iter()
        .max_by_key(|(_, count)| *count)
        .filter(|(_, count)| *count > 0)
        .map_or(',', |(sep, _)| *sep)
}

/// Les lignes de `text`, chacune ses cellules, sans les lignes vides.
pub(super) fn rows(text: &str) -> Vec<Vec<String>> {
    let sep = separator(text);
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, quoted) {
            ('"', true) if chars.peek() == Some(&'"') => {
                cell.push('"');
                chars.next();
            }
            ('"', _) => quoted = !quoted,
            (c, false) if c == sep => row.push(std::mem::take(&mut cell)),
            ('\r', false) => {}
            ('\n', false) => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            (c, _) => cell.push(c),
        }
    }
    row.push(cell);
    rows.push(row);
    rows.retain(|row| row.iter().any(|cell| !cell.trim().is_empty()));
    rows
}
