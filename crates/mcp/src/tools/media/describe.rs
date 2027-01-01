//! Les descriptions publiées des outils `media_import`, `media_list` et
//! `media_info` : ce que l'agent lit à chaque `tools/list`.

// Les descriptions sont en français, comme celles des champs, que la doc
// rustdoc donne : l'agent lit un seul schéma, pas deux langues.
pub(super) const IMPORT_DESCRIPTION: &str = "Importe un fichier dans le projet ouvert : le sonde, \
    l'identifie par son contenu, l'inscrit à l'index, et produit son proxy de travail et sa \
    vignette. Une suite d'images (rendu Blender) s'importe comme une vidéo, sans encodage \
    préalable : path = son motif …/frames/%05d.png ou son dossier, frame_rate sa cadence \
    (celle de la timeline par défaut) ; une image manquante est refusée (sequence_gap). Le même contenu importé deux fois garde son identifiant et n'est pas réencodé. \
    Rend media_id et info — durée exacte et lisible, flux, dimensions, cadence — : media_info \
    est inutile juste après. Pour poser le fichier, timeline_edit prend aussi source.path, sans \
    import préalable. Avec track (nom exact d'une piste), le média est aussi posé à at (0 par \
    défaut) par un lot de timeline_edit, un pas d'historique, et la réponse porte aussi ce que ce \
    lot rend (created_clip_ids…) ; cuts, une liste d'instants de la source ou le chemin d'un \
    cuts.json, le coupe en ses plans, un clip par plan, bout à bout, où poser ensuite des \
    transitions ; snap frame arrondit la pose et les coupes à la trame. Une pose refusée l'est \
    par batch_failed (index 0 la pose, 1 les coupes), le média restant importé. Lance ffprobe \
    puis ffmpeg. Refusé si aucun projet n'est ouvert. Au lieu de path, generate {kind voice|effect|music, \
    prompt, provider, reference?, duration?, voice?} fait générer le son par un fournisseur branché et \
    confirmé dans la fenêtre (provider_unplugged, provider_unconfirmed sinon ; example_unsupported, \
    generation_failed), le range dans generer/ à côté du projet, puis l'importe ; la réponse porte \
    aussi generated {provider, kind, file_name, cost}. Au lieu de path, sfx_library {dir, name} \
    range chaque son du dossier dans la bibliothèque de bruitages comme une variante de name \
    (silences de bord coupés à -60 dB sous la crête, crête ramenée à -1 dBFS, numérotée à la suite \
    sans rien écraser, le dossier seulement lu), sans projet ouvert ni import ; rend shelved \
    [{variant, file_name, source_file, duration, source_peak_db}] et declined [{source_file, \
    reason}], un fichier refusé n'arrêtant pas le lot ; add_sfx {name, variant} les pose ensuite. Au lieu de path, recipe {extension, generator, values?, \
    duration?} pose un média généré par une extension activée dans Réglages \
    (generator_unavailable sinon) : values jugées contre son manifeste, une valeur refusée nommée \
    par details.parameter (recipe.values.<nom>) ; le média a aussitôt son media_id et la durée de \
    sa recette, se pose sur track comme un fichier, et se génère en arrière-plan ; recipe \
    {media_id, values?, duration?} règle une recette posée, le clip gardant l'ancien fichier \
    jusqu'au nouveau, et une recette inchangée ne régénère rien ; recipe {media_id, cancel: true} \
    arrête sa génération sans changer la recette. La réponse porte generated \
    {state ready|generating, progress?, values…} ; media_info le redit ensuite.";
pub(super) const LIST_DESCRIPTION: &str = "Liste les médias du projet ouvert, par identifiant croissant, \
    une page à la fois. Ne lance aucun processus. Un média généré, même jamais généré, porte \
    generated : sa recette et son état, comme media_info. Un bloc imbriqué (timeline_edit nest) \
    porte nested : son nom, aussi en file_name, et l'état de son pré-rendu, ready, rendering \
    (progress), waiting ou failed (reason). Refusé si aucun projet n'est ouvert. Avec \
    library: \"sfx\", liste plutôt les bruitages que timeline_edit add_sfx pose par leur nom, \
    chacun avec ses variantes, sans projet ouvert.";
pub(super) const INFO_DESCRIPTION: &str = "Décrit un média du projet ouvert — conteneur, durée, flux, \
    path le chemin absolu de son fichier — et joint sa vignette en bloc image, au plus 32 Kio ; un média sans image n'en a pas. La \
    vignette est refaite si le cache l'a évincée. Un média généré porte aussi generated : sa \
    recette et son état, ready, generating (progress), failed (reason), never_generated ou stale \
    (fichier d'une autre recette), et regenerable (unavailable dit pourquoi sinon). Refusé si \
    aucun projet n'est ouvert.";
