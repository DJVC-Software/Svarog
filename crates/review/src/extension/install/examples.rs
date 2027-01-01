//! Les exemples livrés avec Svarog (`examples/extensions/`), compilés dans
//! le binaire : la galerie de Réglages les installe sans chercher le dépôt
//! sur le poste, qu'une installation n'a pas.
//!
//! Une épreuve compare cette liste au dossier : un exemple ajouté sans
//! être embarqué la fait échouer.

/// Un fichier d'un exemple : son chemin dans le dossier, et ses octets.
pub type File = (&'static str, &'static [u8]);

/// Un exemple livré.
#[derive(Clone, Copy, Debug)]
pub struct Example {
    /// Son nom, celui de son dossier et de son manifeste.
    pub name: &'static str,
    /// Ses fichiers.
    pub files: &'static [File],
}

macro_rules! file {
    ($example:literal, $path:literal) => {
        (
            $path,
            include_bytes!(concat!(
                "../../../../../examples/extensions/",
                $example,
                "/",
                $path
            )),
        )
    };
}

/// Les exemples, par nom.
pub const EXAMPLES: [Example; 7] = [
    Example {
        name: "carnet",
        files: &[
            file!("carnet", "extension.toml"),
            file!("carnet", "main.py"),
            file!("carnet", "README.md"),
        ],
    },
    Example {
        name: "graphes",
        files: &[
            file!("graphes", "extension.toml"),
            file!("graphes", "main.py"),
            file!("graphes", "charts.py"),
            file!("graphes", "README.md"),
        ],
    },
    Example {
        name: "marqueur",
        files: &[
            file!("marqueur", "extension.toml"),
            file!("marqueur", "main.py"),
        ],
    },
    Example {
        name: "plans",
        files: &[
            file!("plans", "extension.toml"),
            file!("plans", "main.py"),
            file!("plans", "README.md"),
        ],
    },
    Example {
        name: "scene-blender",
        files: &[
            file!("scene-blender", "extension.toml"),
            file!("scene-blender", "main.py"),
            file!("scene-blender", "launch.py"),
            file!("scene-blender", "scene.py"),
            file!("scene-blender", "tuning.py"),
            file!("scene-blender", "demo.py"),
            file!("scene-blender", "README.md"),
        ],
    },
    Example {
        name: "retro",
        files: &[
            file!("retro", "extension.toml"),
            file!("retro", "README.md"),
        ],
    },
    Example {
        name: "scene-three",
        files: &[
            file!("scene-three", "extension.toml"),
            file!("scene-three", "main.py"),
            file!("scene-three", "browser.py"),
            file!("scene-three", "devtools.py"),
            file!("scene-three", "served.py"),
            file!("scene-three", "capture.py"),
            file!("scene-three", "demo.html"),
            file!("scene-three", "demo.js"),
            file!("scene-three", "lettering.js"),
            file!("scene-three", "three.core.min.js"),
            file!("scene-three", "three.module.min.js"),
            file!("scene-three", "three-LICENSE.txt"),
            file!("scene-three", "README.md"),
        ],
    },
];

/// L'exemple `name`, s'il est livré.
#[must_use]
pub fn example(name: &str) -> Option<&'static Example> {
    EXAMPLES.iter().find(|example| example.name == name)
}
