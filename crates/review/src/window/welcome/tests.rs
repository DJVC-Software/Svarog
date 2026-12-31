//! L'accueil seul dans un harnais `egui_kittest` (SV-415) : ce qu'il
//! demande au studio, et ce qu'il montre à toute taille de fenêtre. Ce
//! que le studio fait du vœu est éprouvé dans `studio/tests.rs`.

use std::env;
use std::error::Error as StdError;
use std::fs;
use std::path::PathBuf;

use egui::accesskit::Role;
use egui::{Key, Modifiers, Vec2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use svarog_timeline::Timecode;

use super::{Welcome, Wish};
use crate::domain::{Cadence, Choice, Draft, Format, ProjectPath, Recent, Shot, Start};
use crate::poster;

pub(super) type TestResult = Result<(), Box<dyn StdError>>;

/// L'accueil et chaque vœu qu'il a rendu.
pub(super) type Shown = Harness<'static, (Welcome, Vec<Wish>)>;

/// L'accueil de `start` dans une fenêtre de `size`, sa première image
/// jouée.
pub(super) fn shown(start: Start, size: Vec2) -> Shown {
    let show = |ui: &mut egui::Ui, (welcome, wishes): &mut (Welcome, Vec<Wish>)| {
        wishes.extend(welcome.ui(ui));
    };
    let mut harness = Harness::builder()
        .with_size(size)
        .build_ui_state(show, (Welcome::new(start), Vec::new()));
    harness.step();
    harness
}

/// Un dossier absolu sur les trois OS, propre à `name`, vide.
pub(super) fn folder(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let dir = env::temp_dir().join(format!("svarog-accueil-{name}-{}", std::process::id()));
    // Absent au premier passage : rien à retirer n'est pas un échec.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// L'accueil sans récent, dont le dossier proposé est `videos`.
fn fresh(videos: PathBuf, size: Vec2) -> Shown {
    let start = Start {
        videos: Some(videos),
        ..Start::default()
    };
    shown(start, size)
}

/// `name` en récent ; manquant si `missing`.
pub(super) fn recent(
    dir: &std::path::Path,
    name: &str,
    missing: bool,
) -> Result<Recent, Box<dyn StdError>> {
    let path = ProjectPath::new(dir.join(format!("{name}.svarog")))?;
    Ok(Recent {
        path,
        opened: None,
        missing,
    })
}

/// Le champ que `label` nomme, vidé touche à touche, le focus gardé.
fn emptied(harness: &mut Shown, label: &str) {
    harness.get_by_label(label).click();
    harness.step();
    // Le harnais pose le curseur au début du champ : Suppr vide vers
    // l'avant.
    for _ in 0..40 {
        harness.key_press(Key::Delete);
    }
    harness.step();
}

/// La marque est entière à l'écran, en grande comme en petite fenêtre ; la
/// molette mène à « Créer » sans le couper.
///
/// La mutation qu'il tue : la page sans défilement, son bas jamais vu.
#[test]
fn nothing_is_cut_and_the_page_scrolls_down_to_creer() -> TestResult {
    let dir = folder("defile")?;
    for size in [vec2(1204.0, 748.0), vec2(640.0, 400.0)] {
        let mut harness = fresh(dir.clone(), size);
        let brand = harness.get_by_label("Svarog").rect();
        assert!(
            brand.top() >= 0.0 && brand.bottom() <= size.y,
            "{size:?} {brand:?}"
        );
        harness.get_by_label("Créer").scroll_to_me();
        harness.run_steps(4);
        let creer = harness.get_by_label("Créer").rect();
        assert!(
            creer.top() >= 0.0 && creer.bottom() <= size.y,
            "{size:?} {creer:?}"
        );
    }
    fs::remove_dir_all(&dir)?;
    Ok(())
}

/// Chaque préréglage cliqué, à 60 i/s, part tel quel ; le nom proposé est
/// « Sans titre 1 », dans le dossier des vidéos.
///
/// La mutation qu'il tue : une carte qui ne choisit pas son cadre.
#[test]
fn each_preset_creates_its_format_at_the_chosen_cadence() -> TestResult {
    let dir = folder("prereglages")?;
    for format in Format::ALL {
        let mut harness = fresh(dir.clone(), vec2(1204.0, 900.0));
        harness.get_by_label(&super::presets::named(format)).click();
        harness.step();
        harness.get_by_label("60 i/s").click();
        harness.step();
        harness.get_by_label("Créer").click();
        harness.step();
        let expected = Wish::Launch(Choice::Create {
            path: ProjectPath::new(dir.join("Sans titre 1.svarog"))?,
            draft: Draft {
                name: "Sans titre 1".to_owned(),
                format,
                cadence: Cadence::Fps60,
            },
        });
        assert_eq!(harness.state().1, [expected]);
    }
    fs::remove_dir_all(&dir)?;
    Ok(())
}

/// Le nom proposé saute ceux que le dossier porte déjà.
#[test]
fn the_proposed_name_is_the_first_free_in_the_folder() -> TestResult {
    let dir = folder("libre")?;
    fs::write(dir.join("Sans titre 1.svarog"), "{}")?;
    let harness = fresh(dir.clone(), vec2(1204.0, 900.0));
    let name = harness.get_by_label("Nom").value();
    fs::remove_dir_all(&dir)?;
    assert_eq!(name.as_deref(), Some("Sans titre 2"));
    Ok(())
}

/// Le nom fait de blancs, « Créer » s'éteint, dit pourquoi, et Entrée ne crée rien ;
/// un nom tapé, Entrée crée.
///
/// La mutation qu'elle tue : Entrée qui ne crée pas.
#[test]
fn creer_is_off_while_refused_and_enter_creates_once_valid() -> TestResult {
    let dir = folder("entree")?;
    let mut harness = fresh(dir.clone(), vec2(1204.0, 900.0));
    emptied(&mut harness, "Nom");
    harness.get_by_label("Nom").type_text(" ");
    harness.run_steps(2);
    assert!(harness.query_by_label("nom manquant").is_some());
    assert!(harness.get_by_label("Créer").accesskit_node().is_disabled());
    harness.key_press(Key::Enter);
    harness.step();
    assert_eq!(harness.state().1, []);
    emptied(&mut harness, "Nom");
    harness.get_by_label("Nom").type_text("Essai");
    harness.key_press(Key::Enter);
    harness.step();
    fs::remove_dir_all(&dir)?;
    let created = harness.state().1.first().map(|wish| match wish {
        Wish::Launch(choice) => choice.path().as_str().ends_with("Essai.svarog"),
        Wish::Forget(_) => false,
    });
    assert_eq!(created, Some(true));
    Ok(())
}

/// Avec des récents, aucun panneau n'est déplié ; Ctrl+N déplie le projet
/// neuf, Ctrl+O l'ouverture.
#[test]
fn ctrl_n_and_ctrl_o_unfold_their_panel() -> TestResult {
    let dir = folder("raccourcis")?;
    let start = Start {
        recents: vec![recent(&dir, "Essai", true)?],
        ..Start::default()
    };
    let mut harness = shown(start, vec2(1204.0, 900.0));
    assert!(harness.query_by_label("Nom").is_none());
    harness.key_press_modifiers(Modifiers::COMMAND, Key::N);
    harness.run_steps(2);
    assert!(harness.query_by_label("Nom").is_some());
    harness.key_press_modifiers(Modifiers::COMMAND, Key::O);
    harness.run_steps(2);
    assert!(
        harness
            .query_by_role_and_label(egui::accesskit::Role::TextInput, "Fichier")
            .is_some()
    );
    assert!(harness.query_by_label("Nom").is_none());
    Ok(())
}

/// Un récent introuvable le dit, et un clic ne l'ouvre pas ; son × le
/// retire de la liste et le demande au studio.
///
/// La mutation qu'il tue : un récent manquant qui se lance.
#[test]
fn a_missing_recent_says_so_opens_nothing_and_its_cross_forgets_it() -> TestResult {
    let dir = folder("introuvable")?;
    let gone = recent(&dir, "Parti", true)?;
    let start = Start {
        recents: vec![gone.clone(), recent(&dir, "Garde", false)?],
        ..Start::default()
    };
    let mut harness = shown(start, vec2(1204.0, 900.0));
    harness.get_by_label("Parti · introuvable").click();
    harness.step();
    assert_eq!(harness.state().1, []);
    harness.get_by_label("Retirer Parti").click();
    harness.run_steps(2);
    assert_eq!(harness.state().1, [Wish::Forget(gone.path)]);
    assert!(harness.query_by_label("Parti · introuvable").is_none());
    assert!(harness.query_by_label("Garde").is_some());
    Ok(())
}

/// Au-delà de huit récents, la recherche ne garde que ceux qui la
/// contiennent.
#[test]
fn the_search_keeps_only_the_recents_that_contain_it() -> TestResult {
    let dir = folder("recherche")?;
    let names = [
        "Entretien",
        "Extrait",
        "Voyage",
        "Mariage",
        "a",
        "b",
        "c",
        "d",
        "e",
    ];
    let recents = names
        .iter()
        .map(|name| recent(&dir, name, false))
        .collect::<Result<Vec<_>, _>>()?;
    let start = Start {
        recents,
        ..Start::default()
    };
    let mut harness = shown(start, vec2(1204.0, 1400.0));
    harness.get_by_role(Role::TextInput).focus();
    harness.step();
    harness.get_by_role(Role::TextInput).type_text("EXT");
    harness.run_steps(2);
    assert!(harness.query_by_label("Extrait").is_some());
    assert!(harness.query_by_label("Entretien").is_none());
    assert!(harness.query_by_label("Voyage").is_none());
    Ok(())
}

/// Un projet qui a laissé son affiche la montre ; un autre, le repli.
///
/// La mutation qu'il tue : les affiches jamais lues.
#[test]
fn a_recent_shows_its_poster_and_one_without_shows_none() -> TestResult {
    let dir = folder("affiches")?;
    let posters = dir.join("affiches");
    let (posted, bare) = (recent(&dir, "Affiché", false)?, recent(&dir, "Nu", false)?);
    let shot = Shot {
        at: Timecode::ZERO,
        width: 16,
        height: 9,
        rgba: [200, 120, 40, 255].repeat(16 * 9),
    };
    poster::keep(&posters, &posted.path, &shot)?;
    let start = Start {
        recents: vec![posted, bare],
        posters: Some(posters),
        ..Start::default()
    };
    let harness = shown(start, vec2(1204.0, 900.0));
    fs::remove_dir_all(&dir)?;
    assert!(harness.query_by_label("Affiche de Affiché").is_some());
    assert!(harness.query_by_label("Affiche de Nu").is_none());
    Ok(())
}
