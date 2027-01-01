"""Ce que le paquet écrit sur la timeline (SV-536), en opérations de
`timeline_edit`, et ce qu'il y lit : sans réseau ni son, pour s'éprouver
seul.

La multicam tient dans des pistes nommées :

- une piste vidéo « Angle N » par caméra, muette : elle ne sort pas au
  rendu, elle sert de source et de vignette ;
- une piste audio « Micro N » par prise sans image ;
- « Montage », en haut de la pile, qui porte l'angle à l'antenne, son à
  zéro : le son vient des micros, ou, sans micro, de la piste « Son », où
  l'angle 1 est posé une seconde fois.
"""

from dataclasses import dataclass
from fractions import Fraction
from typing import Any

PROGRAM = "Montage"
ANGLE = "Angle"
MICRO = "Micro"
SOUND = "Son"


class Refusal(ValueError):
    """Ce que le paquet refuse d'écrire, dit en une phrase."""


@dataclass(frozen=True)
class Take:
    """Une prise : son média dans le projet, son nom, et si elle a une image."""

    media_id: str
    name: str
    video: bool


def moment(value: Fraction) -> str:
    """Un instant comme les outils de Svarog l'attendent : `"num/den"`."""
    return f"{value.numerator}/{value.denominator}"


def placed(offsets: list[float]) -> list[Fraction]:
    """La position de chaque prise : la plus précoce à zéro, au dix-millième
    de seconde ; l'aimant du serveur les pose ensuite sur la trame."""
    exact = [Fraction(round(seconds * 10_000), 10_000) for seconds in offsets]
    earliest = min(exact)
    return [at - earliest for at in exact]


def sync_ops(takes: list[Take], offsets: list[float], lifted: list[str]) -> list[dict[str, Any]]:
    """Le lot qui pose les prises alignées ; `lifted`, les clips d'origine à
    retirer, pour que leur son ne se mêle pas à celui des micros."""
    cameras = [index for index, take in enumerate(takes) if take.video]
    if not cameras:
        raise Refusal("aucune caméra parmi les prises : il faut au moins une prise avec image")
    positions = placed(offsets)
    ops: list[dict[str, Any]] = [{"op": "lift_clips", "clip_ids": lifted}] if lifted else []
    names = {}
    for rank, index in enumerate(cameras, start=1):
        names[index] = f"{ANGLE} {rank}"
    micros = [index for index, take in enumerate(takes) if not take.video]
    for rank, index in enumerate(micros, start=1):
        names[index] = f"{MICRO} {rank}"
    for index, take in enumerate(takes):
        kind = "video" if take.video else "audio"
        ops.append({"op": "add_track", "kind": kind, "name": names[index]})
        ops.append(laid(names[index], take.media_id, positions[index]))
    ops += [{"op": "set_track", "track": names[index], "muted": True} for index in cameras]
    first = cameras[0]
    ops.append({"op": "add_track", "kind": "video", "name": PROGRAM})
    ops.append(laid(PROGRAM, takes[first].media_id, positions[first], volume=0))
    if not micros:
        ops.append({"op": "add_track", "kind": "audio", "name": SOUND})
        ops.append(laid(SOUND, takes[first].media_id, positions[first]))
    return ops


def laid(track: str, media_id: str, at: Fraction, volume: int = 100) -> dict[str, Any]:
    """Une prise entière posée sur `track` en `at`, aimantée à la trame."""
    return {
        "op": "overwrite", "track": track, "at": moment(at), "snap": "frame",
        "source": {"media_id": media_id}, "volume": volume,
    }


def existing(tracks: list[dict[str, Any]]) -> bool:
    """Vrai si la timeline porte déjà une multicam."""
    return any(track["name"] == PROGRAM for track in tracks)


def angles(view: dict[str, Any]) -> list[dict[str, Any]]:
    """Les angles de la multicam, dans l'ordre : leur rang, leur piste et
    leur clip."""
    found = []
    for track in view["tracks"]:
        name = track["name"]
        rank = name.removeprefix(f"{ANGLE} ")
        if track["kind"] != "video" or rank == name or not rank.isdigit():
            continue
        clips = [clip for clip in view["clips"] if clip["track_id"] == track["track_id"]]
        if clips:
            found.append({"rank": int(rank), "track": name, "clip": clips[0]})
    return sorted(found, key=lambda angle: angle["rank"])


def under(clips: list[dict[str, Any]], track_id: str, at: Fraction) -> dict[str, Any] | None:
    """Le clip de la piste `track_id` sous l'instant `at`."""
    for clip in clips:
        start = Fraction(clip["position"])
        if clip["track_id"] == track_id and start <= at < start + Fraction(clip["duration"]):
            return clip
    return None


def program(view: dict[str, Any]) -> dict[str, Any] | None:
    """La piste « Montage »."""
    return next((track for track in view["tracks"] if track["name"] == PROGRAM), None)


def on_air(view: dict[str, Any], at: Fraction) -> int | None:
    """Le rang de l'angle à l'antenne sous `at`."""
    track = program(view)
    clip = track and under(view["clips"], track["track_id"], at)
    if not clip:
        return None
    return next((a["rank"] for a in angles(view) if a["clip"]["media_id"] == clip["media_id"]), None)


def cut_op(view: dict[str, Any], rank: int, at: Fraction) -> dict[str, Any]:
    """L'opération qui passe « Montage » sur l'angle `rank` en `at`, jusqu'à
    la fin du plan qui s'y trouvait, ou du prochain s'il n'y en avait pas."""
    track = program(view)
    if track is None:
        raise Refusal("aucune multicam : synchronisez d'abord les prises")
    angle = next((a for a in angles(view) if a["rank"] == rank), None)
    if angle is None:
        raise Refusal(f"aucun angle {rank}")
    source = angle["clip"]
    start = Fraction(source["position"])
    end = start + Fraction(source["duration"])
    if not start <= at < end:
        raise Refusal(f"l'angle {rank} ne couvre pas la tête de lecture")
    shown = under(view["clips"], track["track_id"], at)
    if shown and shown["media_id"] == source["media_id"]:
        raise Refusal(f"l'angle {rank} est déjà à l'antenne")
    if shown:
        end = min(end, Fraction(shown["position"]) + Fraction(shown["duration"]))
    else:
        later = [Fraction(c["position"]) for c in view["clips"]
                 if c["track_id"] == track["track_id"] and Fraction(c["position"]) > at]
        end = min([end, *later])
    read_from = Fraction(source["source"]["start"]) + (at - start)
    return {
        "op": "overwrite", "track": PROGRAM, "at": moment(at), "snap": "frame", "volume": 0,
        "source": {"media_id": source["media_id"], "start": moment(read_from),
                   "duration": moment(end - at)},
    }
