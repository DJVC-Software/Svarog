"""Les temps d'un clip, et les images clés d'un second clip qui suit le
sujet du premier (« accrocher »).

**Le modèle du rendu** (`crates/mcp/src/tools/timeline/edit/follow/geometry.rs`) :
l'image d'un clip est ramenée dans le cadre sans déformer, mise à
l'échelle `scale` centièmes, posée au centre et décalée de `x`, `y`
pixels. Un point à la fraction `u` de l'image tombe donc à
`F/2 + x + (u − ½)·D·scale/100`, où `D` est la taille de l'image ramenée.
Le centre d'un clip accroché tombe à `F/2 + x` : son `x` est l'écart du
sujet au centre du cadre, plus l'écart qu'il avait déjà.
"""

import math
from fractions import Fraction

# Une image clé de moins tant que la ligne droite reste à ce nombre de
# pixels de la trajectoire, comme le recadrage de SV-487.
TOLERANCE = 2.0
# Au plus ce nombre d'images entre deux images clés : la vérification de
# la ligne droite reste courte sur un long clip.
SPAN_MAX = 240


class Refusal(RuntimeError):
    """Ce que le paquet ne sait pas faire de ces clips."""


def seconds(value):
    return Fraction(str(value))


def frame_range(clip, fps):
    """Les rangs d'images de la source que `clip` montre, fin exclue."""
    source = clip["source"]
    first = math.floor(float(seconds(source["start"])) * fps)
    last = math.ceil(float(seconds(source["end"])) * fps)
    return first, max(first + 1, last)


def media_time(clip, at):
    """L'instant de la source que `clip` montre à l'instant `at` de la
    timeline, en secondes."""
    played = (at - seconds(clip["position"])) * seconds(clip.get("speed") or 1)
    source = clip["source"]
    if clip.get("reverse"):
        return seconds(source["end"]) - played
    return seconds(source["start"]) + played


def value_at(member, at):
    """La valeur d'un membre de `transform`, fixe ou à images clés, à
    l'instant `at` du clip (interpolation du cœur, `animated/sample.rs`)."""
    if not isinstance(member, dict):
        return float(member or 0)
    keys = member["keys"]
    if at <= seconds(keys[0]["at"]):
        return float(keys[0]["value"])
    for this, following in zip(keys, keys[1:]):
        start, end = seconds(this["at"]), seconds(following["at"])
        if at <= end:
            p = float((at - start) / (end - start))
            if this.get("ease") == "ease":
                p = 3 * p * p - 2 * p * p * p
            return this["value"] + (following["value"] - this["value"]) * p
    return float(keys[-1]["value"])


def centers(track):
    """Le centre du sujet (fractions de l'image) par rang d'image."""
    out = {}
    for frame in track["frames"]:
        if frame["boxes"]:
            box = frame["boxes"][0]
            out[frame["f"]] = ((box["x"] + box["w"] / 2) / 100, (box["y"] + box["h"] / 2) / 100)
    return out


def subject_at(found, rank):
    """Le centre du sujet à l'image `rank` : le sien, sinon en ligne droite
    entre ses voisines, sinon celui de la plus proche."""
    if rank in found:
        return found[rank]
    before = [r for r in found if r < rank]
    after = [r for r in found if r > rank]
    if before and after:
        a, b = max(before), min(after)
        p = (rank - a) / (b - a)
        return tuple(u + (v - u) * p for u, v in zip(found[a], found[b]))
    return found[max(before)] if before else found[min(after)]


def fitted(frame, media):
    """La taille de l'image du média ramenée dans le cadre, sans déformer."""
    factor = min(frame[0] / media[0], frame[1] / media[1])
    return (media[0] * factor, media[1] * factor)


def simplified(points):
    """Les points `(at, valeur)` qu'il faut garder pour que la ligne
    droite entre deux gardés reste à `TOLERANCE` pixels de tous."""
    kept = [points[0]]
    anchor = 0
    for end in range(2, len(points)):
        (t0, v0), (t1, v1) = points[anchor], points[end]
        straight = all(
            abs(v0 + (v1 - v0) * float((t - t0) / (t1 - t0)) - v) <= TOLERANCE
            for t, v in points[anchor + 1:end]
        )
        if not straight or end - anchor > SPAN_MAX:
            anchor = end - 1
            kept.append(points[anchor])
    if len(points) > 1:
        kept.append(points[-1])
    return kept


def attached(shot, overlay, track):
    """Les membres `x` et `y` de la transformation de `overlay` qui gardent
    son centre sur le sujet du clip suivi. `shot` : le clip suivi,
    `frame` et `media` (tailles) et `rate` (cadence du projet)."""
    found = centers(track)
    if not found:
        raise Refusal("aucun sujet trouvé dans le clip suivi")
    clip, rate = shot["clip"], shot["rate"]
    shown = fitted(shot["frame"], shot["media"])
    start, duration = seconds(overlay["position"]), seconds(overlay["duration"])
    transform = overlay.get("transform") or {}
    # Un écart fixe est gardé ; des images clés sont celles d'un suivi
    # précédent, que celui-ci remplace.
    extra = [0.0 if isinstance(transform.get(axis), dict) else float(transform.get(axis) or 0)
             for axis in ("x", "y")]
    points = ([], [])
    frames = max(1, math.floor(duration * rate))
    for k in range(frames + 1):
        at = min(duration, Fraction(k) / rate)
        moment = start + at
        rank = math.floor(float(media_time(clip, moment)) * track["fps"])
        u = subject_at(found, rank)
        held = clip.get("transform") or {}
        scale = value_at(held.get("scale", 100), moment - seconds(clip["position"])) / 100
        for axis, name in enumerate(("x", "y")):
            base = value_at(held.get(name), moment - seconds(clip["position"]))
            value = base + (u[axis] - 0.5) * shown[axis] * scale + extra[axis]
            points[axis].append((at, value))
    return {name: keys(simplified(points[axis])) for axis, name in enumerate(("x", "y"))}


def keys(points):
    """Les images clés de `points`, valeurs entières bornées comme le cœur."""
    return {"keys": [
        {"at": f"{at.numerator}/{at.denominator}", "value": max(-16384, min(16384, round(v)))}
        for at, v in points
    ]}
