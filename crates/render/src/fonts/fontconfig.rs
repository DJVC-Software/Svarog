//! Les polices installées, telles que fontconfig les connaît.
//!
//! `fc-list` les énumère, une par ligne, au format demandé :
//!
//! ```text
//! $ fc-list --format '%{family}\t%{style}\t%{file}\n'
//! DejaVu Sans,DejaVu Sans Book   Book        /usr/share/fonts/truetype/dejavu/DejaVuSans.ttf
//! DejaVu Sans                    Bold        /usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf
//! ```
//!
//! Le champ `family` porte tous les noms d'une même police — traductions
//! et style compris —, séparés par des virgules : chacun mène au fichier.
//!
//! **Le style range les fichiers** (SV-423). Une famille déclare un fichier
//! par graisse, dans l'ordre que fontconfig choisit : sans le style, le nom
//! nu menait au premier venu, le gras parfois. Les fichiers d'un style
//! normal passent donc d'abord, et chaque fichier dont un style s'écrit
//! `Bold` donne en plus le nom `<famille> Bold`, que
//! [`FontIndex::resolve_bold`](super::FontIndex::resolve_bold) cherche.
//!
//! Le processus plutôt que la bibliothèque : lier fontconfig demanderait
//! un `unsafe` et une dépendance système, quand la question tient en une
//! énumération, lue une seule fois. Aucun shell, un tableau d'arguments
//! (docs/INGENIERIE.md § 7). Un `fc-list` absent, en échec ou muet — un
//! macOS sans fontconfig, un conteneur sans polices — rend une liste
//! vide, et c'est le compilateur qui refuse le calque par un nom de
//! police introuvable.

use std::path::PathBuf;
use std::process::{Command, Stdio};

/// Ce que `fc-list` écrit par police : ses noms, une tabulation, son
/// fichier. La tabulation ne peut pas apparaître dans un nom de famille,
/// quand l'espace et la virgule le peuvent.
const FORMAT: &str = r"%{family}\t%{style}\t%{file}\n";

/// Les styles d'une graisse normale, qui passent avant les autres.
const REGULAR: [&str; 4] = ["regular", "book", "roman", "normal"];

/// Les couples `(famille, fichier)` que fontconfig déclare.
pub(super) fn installed() -> Vec<(String, PathBuf)> {
    let listed = Command::new("fc-list")
        .args(["--format", FORMAT])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    let Ok(listed) = listed else {
        return Vec::new();
    };
    if !listed.status.success() {
        return Vec::new();
    }
    parse(&String::from_utf8_lossy(&listed.stdout))
}

/// Chaque ligne `noms<tab>styles<tab>fichier` devient un couple par nom,
/// et un de plus par nom suivi de ` Bold` pour un fichier gras ; les
/// fichiers d'un style normal d'abord.
fn parse(listed: &str) -> Vec<(String, PathBuf)> {
    let mut regular = Vec::new();
    let mut others = Vec::new();
    for line in listed.lines() {
        let mut fields = line.splitn(3, '\t');
        let (Some(names), Some(styles), Some(file)) = (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        if file.is_empty() {
            continue;
        }
        let styles: Vec<String> = styles
            .split(',')
            .map(|style| style.trim().to_lowercase())
            .collect();
        let normal = styles
            .iter()
            .all(|style| style.is_empty() || REGULAR.contains(&style.as_str()));
        let bold = styles.iter().any(|style| style == "bold");
        let found = if normal { &mut regular } else { &mut others };
        for family in names
            .split(',')
            .map(str::trim)
            .filter(|family| !family.is_empty())
        {
            found.push((family.to_owned(), PathBuf::from(file)));
            if bold {
                found.push((format!("{family} Bold"), PathBuf::from(file)));
            }
        }
    }
    regular.extend(others);
    regular
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTED: &str = concat!(
        "DejaVu Sans,DejaVu Sans Book\tBook\t/usr/share/fonts/dejavu/DejaVuSans.ttf\n",
        "Liberation Serif\tRegular\t/usr/share/fonts/liberation/LiberationSerif.ttf\n",
    );

    #[test]
    fn each_line_gives_the_file_of_every_name_it_carries() {
        assert_eq!(
            parse(LISTED),
            [
                (
                    "DejaVu Sans".to_owned(),
                    PathBuf::from("/usr/share/fonts/dejavu/DejaVuSans.ttf")
                ),
                (
                    "DejaVu Sans Book".to_owned(),
                    PathBuf::from("/usr/share/fonts/dejavu/DejaVuSans.ttf")
                ),
                (
                    "Liberation Serif".to_owned(),
                    PathBuf::from("/usr/share/fonts/liberation/LiberationSerif.ttf")
                ),
            ]
        );
    }

    #[test]
    fn a_line_without_a_file_or_without_a_name_is_left_out() {
        assert_eq!(parse("DejaVu Sans\tRegular\t\n"), []);
        assert_eq!(parse("\tRegular\t/usr/share/fonts/sans-nom.ttf\n"), []);
        assert_eq!(parse("DejaVu Sans\t/usr/share/fonts/sans-style.ttf\n"), []);
        assert_eq!(parse("ni tabulation ni fichier\n"), []);
        assert_eq!(parse(""), []);
    }

    #[test]
    fn a_path_with_a_space_or_a_comma_is_kept_whole() {
        let listed = "Ma Police\t\t/home/moi/polices/d'ete, 2026/MaPolice.ttf\n";
        assert_eq!(
            parse(listed),
            [(
                "Ma Police".to_owned(),
                PathBuf::from("/home/moi/polices/d'ete, 2026/MaPolice.ttf")
            )]
        );
    }

    #[test]
    fn a_bold_file_comes_after_the_regular_one_and_gives_the_bold_name() {
        let listed = concat!(
            "Carlito\tBold\t/f/Carlito-Bold.ttf\n",
            "Carlito\tRegular\t/f/Carlito-Regular.ttf\n",
        );
        assert_eq!(
            parse(listed),
            [
                (
                    "Carlito".to_owned(),
                    PathBuf::from("/f/Carlito-Regular.ttf")
                ),
                ("Carlito".to_owned(), PathBuf::from("/f/Carlito-Bold.ttf")),
                (
                    "Carlito Bold".to_owned(),
                    PathBuf::from("/f/Carlito-Bold.ttf")
                ),
            ]
        );
    }
}
