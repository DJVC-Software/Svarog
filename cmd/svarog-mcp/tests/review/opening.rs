//! La fenêtre ouvre un projet par son serveur, jamais elle-même, et ne le
//! tient pas : Claude l'ouvre et y écrit pendant qu'elle le montre.
//!
//! Le projet est écrit d'abord par un premier serveur, qui le ferme et
//! sort ([`author`](super::author)) : ce que la fenêtre montre ensuite ne
//! vient que de ce que le sien lui répond. C'est un écart au critère du
//! ticket, qui veut un projet que le serveur de la fenêtre a DÉJÀ ouvert :
//! en attache enfant, ce serveur naît avec la fenêtre, et un projet qu'un
//! autre serveur tient ouvert lui est refusé par `locked` (SV-275).

use egui_kittest::kittest::Queryable;

use super::shown::{Shown, listing};
use super::{Bounded, Site, TestResult, author};

/// La fenêtre montre les pistes du projet que son serveur a ouvert, dans
/// l'ordre où il les rend, et ne pose rien à côté du projet.
///
/// Ce qui la ferait tomber : une fenêtre qui prendrait le fichier avant
/// son serveur — l'OS refuserait le projet au serveur (`locked`), et ses
/// pistes ne seraient jamais montrées ; un second fichier de verrou, ou
/// tout autre fichier posé à côté du projet, qui allongerait la liste de
/// la racine ; les pistes empilées à l'envers, Voix au-dessus d'Image. Un
/// verrou pris sous le nom de celui du serveur ne l'allongerait pas :
/// c'est [`claude_opens_and_writes_the_project_while_the_window_shows_it`]
/// qui le voit.
#[test]
fn the_window_shows_the_tracks_of_the_project_its_server_opened() -> TestResult {
    let site = Site::new("ouverture")?;
    author::write_project(&site)?;
    let before = listing(&site.root)?;
    let runtime = Bounded::new()?;
    let mut shown = Shown::open(&site, &runtime)?;
    let titles = shown.until_shown("Voix")?;
    let image = shown.harness.query_by_label("Image").ok_or("Image")?.rect();
    let voice = shown.harness.query_by_label("Voix").ok_or("Voix")?.rect();
    assert!(image.bottom() <= voice.top(), "{image:?} {voice:?}");
    assert_eq!(listing(&site.root)?, before);
    // `project_open` ne rend aucun nom sur `main` : la fenêtre garde le
    // titre qu'elle avait, et n'en tire aucun du fichier (SV-342).
    assert_eq!(titles, Vec::<String>::new());
    Ok(())
}

/// Claude ouvre, modifie, écrit et ferme le projet pendant que la fenêtre
/// le montre : elle ne tient pas le verrou, et répond encore ensuite.
///
/// Ce qui la ferait tomber : une fenêtre qui garderait le projet ouvert
/// par son serveur, ou qui le prendrait elle-même — le `project_open` de
/// Claude serait refusé par `locked`.
#[test]
fn claude_opens_and_writes_the_project_while_the_window_shows_it() -> TestResult {
    let site = Site::new("cote-a-cote")?;
    author::write_project(&site)?;
    let runtime = Bounded::new()?;
    let mut shown = Shown::open(&site, &runtime)?;
    shown.until_shown("Voix")?;
    author::add_track(&site, "Musique")?;
    shown.harness.step();
    assert!(shown.shows("Voix"), "{:?}", shown.harness.root());
    Ok(())
}
