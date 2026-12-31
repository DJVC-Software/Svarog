//! Le manifeste, jugé à la frontière.

use crate::extension::{Manifest, ManifestError};

/// Un manifeste écrit comme l'ADR 0019 le montre, au nom `name` et à la
/// commande `command`.
fn written(name: &str, command: &str) -> String {
    format!(
        "name = \"{name}\"\ntitle = \"Miniatures YouTube\"\nversion = \"0.1.0\"\n\
         description = \"Tire trois miniatures.\"\ncommand = {command}\n"
    )
}

#[test]
fn a_manifest_like_the_adr_one_is_read_with_its_command() -> Result<(), ManifestError> {
    let text = written("miniatures", r#"["python3", "main.py"]"#);
    let manifest = Manifest::parse(&text, "miniatures")?;
    assert_eq!(manifest.title, "Miniatures YouTube");
    assert_eq!(manifest.command, ["python3", "main.py"]);
    Ok(())
}

/// La mutation qu'il tue : un manifeste copié d'une autre extension, qui
/// en garde le nom, et dont l'activation vaudrait pour l'autre.
#[test]
fn a_name_other_than_the_folder_is_refused() {
    let text = written("miniatures", r#"["python3", "main.py"]"#);
    let refused = Manifest::parse(&text, "copie");
    assert_eq!(
        refused,
        Err(ManifestError::Folder {
            name: "miniatures".into(),
            folder: "copie".into()
        })
    );
}

#[test]
fn a_name_outside_lowercase_letters_digits_and_dashes_is_refused() {
    for name in ["Miniatures", "mini_atures", "", "../x", &"a".repeat(41)] {
        let text = written(name, r#"["python3"]"#);
        assert_eq!(
            Manifest::parse(&text, name),
            Err(ManifestError::Name(name.into())),
            "{name}"
        );
    }
}

/// La mutation qu'elle tue : une commande vide, qu'aucun programme ne
/// lance, ou un argument coupé par l'OS à son caractère nul, que
/// Réglages montrerait entier.
#[test]
fn an_empty_command_or_an_argument_with_a_nul_is_refused() {
    for command in ["[]", r#"["python3", ""]"#, r#"["python3", "a\u0000b"]"#] {
        let text = written("miniatures", command);
        assert_eq!(
            Manifest::parse(&text, "miniatures"),
            Err(ManifestError::Command),
            "{command}"
        );
    }
}

/// Une commande écrite en ligne, qu'un shell découperait, n'est pas un
/// tableau : le manifeste ne se lit pas.
#[test]
fn a_command_written_as_a_line_is_refused() {
    let text = written("miniatures", r#""python3 main.py""#);
    let refused = Manifest::parse(&text, "miniatures");
    assert!(
        matches!(refused, Err(ManifestError::Syntax(_))),
        "{refused:?}"
    );
}

#[test]
fn a_blank_title_is_refused() {
    let text = written("miniatures", r#"["python3"]"#).replace("Miniatures YouTube", "  ");
    assert_eq!(
        Manifest::parse(&text, "miniatures"),
        Err(ManifestError::Field("title"))
    );
}
