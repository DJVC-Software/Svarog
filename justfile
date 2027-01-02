# Commandes courantes, identiques en local et en CI (docs/INGENIERIE.md § 5.1).
# Chaque recette écrit sa sortie dans target/ci-logs/ (un journal par commande) en plus du
# terminal : la CI téléverse le même fichier que celui qu'on lit sur son poste.
#
# bash avec pipefail : `cargo … | tee` ne doit jamais masquer un échec.

set shell := ["bash", "-euo", "pipefail", "-c"]
set windows-shell := ["bash", "-euo", "pipefail", "-c"]

logs := "target/ci-logs"

# Où `just app` pose la fenêtre et son serveur, côte à côte (SV-355).
app_dir := "target/app"

# Le suffixe d'un exécutable sur ce poste.
exe := if os() == "windows" { ".exe" } else { "" }

# Les cinq vérifications de la CI, dans l'ordre du plus rapide au plus lent.
check: fmt lint deny machete test doc

fmt:
    @mkdir -p {{logs}}
    cargo fmt --all --check 2>&1 | tee {{logs}}/fmt.log

# La fenêtre de revue (SV-240) ne se compile que sous sa feature `review` :
# sans la seconde ligne, aucune barrière ne compilerait eframe.
lint:
    @mkdir -p {{logs}}
    cargo clippy --workspace --all-targets -- -D warnings 2>&1 | tee {{logs}}/lint.log
    cargo clippy -p svarog-review-app --all-targets --features review -- -D warnings 2>&1 \
        | tee -a {{logs}}/lint.log

deny:
    @mkdir -p {{logs}}
    cargo deny check 2>&1 | tee {{logs}}/deny.log

machete:
    @mkdir -p {{logs}}
    cargo machete 2>&1 | tee {{logs}}/machete.log

# nextest ne compile pas les doctests ; un `compile_fail` (SV-025) n'a que
# `cargo test --doc` pour s'exécuter.
#
# SVAROG_REQUIRE_FFMPEG : un test qui se mesure sur un vrai ffmpeg ne doit
# pas rendre Ok(()) en silence là où l'on croit le mesurer (SV-081,
# crates/render/tests/common/mod.rs). La barrière commence par `just
# fixtures`, qui exige déjà ffmpeg : ici, son absence est une erreur.
#
# La feature `review` : sans elle, le binaire de la fenêtre de revue
# (SV-240) et ses épreuves ne se compilent pas, et il ne serait compilé
# que sous Linux, par `lint`.
test:
    @mkdir -p {{logs}}
    RUST_BACKTRACE=1 SVAROG_REQUIRE_FFMPEG=1 cargo nextest run --workspace \
        --features svarog-review-app/review --profile ci 2>&1 | tee {{logs}}/test.log
    cargo test --workspace --doc 2>&1 | tee {{logs}}/doctest.log

doc:
    @mkdir -p {{logs}}
    RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps 2>&1 | tee {{logs}}/doc.log

bench:
    @mkdir -p {{logs}}
    cargo bench --workspace 2>&1 | tee {{logs}}/bench.log

# Nocturne (docs/INGENIERIE.md § 5.5, SV-016). Les cibles de fuzz arrivent avec
# SV-211 ; d'ici là `fuzz` échoue. `bench` joue les bancs de `timeline`
# (SV-046, résultats dans docs/perf/timeline.md) ; la suite complète arrive
# avec SV-179.

# Dix minutes de fuzz par cible.
fuzz:
    #!/usr/bin/env bash
    set -euo pipefail
    mkdir -p {{logs}}
    # La liste d'abord : un dossier fuzz/ absent est un échec, pas une boucle vide.
    cargo fuzz list | tee {{logs}}/fuzz-list.log
    while read -r target; do
        cargo fuzz run "$target" -- -max_total_time=600 2>&1 | tee "{{logs}}/fuzz-$target.log"
    done < {{logs}}/fuzz-list.log

# Cent mille cas de la propriété globale des invariants de la timeline
# (SV-047), dix fois ce que `test` joue ; `PROPTEST_CASES` est lu par sa
# config, les propriétés par opération gardent leur millier. Profil nextest
# par défaut : `ci` tuerait le test à 120 s, ici seul le palier lent parle.
properties:
    @mkdir -p {{logs}}
    PROPTEST_CASES=100000 cargo nextest run -p svarog-timeline -E 'test(timeline::property)' 2>&1 \
        | tee {{logs}}/properties.log

# Compile-t-on avec les dernières versions compatibles des dépendances ?
update-check:
    #!/usr/bin/env bash
    set -euo pipefail
    mkdir -p {{logs}}
    # L'arbre commité est copié dans un répertoire temporaire : le Cargo.lock du
    # dépôt n'est jamais touché, quoi qu'il arrive.
    tmp="$(mktemp -d)"
    trap 'rm -rf "$tmp"' EXIT
    git archive HEAD | tar -x -C "$tmp"
    (cd "$tmp" && cargo update && cargo build --workspace --all-targets) 2>&1 \
        | tee {{logs}}/update-check.log

# Médias de test générés par ffmpeg (SV-007) ; rien de binaire dans le dépôt.
fixtures:
    @mkdir -p {{logs}}
    scripts/fixtures.sh 2>&1 | tee {{logs}}/fixtures.log

# L'image de la fenêtre sur le projet de test, celle de son panneau
# d'export, celle de l'accueil et celle des sous-titres, sans écran ni
# carte graphique : target/captures/fenetre.png (SV-346),
# target/captures/export.png (SV-352), target/captures/accueil.png
# (SV-355) et accueil-1280.png, accueil-petite.png, accueil-nouveau.png
# (SV-415), accueil-menu.png et menus.png (SV-418),
# target/captures/sous-titres.png (SV-354), et
# target/captures/diffusion-ensemble.png, diffusion-publier.png,
# diffusion-attente.png, diffusion-connexions.png et reglages.png (SV-409), et
# target/captures/bibliotheque.png (SV-390), et
# target/captures/son-du-clip.png (SV-391), et
# target/captures/timeline.png et timeline-seule.png (SV-395), et
# target/captures/raccourcis.png (SV-398), et
# target/captures/selection.png (SV-399), et target/captures/fondu.png
# (SV-400), et target/captures/transformation.png (SV-396), et
# target/captures/couleur.png (SV-397), et target/captures/poignees.png
# (SV-402), et target/captures/pistes.png (SV-401), et
# target/captures/glisse-selection.png (SV-404), et
# target/captures/extensions-reglages.png (SV-407), et
# target/captures/extensions-panneau.png (SV-408, python3 et le SDK MCP), et
# target/captures/mixage.png (SV-413), et target/captures/effets-son.png
# (SV-414), et
# target/captures/images-cles.png et images-cles-sur-cle.png (SV-422), et
# target/captures/diffusion-graphiques.png, diffusion-graphiques-bas.png et
# diffusion-graphiques-comptes.png, chacune aussi en -1280 (SV-425), et
# target/captures/diffusion-analyse.png, diffusion-analyse-creneaux.png,
# diffusion-analyse-post.png et diffusion-analyse-etiquettes.png, chacune
# aussi en -1280, et le rapport target/captures/rapport-analyse.md (SV-437), et
# target/captures/titre-style.png et titre-style-1280.png (SV-423), et
# target/captures/sous-titres-style.png (SV-424), et
# target/captures/temps-forts.png (SV-432), et
# target/captures/mouvement.png et punch-export.png (SV-431), et
# target/captures/textes.png (SV-426), et
# target/captures/animation.png (SV-427), et
# target/captures/temps.png et temps-menu.png (SV-428), et
# target/captures/silences-proposees.png et silences-coupees.png (SV-429), et
# target/captures/transitions.png, transitions-1280.png et
# transitions-menu.png (SV-444), et
# target/captures/export-reseaux.png et export-reseaux-refus.png (SV-445), et
# target/captures/publier-menu.png, publier-moniteur.png et
# publier-chapitres.png (SV-448), et
# target/captures/effets.png (SV-446), et
# target/captures/masque.png (SV-447), et
# target/captures/controle.png et controle-1280.png (SV-450), les conseils
# avant de publier sous les alertes (SV-439), et
# target/captures/aimant.png (SV-452), et
# target/captures/diffusion-analyse-export.png et
# diffusion-analyse-post-export.png, chacune aussi en -1280 (SV-440), et
# target/captures/fenetres-principale.png et fenetre-moniteur.png (SV-456), et
# target/captures/diffusion-ensemble-demarrage.png et
# diffusion-analyse-previsions.png, chacune aussi en -1280 (SV-459), et
# target/captures/moniteur-detache.png et inspecteur-masque.png, chacune
# aussi en -1280 (SV-467), et
# target/captures/diffusion-ensemble-rupture.png et
# diffusion-analyse-ruptures.png, chacune aussi en -1280 (SV-461), et
# target/captures/export-master.png (SV-475), et
# target/captures/bibliotheque-bruitages.png (SV-476), et
# target/captures/controle-prevision.png, controle-prevision-1280.png et
# controle-prevision-silence.png (SV-463), et
# target/captures/sous-titres-direct.png (SV-479), et
# target/captures/generer.png et generer-voix.png (SV-472), et
# target/captures/diffusion-analyse-accroche.png et
# diffusion-analyse-accroche-1280.png (SV-460), et
# target/captures/lecture-boucle.png et lecture-arriere.png (SV-481), et
# target/captures/ecrire.png et ecrire-style.png (SV-473), et
# target/captures/diffusion-analyse-essais.png et
# diffusion-analyse-essais-declare.png, chacune aussi en -1280 (SV-462), et
# target/captures/roll.png et curseurs.png (SV-482), et curseurs-1280.png
# (SV-466), et
# target/captures/diffusion-analyse-decrochages.png et
# diffusion-analyse-post-courbe.png, chacune aussi en -1280, et
# target/captures/timeline-retention.png (SV-464), et
# target/captures/export-sans-musique.png (SV-484), et
# target/captures/bibliotheque-dossier.png (SV-489), et
# target/captures/piste-guide.png (SV-485), et
# target/captures/export-couverture.png, export-couverture-fini.png et
# couverture.png (SV-488), et
# target/captures/sujet.png (SV-486), et
# target/captures/reglages-comptes.png (SV-495, SV-497, SV-496), et
# target/captures/controle-originalite.png (SV-439), et
# target/captures/connexions-reseaux.png (SV-497, services SV-496), et
# target/captures/extensions-recharger.png, connecteur-extension.png et
# connecteur-extension-connexions.png, extensions-onglet-blocs.png et
# extensions-onglet-blocs-1280.png (SV-498, onglets en lignes égales SV-506), et
# target/captures/effets-extension.png et effets-extension-1280.png (SV-510).
# target/captures/extensions-gestionnaire.png, extensions-gestionnaire-1280.png,
# extensions-activer.png, extensions-remplacer.png et extensions-desinstaller.png
# (SV-511, la ligne de Graphes SV-518), et target/captures/media-genere.png,
# media-genere-en-cours.png et media-genere-menu.png (SV-513), et
# target/captures/stabilisation-en-cours.png, stabilisation.png et
# stabilisation-1280.png (SV-522).
# target/captures/fusion-menu.png, fusion.png et fusion-1280.png (SV-521).
# target/captures/extensions-catalogue.png et extensions-catalogue-bas.png
# (SV-529), le catalogue servi par un serveur local.
# target/captures/imbrique-en-cours.png et imbrique.png (SV-525), et
# bloc-ouvert.png (SV-526).
# target/captures/paquet-suivi.png et paquet-suivi-1280.png (SV-545, OpenCV).
# target/captures/studio-son.png et studio-son-1280.png (SV-548).
# target/captures/formulaire-extension.png et formulaire-extension-1280.png (SV-549).
# target/captures/liste-effets.png et liste-effets-1280.png (SV-550).
# target/captures/liste-formes.png et liste-formes-1280.png (SV-553).
# target/captures/transitions-paquet.png, -liste.png et -1280.png (SV-552).
capture: fixtures
    @mkdir -p {{logs}}
    SVAROG_REQUIRE_FFMPEG=1 cargo nextest run -p svarog-mcp-server --test review --no-fail-fast \
        --run-ignored only \
        -E 'test(the_window_on_the_test_montage_is_written_as_a_picture) | test(the_export_panel_is_written_as_a_picture) | test(the_welcome_is_written_as_a_picture) | test(the_edit_menu_is_written_as_a_picture) | test(the_subtitles_are_written_as_a_picture) | test(the_broadcast_settings_and_converter_tabs_are_written_as_pictures) | test(the_library_is_written_as_a_picture) | test(the_clip_sound_is_written_as_a_picture) | test(the_timeline_is_written_as_a_picture) | test(the_timeline_alone_is_written_as_a_picture) | test(the_shortcut_help_is_written_as_a_picture) | test(the_selection_and_its_menu_are_written_as_a_picture) | test(the_fade_entries_of_the_menu_are_written_as_a_picture) | test(the_clip_transform_is_written_as_a_picture) | test(the_clip_color_is_written_as_a_picture) | test(the_monitor_handles_are_written_as_a_picture) | test(the_stacked_video_tracks_are_written_as_a_picture) | test(the_selection_dragged_together_is_written_as_a_picture) | test(the_extensions_settings_are_written_as_a_picture) | test(the_extensions_tab_is_written_as_a_picture) | test(the_mix_is_written_as_a_picture) | test(the_clip_sound_effects_are_written_as_a_picture) | test(the_keyframes_mid_animation_are_written_as_a_picture) | test(the_keyframes_on_a_key_are_written_as_a_picture) | test(the_overview_charts_are_written_as_pictures) | test(the_analysis_is_written_as_pictures) | test(the_title_style_is_written_as_a_picture) | test(the_subtitle_style_is_written_as_a_picture) | test(the_bars_of_a_music_are_written_as_a_picture) | test(the_camera_moves_are_written_as_pictures) | test(the_text_panel_is_written_as_a_picture) | test(the_animation_card_is_written_as_a_picture) | test(the_clip_timing_is_written_as_pictures) | test(the_proposed_silences_are_written_as_pictures) | test(the_transitions_panel_is_written_as_pictures) | test(the_cut_menu_is_written_as_a_picture) | test(the_network_export_is_written_as_pictures) | test(the_image_and_chapters_entries_are_written_as_pictures) | test(the_clip_picture_effects_are_written_as_a_picture) | test(the_clip_key_and_mask_are_written_as_a_picture) | test(the_mix_check_is_written_as_pictures) | test(the_drag_snapped_to_the_beats_is_written_as_a_picture) | test(the_network_exports_are_written_as_pictures) | test(the_detached_windows_are_written_as_pictures) | test(the_montage_menu_and_points_are_written_as_a_picture) | test(the_master_card_is_written_as_a_picture) | test(the_sound_effects_are_written_as_a_picture) | test(the_draft_forecast_is_written_as_pictures) | test(the_live_subtitles_are_written_as_a_picture) | test(the_generate_tab_is_written_as_pictures) | test(the_loop_and_the_speed_are_written_as_pictures) | test(the_writing_in_the_generate_tab_is_written_as_pictures) | test(the_trials_are_written_as_pictures) | test(the_roll_and_its_bubble_are_written_as_a_picture) | test(the_inspector_gauges_are_written_as_a_picture) | test(the_drops_are_written_as_pictures) | test(the_retention_band_is_written_as_a_picture) | test(the_export_without_music_is_written_as_a_picture) | test(the_shelved_folder_is_written_as_a_picture) | test(the_guide_track_is_written_as_a_picture) | test(the_cover_card_is_written_as_pictures) | test(the_lifted_subtitle_is_written_as_a_picture) | test(the_subject_follow_is_written_as_pictures) | test(the_accounts_settings_are_written_as_a_picture) | test(the_provenance_tips_are_written_as_a_picture) | test(the_network_connections_are_written_as_a_picture) | test(the_extension_connector_is_written_as_pictures) | test(the_extension_tab_of_blocks_is_written_as_pictures) | test(the_extension_manager_is_written_as_pictures) | test(the_package_catalogue_is_written_as_pictures) | test(the_extension_effects_card_is_written_as_pictures) | test(the_generated_media_card_is_written_as_pictures) | test(the_stabilization_card_is_written_as_pictures) | test(the_fusion_menu_is_written_as_pictures) | test(the_nested_block_is_written_as_pictures) | test(the_multicam_package_tab_is_written_as_pictures) | test(the_titles_card_is_written_as_a_picture) | test(the_voice_package_card_is_written_as_pictures) | test(the_grading_card_is_written_as_pictures) | test(the_subject_package_is_written_as_pictures) | test(the_sound_studio_card_is_written_as_pictures) | test(the_extension_tool_form_is_written_as_pictures) | test(the_effect_list_is_written_as_pictures) | test(the_shape_list_is_written_as_pictures) | test(the_transition_package_is_written_as_pictures)' \
        2>&1 | tee {{logs}}/capture.log

# Le catalogue des paquets (SV-529) : une archive `.tar.gz` par exemple
# d'extension dans target/paquets/, et l'index, empreintes calculées, copié
# dans packages/index.json pour être commité. Rien n'est publié : les
# archives se joignent ensuite à la main aux versions `paquet-<nom>-<version>`
# du dépôt public.
paquets:
    @mkdir -p {{logs}}
    cargo run -p svarog-review --example paquets -- examples/extensions \
        packages/sources.toml "${CARGO_TARGET_DIR:-target}/paquets" 2>&1 | tee {{logs}}/paquets.log
    cp "${CARGO_TARGET_DIR:-target}/paquets/index.json" packages/index.json

# La fenêtre et son serveur, construits en release et posés côte à côte
# dans target/app : lancée sans argument, la fenêtre y trouve son serveur
# sans aucune variable (SV-355). Les binaires sont pris là où cargo les
# écrit, `CARGO_TARGET_DIR` compris. Le serveur transcrit : whisper.cpp y
# est compilé (SV-451), ce qui demande CMake et libclang.
app:
    @mkdir -p {{logs}} {{app_dir}}
    cargo build --release -p svarog-review-app -p svarog-mcp-server \
        --features svarog-review-app/review,svarog-mcp-server/whisper 2>&1 | tee {{logs}}/app.log
    cp "${CARGO_TARGET_DIR:-target}/release/svarog-review{{exe}}" \
        "${CARGO_TARGET_DIR:-target}/release/svarog-mcp{{exe}}" {{app_dir}}/
    ls -l {{app_dir}} | tee -a {{logs}}/app.log

# Svarog dans le menu des applications, sans droits d'administrateur :
# `svarog`, un `.svarog` et le lien `svarog://ouvrir` ouvrent la fenêtre
# (SV-368).
install-linux:
    scripts/install-linux.sh

# Windows en mingw et macOS sans le SDK d'Apple, depuis Linux : un `check`
# et clippy, pas un build. macOS ne se lie pas sans le SDK ; ring et blake3
# y compilent du C, d'où clang, des en-têtes de remplacement
# (scripts/cross/macos-sans-sdk) et blake3 sans son C, valables pour ce
# check seulement. Clippy parce que des `cfg(unix)` laissent du code mort
# ailleurs. Détails : docs/plateformes.md (SV-508).
#
# Le code compile-t-il pour Windows et macOS ?
check-cross:
    #!/usr/bin/env bash
    set -euo pipefail
    mkdir -p {{logs}}
    rustup target add x86_64-pc-windows-gnu aarch64-apple-darwin x86_64-apple-darwin
    features=(--workspace --all-targets --features svarog-review-app/review)
    cargo clippy "${features[@]}" --target x86_64-pc-windows-gnu -- -D warnings 2>&1 \
        | tee {{logs}}/cross-windows-gnu.log
    flags="-ffreestanding -nostdinc -isystem $(clang -print-resource-dir)/include"
    flags="$flags -isystem $PWD/scripts/cross/macos-sans-sdk"
    for target in aarch64-apple-darwin x86_64-apple-darwin; do
        env "CC_${target//-/_}=clang" "CFLAGS_${target//-/_}=$flags" CARGO_FEATURE_PURE=1 \
            cargo clippy "${features[@]}" --target "$target" -- -D warnings 2>&1 \
            | tee "{{logs}}/cross-$target.log"
    done

clean-logs:
    rm -rf {{logs}}
