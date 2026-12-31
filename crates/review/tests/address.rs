//! La fenêtre tutoie partout (SV-466, SV-483) : aucune chaîne littérale
//! du code des écrans ne dit « vous », « votre », « vos », ni un
//! impératif en « -ez ».
//!
//! L'épreuve lit les sources de `crates/review` et de `cmd/svarog-review`
//! et n'en garde que les chaînes : les commentaires, la documentation et
//! les identifiants n'y entrent pas, ni les fichiers d'épreuves (un dossier
//! `tests`, un `tests.rs`, un module `tests` en fin de fichier), dont les
//! textes ne s'affichent pas. Ce qui reste est ce que la fenêtre peut
//! montrer : libellés, bulles, messages d'erreur.

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

/// Les mots du vouvoiement, en minuscules.
const FORMAL: [&str; 5] = ["vous", "votre", "vos", "vôtre", "vôtres"];

/// Les mots en « -ez » qui ne sont pas des impératifs.
const NOT_IMPERATIVE: [&str; 2] = ["assez", "chez"];

/// Les tournures figées qui contiennent un mot refusé sans vouvoyer.
const FIXED: [&str; 1] = ["rendez-vous"];

/// Les chaînes qui ne s'affichent jamais : (fin du chemin, mot, raison).
const ALLOWED: [(&str, &str, &str); 1] = [(
    "insight/traits.rs",
    "votre",
    "mot vide que l'analyse retire des titres des posts, jamais montré",
)];

#[test]
fn the_window_never_addresses_the_user_formally() -> TestResult {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let roots = [
        crate_dir.join("src"),
        crate_dir.join("../../cmd/svarog-review/src"),
    ];
    let mut said = Vec::new();
    let mut read = 0;
    for root in &roots {
        for file in sources(root)? {
            let source = fs::read_to_string(&file)?;
            read += 1;
            said.extend(offences(&file, screen_part(&source)));
        }
    }
    assert!(
        read > 100,
        "{read} fichiers lus : les sources n'ont pas été trouvées"
    );
    assert!(
        said.is_empty(),
        "vouvoiement dans la fenêtre :\n{}",
        said.join("\n")
    );
    Ok(())
}

#[test]
fn the_former_formal_sentences_are_caught() {
    let source = r##"
        ui.label("Ajoutez une clé d'API Buffer pour relier vos comptes.");
        let hint = r#"ou déposez-le sur la fenêtre"#;
        let said = "Une clé lisible de \
                    vous seul.";
    "##;
    let words: Vec<String> = literals(source)
        .into_iter()
        .flat_map(|(_, text)| refused(&text))
        .collect();
    assert_eq!(words, ["ajoutez", "vos", "déposez", "vous"]);
}

#[test]
fn comments_char_quotes_and_common_words_are_not_read() {
    let source = r#"
        // Ajoutez un commentaire : vous ne le verrez pas.
        /* Un bloc /* imbriqué, vous */ toujours fermé */
        let quote = '"'; let tick: &'static str = "Glisse ici, assez près, chez toi";
        let escaped = '\''; let raw = r#type;
        let late = "un rendez-vous";
    "#;
    let words: Vec<String> = literals(source)
        .into_iter()
        .flat_map(|(_, text)| refused(&text))
        .collect();
    assert!(words.is_empty(), "lus à tort : {words:?}");
}

/// Les fichiers `.rs` sous `root`, sauf les épreuves.
fn sources(root: &Path) -> Result<Vec<PathBuf>, Box<dyn StdError>> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir)? {
            let path = entry?.path();
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default();
            if name == "tests" || name == "tests.rs" {
                continue;
            }
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                found.push(path);
            }
        }
    }
    Ok(found)
}

/// Le source sans son module d'épreuves final, `#[cfg(test)] mod … {`.
fn screen_part(source: &str) -> &str {
    let mark = "#[cfg(test)]\n";
    source
        .match_indices(mark)
        .find(|(at, _)| {
            source[at + mark.len()..]
                .lines()
                .next()
                .is_some_and(|line| line.contains("mod ") && line.trim_end().ends_with('{'))
        })
        .map_or(source, |(at, _)| &source[..at])
}

/// Un message par mot refusé de `source`, avec son fichier et sa ligne.
fn offences(file: &Path, source: &str) -> Vec<String> {
    let shown = file.to_string_lossy().replace('\\', "/");
    let mut said = Vec::new();
    for (line, text) in literals(source) {
        for word in refused(&text) {
            let allowed = ALLOWED
                .iter()
                .any(|(end, allowed, _)| shown.ends_with(end) && *allowed == word);
            if !allowed {
                said.push(format!("{shown}:{line} : « {word} » dans « {text} »"));
            }
        }
    }
    said
}

/// Les mots de `text` qui vouvoient, en minuscules.
fn refused(text: &str) -> Vec<String> {
    let mut lowered = text.to_lowercase();
    for fixed in FIXED {
        lowered = lowered.replace(fixed, " ");
    }
    lowered
        .split(|c: char| !c.is_alphabetic())
        .filter(|word| formal(word))
        .map(str::to_owned)
        .collect()
}

/// Vrai pour un mot du vouvoiement ou un impératif en « -ez ».
fn formal(word: &str) -> bool {
    FORMAL.contains(&word)
        || (word.ends_with("ez") && word.chars().count() > 3 && !NOT_IMPERATIVE.contains(&word))
}

/// Les chaînes littérales de `source`, chacune avec sa ligne de départ ;
/// une continuation `\` et chaque échappement y valent une espace.
fn literals(source: &str) -> Vec<(usize, String)> {
    let bytes = source.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let next = bytes.get(at + 1).copied();
        at = match bytes[at] {
            b'/' if next == Some(b'/') => line_end(bytes, at),
            b'/' if next == Some(b'*') => block_end(bytes, at),
            b'\'' => char_end(bytes, at),
            b'"' => quoted(bytes, at, &mut found),
            b'r' if raw_start(bytes, at).is_some() => raw(bytes, at, &mut found),
            _ => at + 1,
        };
    }
    found
}

fn line_of(bytes: &[u8], at: usize) -> usize {
    bytes[..at].split(|byte| *byte == b'\n').count()
}

fn line_end(bytes: &[u8], at: usize) -> usize {
    bytes[at..]
        .iter()
        .position(|byte| *byte == b'\n')
        .map_or(bytes.len(), |end| at + end)
}

/// La fin d'un commentaire `/* … */`, imbrications comprises.
fn block_end(bytes: &[u8], mut at: usize) -> usize {
    let mut depth = 0;
    while at + 1 < bytes.len() {
        match (bytes[at], bytes[at + 1]) {
            (b'/', b'*') => depth += 1,
            (b'*', b'/') => depth -= 1,
            _ => {
                at += 1;
                continue;
            }
        }
        at += 2;
        if depth == 0 {
            return at;
        }
    }
    bytes.len()
}

/// Après un caractère littéral (`'"'`, `'\''`), ou juste après l'apostrophe
/// d'une durée de vie.
fn char_end(bytes: &[u8], at: usize) -> usize {
    if bytes.get(at + 1) == Some(&b'\\') {
        let close = bytes[at + 3..].iter().position(|byte| *byte == b'\'');
        return close.map_or(bytes.len(), |close| at + 3 + close + 1);
    }
    let width = bytes.get(at + 1).map_or(1, |lead| utf8_width(*lead));
    if bytes.get(at + 1 + width) == Some(&b'\'') {
        at + width + 2
    } else {
        at + 1
    }
}

fn utf8_width(lead: u8) -> usize {
    match lead {
        0xF0.. => 4,
        0xE0.. => 3,
        0xC0.. => 2,
        _ => 1,
    }
}

/// Une chaîne `"…"` ; rend la position après le guillemet fermant.
fn quoted(bytes: &[u8], at: usize, found: &mut Vec<(usize, String)>) -> usize {
    let mut text = Vec::new();
    let mut cursor = at + 1;
    while cursor < bytes.len() && bytes[cursor] != b'"' {
        if bytes[cursor] == b'\\' {
            text.push(b' ');
            cursor += 2;
        } else {
            text.push(bytes[cursor]);
            cursor += 1;
        }
    }
    found.push((
        line_of(bytes, at),
        String::from_utf8_lossy(&text).into_owned(),
    ));
    cursor + 1
}

/// Le nombre de `#` d'une chaîne brute `r#"…"#` qui commence en `at`.
fn raw_start(bytes: &[u8], at: usize) -> Option<usize> {
    let before = at.checked_sub(1).map(|before| bytes[before]);
    let prefixed = before == Some(b'b') && at.checked_sub(2).is_none_or(|b| !ident(bytes[b]));
    if !(before.is_none_or(|byte| !ident(byte)) || prefixed) {
        return None;
    }
    let hashes = bytes[at + 1..]
        .iter()
        .take_while(|byte| **byte == b'#')
        .count();
    (bytes.get(at + 1 + hashes) == Some(&b'"')).then_some(hashes)
}

/// Une chaîne brute ; rend la position après sa fin.
fn raw(bytes: &[u8], at: usize, found: &mut Vec<(usize, String)>) -> usize {
    let hashes = raw_start(bytes, at).unwrap_or_default();
    let start = at + hashes + 2;
    let mut close = vec![b'"'];
    close.extend(std::iter::repeat_n(b'#', hashes));
    let end = bytes[start..]
        .windows(close.len())
        .position(|window| window == close.as_slice())
        .map_or(bytes.len(), |end| start + end);
    found.push((
        line_of(bytes, at),
        String::from_utf8_lossy(&bytes[start..end]).into_owned(),
    ));
    (end + close.len()).min(bytes.len())
}

fn ident(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}
