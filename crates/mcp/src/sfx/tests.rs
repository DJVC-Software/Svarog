use std::fs;

use super::{copied, drawn};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn the_draw_is_the_same_for_the_same_call_and_moves_with_the_instant() {
    let instants: Vec<usize> = (0..8).map(|n| drawn("whoosh", &n.to_string())).collect();
    assert_eq!(drawn("whoosh", "3"), drawn("whoosh", "3"));
    let distinct = instants
        .iter()
        .map(|n| n % 3)
        .collect::<std::collections::BTreeSet<_>>();
    assert!(
        distinct.len() > 1,
        "huit instants, une seule variante : {instants:?}"
    );
}

#[test]
fn a_copy_is_made_once_and_replaced_when_the_library_file_changed() -> TestResult {
    let root = std::env::temp_dir().join(format!("svarog-sfx-copy-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root)?;
    let file = root.join("pop-1.wav");
    fs::write(&file, b"un")?;
    let target = copied(&file, "pop", &root.join("bruitages"))?;
    fs::write(&file, b"deux")?;
    let again = copied(&file, "pop", &root.join("bruitages"))?;
    let kept = fs::read(&again)?;
    fs::remove_dir_all(&root)?;
    assert_eq!(target, again);
    assert_eq!(kept, b"deux");
    Ok(())
}

/// La mutation qu'il tue : deux sons déposés sous le même nom de fichier,
/// dans deux dossiers, qui s'écrasent à côté du projet.
#[test]
fn a_dropped_file_is_copied_under_its_name_in_front() -> TestResult {
    let root = std::env::temp_dir().join(format!("svarog-sfx-prefix-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root)?;
    let file = root.join("grave.wav");
    fs::write(&file, b"un")?;
    let boom = copied(&file, "boom", &root.join("bruitages"))?;
    let thud = copied(&file, "thud", &root.join("bruitages"))?;
    fs::remove_dir_all(&root)?;
    assert_eq!(boom.file_name(), Some("boom-grave.wav".as_ref()));
    assert_eq!(thud.file_name(), Some("thud-grave.wav".as_ref()));
    Ok(())
}
