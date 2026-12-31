//! Les groupes de liens, écrits en liste : chaque groupe avec son
//! identifiant et ses membres, par identifiant de groupe croissant.
//!
//! L'index inverse ne s'écrit pas — il se déduit des groupes — et la liste
//! se relit par [`Links::insert`], qui refuse un identifiant porté deux
//! fois et un clip dans deux groupes : un fichier n'a pas plus de droits
//! qu'une opération. Que chaque membre soit posé, chacun sur sa piste, se
//! prouve ensuite sur la timeline entière (`timeline/serialize.rs`).

use crate::error::Error;
use crate::timeline::links::group::{LinkGroup, Links};

impl From<Links> for Vec<LinkGroup> {
    fn from(links: Links) -> Self {
        links.into_sorted().collect()
    }
}

impl TryFrom<Vec<LinkGroup>> for Links {
    type Error = Error;

    fn try_from(groups: Vec<LinkGroup>) -> Result<Self, Error> {
        let mut links = Self::default();
        for group in groups {
            links.insert(group)?;
        }
        Ok(links)
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use crate::ids::{ClipId, IdGen, LinkGroupId};

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// Message de refus du JSON, ou le JSON lui-même s'il passe.
    fn refused<T: for<'de> serde::Deserialize<'de>>(json: &str) -> String {
        match serde_json::from_str::<T>(json) {
            Ok(_) => format!("{json} accepté"),
            Err(error) => error.to_string(),
        }
    }

    #[test]
    fn links_are_written_as_their_sorted_list_and_round_trip() -> TestResult {
        let mut ids = IdGen::new();
        let clips: Vec<ClipId> = (0..4).map(|_| ids.fresh()).collect::<Result<_, _>>()?;
        let late: LinkGroupId = ids.fresh()?;
        let early: LinkGroupId = ids.fresh()?;
        let mut links = Links::default();
        links.insert(LinkGroup::new(late, [clips[3], clips[2]].into()))?;
        links.insert(LinkGroup::new(early, [clips[0], clips[1]].into()))?;
        let json = serde_json::to_string(&links)?;
        assert_eq!(
            json, r#"[{"id":4,"members":[2,3]},{"id":5,"members":[0,1]}]"#,
            "par identifiant de groupe, puis de membre"
        );
        assert_eq!(serde_json::from_str::<Links>(&json)?, links);
        Ok(())
    }

    #[test]
    fn json_refuses_a_lone_member_a_twin_group_a_clip_linked_twice_and_an_unknown_field() {
        assert_eq!(
            refused::<Links>(r#"[{"id":4,"members":[2]}]"#),
            "lien de 1 clip(s) : au moins deux"
        );
        assert_eq!(
            refused::<Links>(r#"[{"id":4,"members":[2,2]}]"#),
            "lien de 1 clip(s) : au moins deux",
            "un identifiant répété compte pour un membre"
        );
        assert_eq!(
            refused::<Links>(r#"[{"id":4,"members":[2,3]},{"id":4,"members":[0,1]}]"#),
            "groupe de liens LinkGroupId(4) déjà présent"
        );
        assert_eq!(
            refused::<Links>(r#"[{"id":4,"members":[2,3]},{"id":5,"members":[3,1]}]"#),
            "clip ClipId(3) déjà lié dans le groupe LinkGroupId(4)"
        );
        assert!(
            refused::<Links>(r#"[{"id":4,"members":[2,3],"name":"x"}]"#)
                .starts_with("unknown field `name`")
        );
    }
}
