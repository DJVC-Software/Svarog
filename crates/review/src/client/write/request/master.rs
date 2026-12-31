//! Le master que la carte règle (SV-475) : un seul `audio_edit` d'op
//! `master_set`, qui l'écrit entier — un champ tu n'a pas de cible.

use rmcp::model::{CallToolRequestParams, JsonObject};
use serde_json::Value;
use svarog_timeline::Master;

/// `audio_edit` `master_set` de `master`, en LUFS et en dBTP.
pub(super) fn mastered(master: Master) -> CallToolRequestParams {
    let mut arguments = JsonObject::new();
    arguments.insert("op".to_owned(), Value::from("master_set"));
    let decimal = |tenths: i32| Value::from(f64::from(tenths) / 10.0);
    if let Some(lufs) = master.lufs() {
        arguments.insert("lufs".to_owned(), decimal(lufs));
    }
    if let Some(peak) = master.true_peak() {
        arguments.insert("true_peak".to_owned(), decimal(peak));
    }
    CallToolRequestParams::new("audio_edit").with_arguments(arguments)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_master_is_written_in_lufs_and_dbtp_and_an_absent_target_is_silent()
    -> Result<(), svarog_timeline::MasterError> {
        let call = mastered(Master::new(Some(-140), None)?);
        assert_eq!(call.name, "audio_edit");
        assert_eq!(
            call.arguments,
            json!({ "op": "master_set", "lufs": -14.0 })
                .as_object()
                .cloned()
        );
        Ok(())
    }
}
