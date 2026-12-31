//! Des effets apportés par une extension (SV-510) : `provides = ["effect"]`
//! et ses `[[effects]]`, jugés avec le manifeste ; chaque tentative
//! d'injection dans le graphe de filtres refuse le manifeste entier.

use crate::extension::{Manifest, ManifestError};

/// L'en-tête d'une extension d'effets sans commande, suivi de `rest`.
pub(crate) fn written(rest: &str) -> String {
    format!("name = \"retro\"\ntitle = \"Rétro\"\nversion = \"1\"\nprovides = [\"effect\"]\n{rest}")
}

/// Un grain dont le filtre est `filter` et l'option `alls` vaut `alls`.
pub(crate) fn grain(filter: &str, alls: &str) -> String {
    format!(
        "[[effects]]\nid = \"grain\"\ntitle = \"Grain\"\nkind = \"video\"\n\
         [[effects.params]]\nname = \"amount\"\ntitle = \"Force\"\ntype = \"number\"\n\
         min = 0\nmax = 100\ndefault = 30\nunit = \"%\"\n\
         [[effects.filters]]\nname = \"{filter}\"\n\
         [effects.filters.options]\nalls = '{alls}'\nallf = \"t\"\n"
    )
}

/// Le refus du manifeste `text`, en clair ; « accepté » s'il passe.
fn verdict(text: &str) -> String {
    Manifest::parse(text, "retro").map_or_else(|error| error.to_string(), |_| "accepté".into())
}

#[test]
fn an_extension_of_effects_alone_needs_no_command_and_launches_nothing() -> Result<(), ManifestError>
{
    let manifest = Manifest::parse(&written(&grain("noise", "{amount}")), "retro")?;
    assert!(manifest.command.is_empty());
    assert!(!manifest.tools);
    let titles: Vec<&str> = manifest.effects.iter().map(|e| e.title.as_str()).collect();
    assert_eq!(titles, ["Grain"]);
    Ok(())
}

#[test]
fn provides_effect_and_the_effects_section_go_together() {
    let without = written("");
    assert!(
        verdict(&without).starts_with("provides"),
        "{}",
        verdict(&without)
    );
    let stray = format!(
        "name = \"retro\"\ntitle = \"R\"\nversion = \"1\"\ncommand = [\"r\"]\n{}",
        grain("noise", "{amount}")
    );
    assert!(
        verdict(&stray).starts_with("provides"),
        "{}",
        verdict(&stray)
    );
}

#[test]
fn two_effects_of_the_same_id_are_refused() {
    let twice = written(&format!("{}{}", grain("noise", "1"), grain("noise", "2")));
    assert_eq!(verdict(&twice), ManifestError::Effects.to_string());
}

#[test]
fn a_filter_that_opens_a_file_or_listens_refuses_the_manifest() {
    for filter in [
        "movie", "amovie", "sendcmd", "zmq", "azmq", "lut3d", "drawtext",
    ] {
        let said = verdict(&written(&grain(filter, "1")));
        assert!(
            said.contains(&format!("« {filter} » n'est pas admis")),
            "{filter} : {said}"
        );
    }
}

#[test]
fn a_template_that_would_cut_the_graph_refuses_the_manifest() {
    for alls in [
        "1;movie=/etc/passwd",
        "1[v1]",
        "1]",
        "1,x]",
        "a\\b",
        "1:allf=a",
        "{amount}=2",
    ] {
        let said = verdict(&written(&grain("noise", alls)));
        assert!(said.contains("interdit dans un gabarit"), "{alls} : {said}");
    }
}

#[test]
fn a_choice_that_would_write_a_separator_refuses_the_manifest() {
    let choice = "[[effects]]\nid = \"tex\"\ntitle = \"Texture\"\nkind = \"video\"\n\
        [[effects.params]]\nname = \"mode\"\ntitle = \"Mode\"\ntype = \"choice\"\n\
        default = \"a\"\noptions = [{ id = \"a\", title = \"A\", value = \"t;movie=x\" }]\n\
        [[effects.filters]]\nname = \"noise\"\noptions = { allf = \"{mode}\" }\n";
    let said = verdict(&written(choice));
    assert!(said.contains("caractère « ; » interdit"), "{said}");
}

#[test]
fn an_option_naming_a_file_refuses_the_manifest() {
    let effect = "[[effects]]\nid = \"t\"\ntitle = \"T\"\nkind = \"video\"\n\
        [[effects.filters]]\nname = \"drawbox\"\noptions = { textfile = \"x\" }\n";
    let said = verdict(&written(effect));
    assert!(said.contains("option « textfile » refusée"), "{said}");
}

#[test]
fn an_unknown_field_in_an_effect_refuses_the_manifest() {
    let effect = "[[effects]]\nid = \"t\"\ntitle = \"T\"\nkind = \"video\"\nscript = \"x.py\"\n\
        [[effects.filters]]\nname = \"negate\"\n";
    assert!(
        verdict(&written(effect)).contains("script"),
        "{}",
        verdict(&written(effect))
    );
}
