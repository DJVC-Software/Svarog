//! Les effets de l'image d'un clip par `set_clip { effects }` (SV-446) :
//! dans l'objet des effets du son, un pas à part, relus par la page avec
//! leurs affichages ; la LUT jugée avant la commande, sous les racines.

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use svarog_timeline::{EditKind, Editor, MediaCatalog};

use super::super::lut;
use super::super::params::{Edit, EditParams};
use super::super::report::{Done, report};
use super::{TestResult, apply, cut, edit, editing, first_clip, page, refusal};
use crate::error::ToolError;
use crate::roots::Roots;
use crate::testing::Workspace;

/// Une LUT identité de côté 2.
const IDENTITY: &str = "LUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n";

/// Un dossier déclaré racine, qui porte `good.cube` et `bad.cube`.
struct Looks {
    _workspace: Workspace,
    dir: PathBuf,
    roots: Roots,
}

impl Looks {
    fn new() -> Result<Self, Box<dyn StdError>> {
        let workspace = Workspace::new()?;
        let dir = workspace.path().join("looks");
        fs::create_dir_all(&dir)?;
        fs::write(dir.join("good.cube"), IDENTITY)?;
        fs::write(dir.join("bad.cube"), "LUT_3D_SIZE 2\n0 0 0\n")?;
        let roots = Roots::declare(std::slice::from_ref(&dir))?;
        Ok(Self {
            _workspace: workspace,
            dir,
            roots,
        })
    }

    /// Le chemin de `name` sous la racine, en texte.
    fn path(&self, name: &str) -> String {
        self.dir.join(name).to_string_lossy().into_owned()
    }

    /// `arguments` joué comme `timeline_edit` le joue : la LUT jugée,
    /// puis la commande.
    fn play(
        &self,
        editor: &mut Editor,
        catalog: &MediaCatalog,
        arguments: Value,
    ) -> Result<Result<Value, ToolError>, Box<dyn StdError>> {
        let params: EditParams = serde_json::from_value(arguments)?;
        let checked = params
            .edit()
            .and_then(|edit| lut::checked(edit, &self.roots));
        let op = match checked {
            Ok(Edit::One(op)) => op,
            Ok(Edit::Batch(_)) => return Err("un lot".into()),
            Err(refused) => return Ok(Err(refused)),
        };
        let created = apply(editor, catalog, op)?;
        Ok(Ok(report(&Done::new(created, editor))))
    }
}

/// Les effets du premier clip, tels que la page les rend.
fn effects(editor: &Editor) -> Result<Value, Box<dyn StdError>> {
    Ok(page(editor)?["clips"][0]["effects"].clone())
}

/// Tue : un effet du son effacé par ceux de l'image, une image clé sans
/// affichage, ou l'image écrite en plusieurs pas, ou nommée d'un autre
/// mot.
#[test]
fn picture_effects_join_the_sound_ones_and_are_one_step() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?.to_string();
    let warm = json!({ "op": "set_clip", "clip_id": clip, "effects": { "low": 6 } });
    edit(&mut editor, &catalog, warm)?;
    let rank = editor.history_position();
    let blur = json!({ "keys": [{ "at": "0", "value": 0 }, { "at": "1.5", "value": 80 }] });
    let looked = json!({ "op": "set_clip", "clip_id": clip,
        "effects": { "blur": blur, "grain": 20 } });
    edit(&mut editor, &catalog, looked)?;
    assert_eq!(editor.history_position(), rank + 1);
    let read = effects(&editor)?;
    assert_eq!(read["low"], json!(6), "{read}");
    assert_eq!(read["grain"], json!(20));
    assert_eq!(read["blur"]["keys"][1]["at"], json!("3/2"));
    assert_eq!(read["blur"]["keys"][1]["at_display"], json!("00:00:01.500"));
    assert!(read.get("vignette").is_none(), "un effet nul se tait");
    assert_eq!(editor.undo()?, EditKind::SetVideoEffects);
    let undone = effects(&editor)?;
    assert_eq!(undone["low"], json!(6));
    assert!(undone.get("blur").is_none() && undone.get("grain").is_none());
    Ok(())
}

/// Tue : le son et l'image écrits en deux pas d'un appel, une force hors
/// bornes prise telle quelle, ou nommée sans son objet.
#[test]
fn the_boundary_refuses_sound_and_picture_together_and_a_bound() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?.to_string();
    let both = json!({ "op": "set_clip", "clip_id": clip, "effects": { "low": 6, "blur": 10 } });
    assert_eq!(
        refusal(&mut editor, &catalog, both)?.code,
        "exclusive_params"
    );
    let beyond = json!({ "op": "set_clip", "clip_id": clip, "effects": { "vignette": 101 } });
    let refused = refusal(&mut editor, &catalog, beyond)?;
    assert_eq!(refused.code, "invalid_params");
    let parameter = refused.details.map(|details| details["parameter"].clone());
    assert_eq!(parameter, Some(json!("effects.vignette")));
    assert!(page(&editor)?["clips"][0].get("effects").is_none());
    Ok(())
}

/// Tue : une LUT écrite sans être lue, ou dont la force se perd ; `null`
/// qui ne la retirerait pas.
#[test]
fn a_well_formed_lut_is_written_with_its_strength_and_null_removes_it() -> TestResult {
    let looks = Looks::new()?;
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?.to_string();
    let path = looks.path("good.cube");
    let set = json!({ "op": "set_clip", "clip_id": clip,
        "effects": { "lut": { "path": path, "strength": 40 } } });
    looks
        .play(&mut editor, &catalog, set)?
        .map_err(|why| why.message)?;
    assert_eq!(
        effects(&editor)?["lut"],
        json!({ "path": path, "strength": 40 })
    );
    let removed = json!({ "op": "set_clip", "clip_id": clip, "effects": { "lut": null } });
    looks
        .play(&mut editor, &catalog, removed)?
        .map_err(|why| why.message)?;
    assert!(page(&editor)?["clips"][0].get("effects").is_none());
    Ok(())
}

/// Tue : une LUT absente ou mal formée écrite quand même, ou refusée sans
/// dire laquelle ; une LUT hors des racines lue.
#[test]
fn a_missing_or_malformed_lut_is_refused_with_its_path() -> TestResult {
    let looks = Looks::new()?;
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?.to_string();
    for name in ["bad.cube", "absente.cube"] {
        let path = looks.path(name);
        let call = json!({ "op": "set_clip", "clip_id": clip,
            "effects": { "lut": { "path": path } } });
        let Err(refused) = looks.play(&mut editor, &catalog, call)? else {
            return Err(format!("{name} acceptée").into());
        };
        assert_eq!(refused.code, "invalid_params", "{name}");
        assert!(refused.message.contains(&path), "{}", refused.message);
    }
    let outside = Path::new("/etc/hors.cube").to_string_lossy().into_owned();
    let call = json!({ "op": "set_clip", "clip_id": clip,
        "effects": { "lut": { "path": outside } } });
    let Err(refused) = looks.play(&mut editor, &catalog, call)? else {
        return Err("hors des racines, acceptée".into());
    };
    assert_eq!(refused.code, "path_outside_roots");
    assert!(page(&editor)?["clips"][0].get("effects").is_none());
    Ok(())
}
