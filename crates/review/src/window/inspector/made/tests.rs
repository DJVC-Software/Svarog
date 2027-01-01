//! Le rangement des paramètres en groupes.

use serde_json::Value;
use svarog_media::generated::{Param, ParamKind};

use super::groups;

fn param(name: &str, group: Option<&str>) -> Param {
    Param {
        name: name.to_owned(),
        title: name.to_owned(),
        description: String::new(),
        group: group.map(str::to_owned),
        kind: ParamKind::Bool,
        default: Value::Bool(false),
    }
}

#[test]
fn params_are_grouped_in_manifest_order_ungrouped_first() {
    let params = [
        param("titre", Some("Textes")),
        param("fond", Some("Couleurs")),
        param("legende", Some("Textes")),
        param("lisse", None),
    ];
    let grouped: Vec<(Option<&str>, Vec<usize>)> = groups(&params)
        .into_iter()
        .map(|(group, members)| (group, members.into_iter().map(|(rank, _)| rank).collect()))
        .collect();
    let expected = vec![
        (None, vec![3]),
        (Some("Textes"), vec![0, 2]),
        (Some("Couleurs"), vec![1]),
    ];
    assert_eq!(grouped, expected);
}
