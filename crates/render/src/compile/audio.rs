//! L'audio des clips, les fondus et le mélange des pistes (SV-074,
//! SV-075) : chaque piste qui sonne rend la suite des segments, et les
//! pistes s'ajoutent.
//!
//! ```text
//! [N:a:0]atrim=start=S:end=E[a2];[a2]asetpts=expr=PTS-STARTPTS[a3];
//! [a3]atempo=tempo=num/den[a4];
//! [a4]aresample=sample_rate=48000:out_chlayout=stereo[a5];
//! [a5]concat=n=1:v=0:a=1[a6];[a6]amix=inputs=1:normalize=0[a1]
//! ```
//!
//! La branche d'un clip suit celle de son image (`clip.rs`), filtre pour
//! filtre : `atrim` garde la même part `[S, E)` de la source, `asetpts`
//! la ramène à zéro, ce que `concat` exige de chaque branche, puis la
//! chaîne d'`atempo` (`speed.rs`) la rejoue à la vitesse du clip.
//! `aresample` est au son ce que `scale`, `pad` et `fps` sont à l'image :
//! la forme commune — 48 kHz stéréo — sans laquelle `concat` et `amix`
//! négocieraient celle de la première entrée venue (`silence.rs`).
//!
//! Le son se prend sur l'entrée que la branche vidéo du même clip a
//! ouverte (`video.rs`), sur quelque piste vidéo qu'il soit
//! (`compose.rs`) : une entrée est un fichier, ffmpeg en lit l'image par
//! `[N:v:0]` et le son par `[N:a:0]`. Les clips des pistes audio n'ont
//! pas de branche vidéo et ouvrent la leur.
//!
//! Un trou, une piste muette, un clip désactivé, un média muet : du
//! silence de la durée de la pièce. Aucune piste qui sonne : la sortie
//! audio est le silence de la durée du rendu — la fenêtre s'il y en a
//! une (`window.rs`) —, et il n'y a ni `concat` ni `amix`.
//!
//! **Les fondus se montent ici comme sur l'image** : les pièces d'une
//! piste se groupent en suites qu'aucun fondu ne sépare (`fade.rs`),
//! chacune passe par son `concat`, et les suites se replient par
//! `acrossfade`. Une piste `Audio` qui porte un fondu se rend donc
//! entièrement, sans branche image à mélanger — le ticket ne parlait que
//! de l'image, mais le refuser coûterait du code pour interdire ce qui
//! marche.
//!
//! **Cinq choses alignent l'image et le son**, et la quatrième est neuve
//! de SV-075 : la même liste de pièces, les mêmes bornes de source
//! (`clip.rs`, `source_bounds`) — **poignées comprises** —, les mêmes
//! frontières de suite et le même `D`, et la même entrée ffmpeg.
//!
//! `amix` ajoute les pistes sans les normaliser (`normalize=0`) : deux
//! pistes ne doivent pas faire baisser la première de moitié. Ce qui
//! règle le niveau de chacune est le `volume` que le ticket annonce, et
//! que le domaine ne porte pas encore — voir l'écart consigné dans
//! le journal des tickets.

use svarog_timeline::{Clip, Track};

use crate::domain::Error;
use crate::graph::{AudioLabel, FilterNode, InputIndex, Label};

use super::clip::source_bounds;
use super::compose::Opened;
use super::fade::{Part, Run};
use super::sense::sensed;
use super::speed::Speed;
use super::time::seconds;
use super::transitions::{Fade, Plan};
use super::{Builder, fade, track};

impl Builder<'_> {
    /// Écrit la sortie audio du graphe : `tracks` mélangées, chacune
    /// rendue sur les pièces de `plan` ; du silence de la durée du rendu
    /// si aucune piste ne sonne. `heard`, toutes celles qu'on entend, dont
    /// `tracks` est une part (SV-484), dit sous quoi une piste baisse.
    ///
    /// Cette durée — celle de `plan.rendered` — est le seul temps absolu
    /// du côté son : la donner à la timeline entière sur un rendu de
    /// fenêtre rendrait un conteneur de dix secondes pour deux secondes
    /// d'image.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownMedia`], [`Error::SpeedOutOfRange`] et
    /// [`Error::TimeOverflow`] de chaque clip.
    pub(super) fn audio(
        &mut self,
        (tracks, heard): (&[&Track], &[&Track]),
        sources: &Opened,
        plan: &Plan,
    ) -> Result<(), Error> {
        if tracks.is_empty() {
            return self.silence(plan.rendered.duration());
        }
        let mut mixed = Vec::with_capacity(tracks.len());
        for track in tracks {
            let played = self.track_audio(track, sources, plan)?;
            let leveled = self.leveled(track, played);
            mixed.push(self.ducked((track, heard), plan.rendered, leveled)?);
        }
        self.mix(mixed);
        Ok(())
    }

    /// `[label]` au volume puis au panoramique de `track` ; telle quelle
    /// à plein volume et au centre, pour qu'un montage sans réglage garde
    /// le graphe qu'il avait.
    fn leveled(&mut self, track: &Track, label: AudioLabel) -> AudioLabel {
        let mut leveled = label;
        if !track.volume.is_unity() {
            let gain = track.volume.to_string();
            leveled = self.audio_node("volume", [("volume", gain)], leveled);
        }
        self.panned(track.pan, leveled)
    }

    /// La piste entière sur une étiquette : ses suites enchaînées par
    /// `concat`, puis repliées par `acrossfade`.
    fn track_audio(
        &mut self,
        track: &Track,
        sources: &Opened,
        plan: &Plan,
    ) -> Result<AudioLabel, Error> {
        let fades = plan.fades(track.id());
        let mut labels = Vec::with_capacity(fades.len() + 1);
        for run in fade::runs(&plan.pieces, fades) {
            let branches = self.run_audio(track, &run, sources.of(track.id()))?;
            labels.push(self.concat_audio(branches));
        }
        self.folded_audio(labels, fades)
    }

    /// Les branches audio d'une suite, une par pièce.
    fn run_audio(
        &mut self,
        track: &Track,
        run: &Run,
        sources: &[Option<InputIndex>],
    ) -> Result<Vec<AudioLabel>, Error> {
        let mut branches = Vec::with_capacity(run.parts.len());
        for (rank, &part) in run.parts.iter().enumerate() {
            // Les entrées de `sources` sont celles que la branche image de
            // la même piste a ouvertes, dans l'ordre des pièces ; une
            // piste audio n'en a aucune.
            let opened = sources.get(run.first + rank).copied().flatten();
            let branch = match track::clip_at(track, part.range.start()) {
                Some(clip) => self.clip_audio(clip, part, opened)?,
                None => self.silent_branch(part)?,
            };
            branches.push(branch);
        }
        Ok(branches)
    }

    /// Replie `labels` par `acrossfade`, un par fondu, et rend
    /// l'étiquette qui porte la piste entière.
    fn folded_audio(
        &mut self,
        labels: Vec<AudioLabel>,
        fades: &[Fade],
    ) -> Result<AudioLabel, Error> {
        let mut runs = labels.into_iter();
        // `fade::runs` rend toujours au moins une suite ; sans pièce du
        // tout, il n'y avait rien à rendre.
        let mut left = runs.next().ok_or(Error::EmptyTimeline)?;
        for fade in fades {
            let Some(right) = runs.next() else {
                return Ok(left);
            };
            left = self.acrossfade(fade, (left, right))?;
        }
        Ok(left)
    }

    /// La branche audio de `clip` sur `part`, lue du fichier ouvert en
    /// `source` s'il l'est déjà ; du silence si son média est muet.
    ///
    /// # Errors
    ///
    /// [`Error::SpeedOutOfRange`] si le clip joue hors de `[1/4, 4]` ;
    /// [`Error::UnknownMedia`] si l'index ne connaît pas son média ;
    /// [`Error::TimeOverflow`] si l'instant de source déborde.
    fn clip_audio(
        &mut self,
        clip: &Clip,
        part: Part,
        source: Option<InputIndex>,
    ) -> Result<AudioLabel, Error> {
        // Une image figée se tait (SV-428), à quelque vitesse qu'elle tienne.
        if clip.freeze || !track::has_sound(self.assets.media, clip.media)? {
            return self.silent_branch(part);
        }
        let speed = Speed::new(clip.speed)?;
        let source = match source {
            Some(source) => source,
            None => self.open(clip)?,
        };
        let (start, end) = sensed(clip, source_bounds(clip, part, speed)?)?;
        let trimmed = self.audio_node(
            "atrim",
            [("start", seconds(start)?), ("end", seconds(end)?)],
            source.audio(0),
        );
        let reset = self.audio_node("asetpts", [("expr", "PTS-STARTPTS")], trimmed);
        let turned = self.turned_audio(clip, reset);
        let played = self.played(turned, speed);
        let fitted = self.fit_audio(played);
        self.sounded(clip, part, fitted)
    }

    /// `[label]` rejoué à `speed` : un étage d'`atempo` par `tempo`
    /// écrit, aucun à vitesse 1.
    fn played(&mut self, label: AudioLabel, speed: Speed) -> AudioLabel {
        let mut played = label;
        for stage in speed.tempo() {
            played = self.audio_node("atempo", [("tempo", stage)], played);
        }
        played
    }

    /// `[label]` à la forme de la sortie audio : 48 kHz stéréo.
    pub(super) fn fit_audio(&mut self, label: AudioLabel) -> AudioLabel {
        self.audio_node(
            "aresample",
            [("sample_rate", "48000"), ("out_chlayout", "stereo")],
            label,
        )
    }

    /// Écrit la sortie audio du graphe : `tracks` ajoutées l'une à
    /// l'autre, sans normalisation.
    fn mix(&mut self, tracks: Vec<AudioLabel>) {
        let count = tracks.len().to_string();
        let out = self.graph.outputs.1;
        self.graph.nodes.push(FilterNode::new(
            "amix",
            [("inputs", count.as_str()), ("normalize", "0")],
            tracks.into_iter().map(Label::from),
            [out.into()],
        ));
    }
}
