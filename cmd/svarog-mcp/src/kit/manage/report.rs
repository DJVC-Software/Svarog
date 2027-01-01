//! Ce que `svarog-mcp extension` écrit sur la sortie standard (SV-511) :
//! une ligne par extension pour `list`, et ce qu'ont fait `install`,
//! `update` et `remove`, en français.

use std::fmt::Write as _;
use std::path::Path;

use svarog_review::{ExtensionOrigin, Found, Installed, Manifest, PackageIndex, Trust};

/// Les extensions de `found`, une par ligne : nom, version, état,
/// provenance.
pub(super) fn list(found: &[Found], trust: &Trust, root: &Path) -> String {
    if found.is_empty() {
        return format!("Aucune extension dans {}.\n", root.display());
    }
    let mut said = String::new();
    for found in found {
        let origin = ExtensionOrigin::read(&found.dir)
            .map_or_else(|| "posée à la main".to_owned(), |origin| origin.describe());
        let (version, state) = match &found.manifest {
            Ok(manifest) => (manifest.version.as_str(), state(found, trust)),
            Err(reason) => ("—", format!("refusée : {reason}")),
        };
        // Écrire dans une `String` n'échoue pas.
        let _ = writeln!(
            said,
            "{:<24} {:<10} {:<12} {origin}",
            found.folder, version, state
        );
    }
    said
}

fn state(found: &Found, trust: &Trust) -> String {
    if trust.active(found) {
        "active".into()
    } else if trust.outdated(found) {
        "modifiée".into()
    } else {
        "inactive".into()
    }
}

/// Ce qu'une installation dit : ce que l'extension apporte, sa commande,
/// et qu'elle attend d'être activée.
pub(super) fn installed(installed: &Installed) -> String {
    let manifest = &installed.manifest;
    let replaced = if installed.replaced {
        ", à la place de l'ancienne"
    } else {
        ""
    };
    format!(
        "Extension « {} » {} installée dans {}{replaced}.\n{}\nCommande : {}\n\
         Elle est désactivée : relis sa commande, puis active-la dans Réglages › Extensions. \
         Elle tournera avec tes droits.\n",
        manifest.title,
        manifest.version,
        installed.dir.display(),
        provides(manifest),
        manifest.command.join(" "),
    )
}

/// Ce qu'une mise à jour dit, et si l'activation est à refaire.
pub(super) fn updated(installed: &Installed, trust: &Trust) -> String {
    let manifest = &installed.manifest;
    let mut said = format!("« {} » est en {}.\n", manifest.title, manifest.version);
    let found = svarog_review::scan(installed.dir.parent().unwrap_or(&installed.dir))
        .into_iter()
        .find(|found| found.folder == manifest.name);
    if found.is_some_and(|found| trust.outdated(&found)) {
        said.push_str(
            "Son manifeste a changé : relis-le et réactive-la dans Réglages › Extensions.\n",
        );
    } else {
        said.push_str("Recharger, dans Réglages › Extensions, relance son nouveau code.\n");
    }
    said
}

/// Les paquets de `index`, un par ligne : nom, version, rayon, taille, et
/// ce qu'il est sur ce poste parmi `found`.
pub(super) fn catalogue(index: &PackageIndex, found: &[Found]) -> String {
    if index.packages.is_empty() {
        return "Le catalogue est vide.\n".to_owned();
    }
    let mut said = String::new();
    for package in &index.packages {
        let here = found
            .iter()
            .find(|found| found.folder == package.name)
            .map(|found| found.manifest.as_ref().map(|m| m.version.clone()));
        let state = match here {
            None => "—".to_owned(),
            Some(Ok(version)) if version == package.version => "installé".to_owned(),
            Some(Ok(version)) => format!("installé en {version}"),
            Some(Err(_)) => "installé, refusé".to_owned(),
        };
        // Écrire dans une `String` n'échoue pas.
        let _ = writeln!(
            said,
            "{:<16} {:<8} {:<11} {:>7} Ko  {:<24} {}",
            package.name,
            package.version,
            package.category.title(),
            package.size.div_ceil(1024),
            state,
            package.title
        );
    }
    said.push_str("Installer : svarog-mcp extension install <nom>\n");
    said
}

/// Ce qu'un retrait dit.
pub(super) fn removed(name: &str, dir: &Path) -> String {
    format!(
        "« {name} » désinstallée : {} effacé. Une fenêtre qui l'avait lancée l'arrête à \
         Recharger ou en fermant son projet.\n",
        dir.display()
    )
}

/// Ce que l'extension fournit, en une ligne.
fn provides(manifest: &Manifest) -> String {
    let mut parts = Vec::new();
    if manifest.tools {
        parts.push("outils de montage".to_owned());
    }
    if let Some(socket) = &manifest.connector {
        parts.push(format!("connecteur « {} »", socket.name));
    }
    if let Some(pane) = &manifest.pane {
        parts.push(format!("panneau « {} »", pane.title));
    }
    format!("Fournit : {}", parts.join(", "))
}
