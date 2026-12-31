//! La carte des statistiques des réseaux dans la vue Analyse (SV-440) :
//! un export CSV de `YouTube` Studio, `TikTok` ou `Instagram` se glisse sur la
//! vue, ou se choisit par « Importer un export… » (le sélecteur de
//! SV-376) ; ce qu'il a donné se dit, chaque ligne sans post est listée,
//! et chaque réseau des comptes dit s'il a des statistiques détaillées.
//!
//! **Le fichier se lit ici** : la lecture du disque est l'affaire de la
//! fenêtre, la lecture de l'export celle de `insight/export.rs`, qui n'en
//! reçoit que les octets.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use egui::{Grid, RichText, Ui};

use crate::buffer::Account;
use crate::insight::Archive;
use crate::insight::export::{Imported, Known, import};
use crate::insight::watch::offered;
use crate::picker::{Pick, Picker};
use crate::tabs::Analytics;
use crate::tabs::network;
use crate::window::style;

/// Le bouton du sélecteur.
pub(in crate::tabs) const IMPORT: &str = "Importer un export…";
/// Le plus gros export lu : des milliers de vidéos tiennent en quelques
/// mégaoctets.
const MAX_FILE: u64 = 32 << 20;
/// Les lignes sans post montrées, au plus.
const STRAYS: usize = 20;

/// Le sélecteur, et ce que le dernier fichier a donné.
#[derive(Debug, Default)]
pub(in crate::tabs::analytics) struct Exports {
    picker: Picker<()>,
    said: Option<(String, Result<Imported, String>)>,
}

#[cfg(all(test, unix))]
impl Exports {
    /// Le sélecteur que `program` ouvre, à la place de zenity.
    pub(in crate::tabs::analytics) fn with(program: PathBuf) -> Self {
        Self {
            picker: Picker::new(program),
            said: None,
        }
    }
}

/// Prend les fichiers déposés et celui que le sélecteur rend, puis montre
/// la carte.
pub(super) fn show(ui: &mut Ui, analytics: &mut Analytics) {
    let accounts = analytics
        .survey
        .as_ref()
        .map(|survey| survey.accounts.clone())
        .unwrap_or_default();
    for file in arrived(ui, &mut analytics.exports) {
        let read = read(&file, &analytics.archive, &accounts);
        if let Ok(imported) = &read {
            analytics.archive.watched(imported.matched.clone());
        }
        let name = file.file_name().map_or_else(
            || file.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        analytics.exports.said = Some((name, read));
    }
    let counts = counts(&analytics.archive, &accounts);
    card(ui, &mut analytics.exports, &counts);
}

/// Les fichiers déposés à cette image, et celui que le sélecteur rend.
fn arrived(ui: &Ui, exports: &mut Exports) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = ui.input(|input| {
        let dropped = input.raw.dropped_files.iter().map(|file| file.path());
        // Un dépôt sans chemin (glissé d'une page web) n'est pas un
        // fichier à lire.
        dropped
            .filter(|path| !path.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .collect()
    });
    if let Some(((), picked)) = exports.picker.take() {
        files.push(picked);
    }
    files
}

/// La carte : le bouton, ce que chaque réseau a, et le dernier fichier.
fn card(ui: &mut Ui, exports: &mut Exports, counts: &BTreeMap<String, (usize, usize)>) {
    style::card().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        style::heading(ui, "Statistiques des réseaux");
        ui.horizontal(|ui| {
            let free = !exports.picker.open();
            if ui.add_enabled(free, egui::Button::new(IMPORT)).clicked() {
                exports.picker.ask((), Pick::Export, ui.ctx());
            }
            let said = "ou glisse ici un export CSV de YouTube Studio, TikTok ou Instagram.";
            ui.label(RichText::new(said).size(style::DETAIL).color(style::MUTED));
        });
        ui.add_space(8.0);
        coverage(ui, counts);
        if let Some((name, read)) = &exports.said {
            ui.add_space(8.0);
            result(ui, name, read);
        }
    });
}

/// L'export `file`, lu et relié aux posts de `archive`.
fn read(file: &Path, archive: &Archive, accounts: &[Account]) -> Result<Imported, String> {
    let extension = file
        .extension()
        .map(|ext| ext.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "zip" => return Err("c'est une archive : décompresse-la et glisse le fichier CSV qu'elle contient (« Table data.csv » pour YouTube Studio).".into()),
        "xlsx" | "xls" | "ods" => return Err("c'est un classeur : enregistre-le en CSV, puis glisse le CSV.".into()),
        _ => {}
    }
    let size = fs::metadata(file).map_err(|error| error.to_string())?.len();
    if size > MAX_FILE {
        return Err("le fichier dépasse 32 Mo : ce n'est pas un export de statistiques.".into());
    }
    let bytes = fs::read(file).map_err(|error| error.to_string())?;
    let known: Vec<Known<'_>> = archive
        .entries
        .iter()
        .map(|entry| Known {
            key: &entry.key,
            network: accounts
                .iter()
                .find(|account| account.id == entry.post.account)
                .map_or("", |account| account.network.as_str()),
            at: entry.post.at,
            link: &entry.post.sheet.link,
            text: &entry.post.sheet.text,
        })
        .collect();
    import(&bytes, &known).map_err(|refusal| refusal.to_string())
}

/// Pour chaque réseau des comptes, ses posts avec statistiques
/// détaillées et tous ses posts.
fn counts(archive: &Archive, accounts: &[Account]) -> BTreeMap<String, (usize, usize)> {
    let mut counts: BTreeMap<String, (usize, usize)> = accounts
        .iter()
        .map(|account| (account.network.clone(), (0, 0)))
        .collect();
    for entry in &archive.entries {
        let account = accounts.iter().find(|a| a.id == entry.post.account);
        let Some(count) = account.and_then(|a| counts.get_mut(&a.network)) else {
            continue;
        };
        count.1 += 1;
        if archive.watch.get(&entry.key).is_some_and(|w| !w.is_empty()) {
            count.0 += 1;
        }
    }
    counts
}

/// Pour chaque réseau des comptes, ce qu'il a de statistiques détaillées.
fn coverage(ui: &mut Ui, counts: &BTreeMap<String, (usize, usize)>) {
    Grid::new("analyse-exports-reseaux")
        .num_columns(2)
        .spacing([16.0, 6.0])
        .show(ui, |ui| {
            for (service, count) in counts {
                network::badge(ui, service);
                ui.label(RichText::new(covered(service, *count)).color(style::MUTED));
                ui.end_row();
            }
        });
}

/// Ce qu'un réseau a : combien de ses posts ont des statistiques, ou
/// pourquoi aucun n'en a.
fn covered(service: &str, (with, all): (usize, usize)) -> String {
    if offered(service).is_empty() {
        return format!(
            "{} ne donne pas d'export que Svarog lise : pas de durée vue ni de sources de trafic.",
            network::name(service)
        );
    }
    match with {
        0 => "Aucun export importé.".to_owned(),
        _ => format!(
            "{} sur {all} avec statistiques détaillées.",
            plural(with, "post")
        ),
    }
}

/// Ce que le dernier fichier a donné, et ses lignes sans post.
fn result(ui: &mut Ui, name: &str, read: &Result<Imported, String>) {
    let imported = match read {
        Ok(imported) => imported,
        Err(why) => {
            let said = format!("{name} : {why}");
            ui.label(RichText::new(said).color(style::TOLD));
            return;
        }
    };
    let from = imported.network.map_or("réseau non reconnu", network::name);
    let said = format!(
        "{name} : {from}, {}, {} à un post, {} sans post.",
        plural(imported.rows, "ligne"),
        plural(imported.matched.len(), "reliée"),
        imported.strays.len()
    );
    ui.label(RichText::new(said).color(style::BRIGHT));
    if !imported.ignored.is_empty() {
        let said = format!("Colonnes ignorées : {}.", imported.ignored.join(", "));
        ui.label(RichText::new(said).size(style::DETAIL).color(style::MUTED));
    }
    if !imported.strays.is_empty() {
        ui.add_space(8.0);
        strays(ui, imported);
    }
}

/// Les lignes qu'aucun post connu n'a reprises.
fn strays(ui: &mut Ui, imported: &Imported) {
    style::heading(ui, "Lignes sans post");
    Grid::new("analyse-lignes-sans-post")
        .num_columns(4)
        .spacing([16.0, 4.0])
        .show(ui, |ui| {
            for stray in imported.strays.iter().take(STRAYS) {
                let muted = |text: String| RichText::new(text).color(style::MUTED);
                ui.label(muted(format!("ligne {}", stray.line)));
                ui.label(shortened(&stray.name)).on_hover_text(&stray.name);
                ui.label(muted(stray.date.clone()));
                let why = if stray.several {
                    "plusieurs posts lui vont"
                } else {
                    "aucun post connu ne lui va"
                };
                ui.label(RichText::new(why).size(style::DETAIL).color(style::MUTED));
                ui.end_row();
            }
        });
    let more = imported.strays.len().saturating_sub(STRAYS);
    if more > 0 {
        let said = format!("… et {more} autres.");
        ui.label(RichText::new(said).size(style::DETAIL).color(style::MUTED));
    }
}

/// `count` et `word`, au pluriel au-delà de un.
fn plural(count: usize, word: &str) -> String {
    let s = if count > 1 { "s" } else { "" };
    format!("{count} {word}{s}")
}

/// Un nom ramené à 60 caractères.
fn shortened(name: &str) -> String {
    if name.chars().count() <= 60 {
        return name.to_owned();
    }
    let kept: String = name.chars().take(59).collect();
    format!("{kept}…")
}
