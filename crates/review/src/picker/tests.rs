//! Les arguments de zenity par choix, et ce que le sélecteur rend.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::Context;

use super::{Pick, Picker, arguments, lines};

/// Le sélecteur rendu par `program`, attendu deux secondes au plus.
fn picked(program: &str, pick: Pick) -> Option<(u8, PathBuf)> {
    let mut picker = Picker::new(PathBuf::from(program));
    picker.ask(7, pick, &Context::default());
    let start = Instant::now();
    while picker.open() && start.elapsed() < Duration::from_secs(2) {
        if let Some(chosen) = picker.take() {
            return Some(chosen);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    None
}

#[test]
fn a_folder_is_asked_as_a_directory_and_a_project_by_its_extension() {
    assert!(arguments(Pick::Folder).contains(&"--directory"));
    let project = arguments(Pick::Project).join(" ");
    assert!(project.contains("*.svarog"), "{project}");
    assert!(!project.contains("--directory"), "{project}");
}

#[test]
fn a_still_is_asked_as_a_png_name_to_save() {
    let still = arguments(Pick::Still).join(" ");
    assert!(
        still.contains("--save") && still.contains("*.png"),
        "{still}"
    );
    assert!(!arguments(Pick::Rush).join(" ").contains("--save"));
}

#[test]
fn a_rush_may_be_a_sound_where_a_media_to_publish_may_not() {
    let rush = arguments(Pick::Rush).join(" ");
    assert!(rush.contains("*.wav") && rush.contains("*.mp3"), "{rush}");
    assert!(!arguments(Pick::Media).join(" ").contains("*.wav"));
}

#[test]
fn a_track_is_asked_as_a_json_to_open() {
    let track = arguments(Pick::Track).join(" ");
    assert!(
        track.contains("*.json") && !track.contains("--save"),
        "{track}"
    );
}

/// Un fichier de générateur n'a pas de filtre : son extension, c'est le
/// manifeste qui la dit, et le serveur qui la juge (SV-513).
#[test]
fn a_generator_input_is_any_file_to_open() {
    let input = arguments(Pick::Input).join(" ");
    assert!(
        !input.contains("--save") && !input.contains("--directory"),
        "{input}"
    );
    assert!(!input.contains("--file-filter"), "{input}");
}

#[test]
fn an_export_is_asked_as_a_csv_to_open() {
    let export = arguments(Pick::Export).join(" ");
    assert!(
        export.contains("*.csv") && !export.contains("--save"),
        "{export}"
    );
}

#[test]
fn what_the_program_prints_is_the_path_for_the_slot_that_asked() {
    // `echo` écrit ses arguments : la ligne entière devient le chemin.
    let chosen = picked("echo", Pick::Folder);
    let expected = arguments(Pick::Folder).join(" ");
    assert_eq!(chosen, Some((7, PathBuf::from(expected))));
}

/// La mutation qu'elle tue : les chemins d'un choix multiple rendus en
/// un seul, saut de ligne compris.
#[test]
fn a_shelf_pick_gives_every_chosen_path() {
    assert!(arguments(Pick::Shelf).contains(&"--multiple"));
    assert_eq!(
        lines("/a/un.wav\n/b/deux.wav\n"),
        [PathBuf::from("/a/un.wav"), PathBuf::from("/b/deux.wav")]
    );
}

#[test]
fn a_missing_program_gives_no_path_and_frees_the_picker() {
    assert_eq!(picked("/nonexistent/zenity", Pick::Media), None);
}
