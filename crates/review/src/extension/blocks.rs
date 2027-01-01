//! Les blocs dont une extension remplit son onglet ou sa carte (SV-498) :
//! du texte, un tableau, un graphique, des boutons qui appellent ses
//! outils, des vignettes de clips (SV-536). L'outil `panel_render` les
//! rend ; ils sont lus ici, à la frontière, et seule la fenêtre les
//! dessine, dans son style.
//!
//! **Rien d'autre n'entre** : un type de bloc inconnu, un champ en trop ou
//! une borne passée refusent la réponse entière, et la fenêtre dit
//! pourquoi à la place du panneau. Aucun code, aucune image venue de
//! l'extension, aucune adresse n'arrive dans la fenêtre : une vignette
//! n'est que le nom d'un clip que la fenêtre connaît déjà (ADR 0024).

mod frames;

use serde::Deserialize;
use serde_json::{Map, Value};

pub use frames::Frame;
use frames::WrittenFrame;

/// L'outil qui rend les blocs, appelé à l'ouverture, après chaque bouton
/// et sur Actualiser.
pub const RENDER: &str = "panel_render";

/// Le plus de blocs admis dans une réponse.
const BLOCKS_MAX: usize = 64;
/// Le plus long texte admis.
const TEXT_MAX: usize = 2_000;
/// Le plus long libellé, titre ou cellule admis.
const LABEL_MAX: usize = 200;
/// Le plus de colonnes, puis de lignes, d'un tableau.
const COLUMNS_MAX: usize = 8;
const ROWS_MAX: usize = 200;
/// Le plus de points d'un graphique.
const POINTS_MAX: usize = 120;
/// Le plus de boutons d'une rangée.
const BUTTONS_MAX: usize = 6;

/// Un bloc, validé.
#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    /// Un texte, dans l'un des styles de la fenêtre.
    Text {
        /// Le texte, sans mise en forme.
        text: String,
        /// Son style.
        tone: Tone,
    },
    /// Un tableau : ses colonnes, puis ses lignes, autant de cellules
    /// chacune, écrites par l'extension.
    Table {
        /// Les titres des colonnes.
        columns: Vec<String>,
        /// Les lignes.
        rows: Vec<Vec<String>>,
    },
    /// Un graphique d'une série.
    Chart(Chart),
    /// Une rangée de boutons.
    Buttons(Vec<Action>),
    /// Des vignettes de clips, chacune un bouton (SV-536) ; une seule
    /// rangée par panneau, ses touches n'étant qu'à elle.
    Frames(Vec<Frame>),
}

/// Le style d'un texte : ceux du guide de design, rien d'autre.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    /// Le titre d'une section : 13, fort.
    Title,
    /// Le texte courant.
    #[default]
    Body,
    /// Le détail, en retrait.
    Detail,
    /// Un constat, en orange.
    Told,
}

/// La forme d'un graphique.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    /// Une barre par point, de la plus forte à la plus faible.
    Bars,
    /// Une courbe, les points dans l'ordre.
    Line,
}

/// Un graphique, validé.
#[derive(Clone, Debug, PartialEq)]
pub struct Chart {
    /// Sa forme.
    pub shape: Shape,
    /// Son titre ; vide s'il n'en a pas.
    pub title: String,
    /// L'unité de ses valeurs (« s », « vues ») ; vide s'il n'en a pas.
    pub unit: String,
    /// Ses points : un libellé, une valeur finie.
    pub points: Vec<(String, f64)>,
}

/// Un bouton : son libellé, l'outil de l'extension qu'il appelle et ses
/// arguments.
#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    /// Le libellé.
    pub label: String,
    /// L'outil appelé.
    pub tool: String,
    /// Ses arguments ; l'objet `svarog` s'y ajoute à l'appel.
    pub arguments: Map<String, Value>,
    /// Vrai pour l'action principale, en vert ; une seule par panneau.
    pub primary: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenPanel {
    blocks: Vec<Written>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
enum Written {
    Text {
        text: String,
        #[serde(default)]
        style: Tone,
    },
    Table {
        columns: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    Chart {
        shape: Shape,
        #[serde(default)]
        title: String,
        #[serde(default)]
        unit: String,
        points: Vec<WrittenPoint>,
    },
    Buttons {
        buttons: Vec<WrittenAction>,
    },
    Frames {
        frames: Vec<WrittenFrame>,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenPoint {
    label: String,
    value: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WrittenAction {
    label: String,
    tool: String,
    #[serde(default)]
    arguments: Map<String, Value>,
    #[serde(default)]
    primary: bool,
}

/// Les blocs que `value` porte, `{"blocks": [...]}`.
///
/// # Errors
///
/// La première règle enfreinte, dite en une phrase pour la fenêtre.
pub fn read(value: Value) -> Result<Vec<Block>, String> {
    let panel: WrittenPanel =
        serde_json::from_value(value).map_err(|error| format!("blocs illisibles : {error}"))?;
    if panel.blocks.len() > BLOCKS_MAX {
        return Err(format!("plus de {BLOCKS_MAX} blocs"));
    }
    let rows = panel
        .blocks
        .iter()
        .filter(|block| matches!(block, Written::Frames { .. }));
    if rows.count() > 1 {
        return Err("plus d'un bloc de vignettes".into());
    }
    panel
        .blocks
        .into_iter()
        .enumerate()
        .map(|(index, written)| judge(written).map_err(|why| format!("bloc {}: {why}", index + 1)))
        .collect()
}

/// Le bloc `written`, s'il tient dans ses bornes.
fn judge(written: Written) -> Result<Block, String> {
    match written {
        Written::Text { text, style } => {
            bounded(&text, TEXT_MAX, "texte")?;
            Ok(Block::Text { text, tone: style })
        }
        Written::Table { columns, rows } => table(columns, rows),
        Written::Chart {
            shape,
            title,
            unit,
            points,
        } => {
            bounded(&title, LABEL_MAX, "titre")?;
            bounded(&unit, LABEL_MAX, "unité")?;
            chart(Chart {
                shape,
                title,
                unit,
                points: points
                    .into_iter()
                    .map(|point| (point.label, point.value))
                    .collect(),
            })
        }
        Written::Buttons { buttons } => actions(buttons),
        Written::Frames { frames } => frames::read(frames).map(Block::Frames),
    }
}

fn table(columns: Vec<String>, rows: Vec<Vec<String>>) -> Result<Block, String> {
    if columns.is_empty() || columns.len() > COLUMNS_MAX {
        return Err(format!("de 1 à {COLUMNS_MAX} colonnes"));
    }
    if rows.len() > ROWS_MAX {
        return Err(format!("plus de {ROWS_MAX} lignes"));
    }
    if rows.iter().any(|row| row.len() != columns.len()) {
        return Err("une ligne n'a pas une cellule par colonne".into());
    }
    for cell in columns.iter().chain(rows.iter().flatten()) {
        bounded(cell, LABEL_MAX, "cellule")?;
    }
    Ok(Block::Table { columns, rows })
}

fn chart(chart: Chart) -> Result<Block, String> {
    if chart.points.is_empty() || chart.points.len() > POINTS_MAX {
        return Err(format!("de 1 à {POINTS_MAX} points"));
    }
    for (label, value) in &chart.points {
        bounded(label, LABEL_MAX, "libellé")?;
        if !value.is_finite() {
            return Err("une valeur n'est pas un nombre fini".into());
        }
    }
    Ok(Block::Chart(chart))
}

fn actions(buttons: Vec<WrittenAction>) -> Result<Block, String> {
    if buttons.is_empty() || buttons.len() > BUTTONS_MAX {
        return Err(format!("de 1 à {BUTTONS_MAX} boutons"));
    }
    let mut actions = Vec::with_capacity(buttons.len());
    for button in buttons {
        bounded(&button.label, LABEL_MAX, "libellé")?;
        bounded(&button.tool, LABEL_MAX, "outil")?;
        if button.label.trim().is_empty() || button.tool.is_empty() {
            return Err("un bouton sans libellé ou sans outil".into());
        }
        actions.push(Action {
            label: button.label,
            tool: button.tool,
            arguments: button.arguments,
            primary: button.primary,
        });
    }
    Ok(Block::Buttons(actions))
}

/// `value`, s'il ne passe pas `max` caractères.
fn bounded(value: &str, max: usize, what: &str) -> Result<(), String> {
    if value.chars().count() > max {
        return Err(format!("{what} de plus de {max} caractères"));
    }
    Ok(())
}
