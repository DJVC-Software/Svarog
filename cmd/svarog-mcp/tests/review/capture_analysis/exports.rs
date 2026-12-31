//! Les exports des réseaux de la capture de l'Analyse (SV-440), écrits par
//! l'épreuve : un `TikTok` de cuisine.rapide relié par lien, sa rétention
//! suivant l'accroche de chaque texte, et quatre vidéos que Buffer n'a
//! jamais vues, pour la liste des lignes sans post.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use egui::DroppedFile;

/// Par texte du faux Buffer : durée moyenne vue, part vue en entier et
/// part venue de « Pour toi ». La question tient, la liste décroche.
const HELD: [(f64, f64, f64); 6] = [
    (14.2, 38.0, 84.0),
    (11.0, 27.5, 76.0),
    (9.1, 22.0, 71.0),
    (8.3, 19.0, 64.0),
    (4.6, 8.5, 52.0),
    (7.4, 16.0, 60.0),
];

/// Les vidéos que Buffer n'a jamais vues : titre et date.
const STRAYS: [(&str, &str); 4] = [
    ("Brouillon supprimé — crêpes au sarrasin", "2026-11-02"),
    ("Live du dimanche (rediffusion)", "2026-11-09"),
    ("Test de son pour la nouvelle série", "2026-11-17"),
    ("Collab avec @chef.maison", "2026-12-01"),
];

/// Un fichier déposé, que la vue lit elle-même par son chemin.
#[derive(Debug)]
pub(super) struct Dropped(pub PathBuf);

impl DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        Err("jamais lu".to_owned())
    }
}

/// L'export de cuisine.rapide écrit dans `dir`, à la française : point-
/// virgule, virgule décimale, BOM, et une colonne que Svarog ne lit pas.
pub(super) fn tiktok(dir: &Path) -> std::io::Result<PathBuf> {
    let mut text = String::from(
        "\u{feff}Lien de la vidéo;Titre de la vidéo;Date de publication;Vues de la vidéo;\
         Durée moyenne de visionnage;Vidéo regardée en entier (%);Nouveaux abonnés;\
         Pour toi;Recherche;Profil personnel;Score d'engagement\n",
    );
    for back in 0..90 {
        let (seconds, full, feed) = HELD[usize::try_from(back % 6).unwrap_or_default()];
        let search = (100.0 - feed) * 0.6;
        let profile = 100.0 - feed - search;
        let _ = writeln!(
            text,
            "https://www.exemple.fr/tt1/{back}/;;;;{};{} %;{};{} %;{} %;{} %;7",
            french(seconds),
            french(full),
            back % 7 + 2,
            french(feed),
            french(search),
            french(profile),
        );
    }
    for (title, date) in STRAYS {
        let _ = writeln!(text, ";{title};{date};120;3,1;4 %;0;50 %;30 %;20 %;1");
    }
    let file = dir.join("tiktok-cuisine.rapide.csv");
    fs::write(&file, text)?;
    Ok(file)
}

/// `value` à une décimale, virgule décimale.
fn french(value: f64) -> String {
    format!("{value:.1}").replace('.', ",")
}

/// Par texte du faux Buffer : la part qui a choisi de regarder un Short de
/// `TechEnClair`, et le taux de saut d'un Reel de chef.maison (SV-460).
/// « Arrête de… » retient, l'histoire personnelle fait passer.
const HOOKED: [(f64, f64); 6] = [
    (78.0, 33.0),
    (88.0, 24.0),
    (73.0, 41.0),
    (60.0, 54.0),
    (70.0, 45.0),
    (66.0, 47.0),
];
/// Les durées des vidéos de `TechEnClair`, en secondes, tour à tour.
const LENGTHS: [f64; 6] = [14.0, 24.0, 38.0, 70.0, 125.0, 210.0];

/// L'export `YouTube` Studio de `TechEnClair` écrit dans `dir` : sa durée
/// moyenne vue et son % vu suivent la durée de chaque vidéo, « a choisi de
/// regarder » suit l'accroche.
pub(super) fn youtube(dir: &Path) -> std::io::Result<PathBuf> {
    let mut text = String::from(
        "Video link,Average view duration,Average percentage viewed (%),Stayed to watch (%)\n",
    );
    for back in (2..90).step_by(2) {
        let rank = usize::try_from(back).unwrap_or_default();
        let length = LENGTHS[(rank / 2) % 6];
        let logit = 1.6 - 0.9 * (length / 10.0).ln() + 0.15 * (small(rank % 5) - 2.0);
        let percent = 100.0 / (1.0 + (-logit).exp());
        let chose = HOOKED[(rank + 3) % 6].0 + small(rank % 3);
        let _ = writeln!(
            text,
            "https://www.exemple.fr/yt1/{back}/,{:.1},{percent:.1},{chose:.1}",
            length * percent / 100.0
        );
    }
    let file = dir.join("youtube-techenclair.csv");
    fs::write(&file, text)?;
    Ok(file)
}

/// L'export Meta de chef.maison écrit dans `dir` : son taux de saut suit
/// l'accroche.
pub(super) fn instagram(dir: &Path) -> std::io::Result<PathBuf> {
    let mut text = String::from("Permalink,Average watch time,Skip rate\n");
    for back in (2..90).step_by(2) {
        let rank = usize::try_from(back).unwrap_or_default();
        let skip = HOOKED[(rank + 1) % 6].1 + small(rank % 4);
        let _ = writeln!(
            text,
            "https://www.exemple.fr/ig1/{back}/,{:.1},{skip:.1} %",
            12.0 - skip / 10.0
        );
    }
    let file = dir.join("instagram-chef.maison.csv");
    fs::write(&file, text)?;
    Ok(file)
}

/// Un petit reste, en flottant.
fn small(value: usize) -> f64 {
    f64::from(u8::try_from(value).unwrap_or_default())
}
