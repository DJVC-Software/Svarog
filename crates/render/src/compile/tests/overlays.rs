//! L'ordre de ce que le compilateur pose sur l'image montée, après
//! `concat` : les calques texte (SV-076) puis les sous-titres incrustés
//! (SV-077). Cet ordre est celui des plans à l'écran. Le graphe complet,
//! lui, est fixé par l'instantané de `tests.rs`.

use super::*;

#[test]
fn burnt_in_subtitles_come_between_concat_and_the_video_output() -> TestResult {
    let timeline = fixtures::simple_cut()?;
    let files = Files::of(&timeline)?;
    let graph = compile(&timeline, files.assets(), None, Some(Path::new("sr.ass")))?;
    graph.validate()?;
    let text = lines(&graph);
    assert!(
        text.contains(concat!(
            "[v8][v15]concat=n=2:v=1:a=0[v17];\n",
            // Le nœud de grille (SV-283, `compile/concat.rs`) s'écrit
            // entre la suite et ce qui se pose par-dessus.
            r"[v17]setpts=expr=if(N\,max(PTS\,PREV_OUTPTS+(1/25)/TB)\,PTS)[v16];",
            "\n[v16]subtitles=filename=sr.ass:fontsdir=sr.fonts[v1]"
        )),
        "sans sous-titres, la suite écrit [v1] elle-même (instantané) : {text}"
    );
    Ok(())
}

#[test]
fn a_text_layer_is_drawn_after_concat_and_under_the_burnt_in_subtitles() -> TestResult {
    let timeline = fixtures::with_text_layers()?;
    let files = Files::of(&timeline)?;
    let graph = compile(&timeline, files.assets(), None, Some(Path::new("sr.ass")))?;
    graph.validate()?;
    let chain: Vec<&str> = graph
        .nodes
        .iter()
        .skip_while(|node| node.name != "concat")
        .map(|node| node.name.as_str())
        .collect();
    assert_eq!(
        chain,
        // Le `setpts` est celui de la suite (SV-283,
        // `compile/concat.rs`), non un calque : ce qui se pose sur
        // l'image commence après lui.
        [
            "concat",
            "setpts",
            "drawtext",
            "drawtext",
            "subtitles",
            "anullsrc"
        ]
    );
    Ok(())
}
