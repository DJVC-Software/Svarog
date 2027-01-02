"""D'une détection image par image au fichier de suivi de SV-486 : un seul
sujet, sans saut d'un visage à l'autre, les trous courts comblés, les
cadres lissés.

Tout est en pour cent de l'image, `(x, y, w, h)`, coin haut gauche.
"""

import math

# Un visage qui prolonge le précédent : son centre à moins de cette part
# de la taille du précédent, un dixième de plus par image écoulée depuis
# qu'on l'a vu...
REACH = 0.6
# ... et sa taille entre ces deux rapports de la précédente.
SIZE_RATIO = (0.6, 1.6)
# Perdu plus longtemps (en secondes), le sujet se reprend au visage le
# plus proche de là où on l'a vu, quelle que soit la distance.
LOST_MAX = 1.0
# Un trou plus court (en secondes) est comblé en ligne droite : une
# détection qui clignote ne fait pas sauter un sous-titre.
GAP_MAX = 0.5
SUBJECT = "sujet"


def center(box):
    x, y, w, h = box[:4]
    return (x + w / 2, y + h / 2)


def closest(candidates, box):
    """Le cadre de `candidates` dont le centre est le plus près de `box`."""
    cx, cy = center(box)
    return min(candidates, key=lambda seen: math.dist(center(seen), (cx, cy)))


def extends(seen, last, elapsed):
    """Vrai si `seen` peut être le même visage que `last`, vu il y a
    `elapsed` images."""
    size = max(last[2], last[3])
    near = math.dist(center(seen), center(last)) <= REACH * size * (1 + 0.1 * (elapsed - 1))
    ratio = max(seen[2], seen[3]) / size if size else 0
    return near and SIZE_RATIO[0] <= ratio <= SIZE_RATIO[1]


def chained(seen, fps, hint=None):
    """Un seul visage par image, parmi ceux que `detect.faces` a vus :
    celui qui prolonge le précédent, sinon aucun. Le premier est le plus
    proche de `hint`, sinon le plus grand."""
    chain, last, since = {}, None, 0
    for rank in sorted(seen):
        found = seen[rank]
        since += 1
        if found is None:
            chain[rank] = None
            continue
        pick = None
        if found and last is None:
            pick = closest(found, hint) if hint else max(found, key=lambda f: f[2] * f[3])
        elif found and since > LOST_MAX * fps:
            pick = closest(found, last)
        elif found:
            near = [face for face in found if extends(face, last, since)]
            pick = closest(near, last) if near else None
        chain[rank] = pick[:4] if pick else None
        if pick:
            last, since = pick, 0
    return chain


def filled(boxes, fps):
    """`boxes` (rang → cadre ou `None`), chaque trou de moins de `GAP_MAX`
    entre deux cadres comblé en ligne droite."""
    ranks = sorted(boxes)
    known = [rank for rank in ranks if boxes[rank] is not None]
    out = dict(boxes)
    for before, after in zip(known, known[1:]):
        if after - before < 2 or after - before > GAP_MAX * fps + 1:
            continue
        for rank in range(before + 1, after):
            p = (rank - before) / (after - before)
            out[rank] = tuple(a + (b - a) * p for a, b in zip(boxes[before], boxes[after]))
    return out


def smoothed(boxes, fps, sigma):
    """`boxes` lissés par un filtre gaussien centré d'écart type `sigma`
    secondes, sur les seules images où le sujet est vu : des poids
    positifs, donc sans dépassement. La fenêtre reste symétrique, rognée
    au bord d'un passage : un mouvement régulier garde sa place jusqu'au
    bout, sans retard ni avance."""
    spread = sigma * fps
    if spread <= 0:
        return dict(boxes)
    reach = int(math.ceil(3 * spread))
    weights = [math.exp(-0.5 * (k / spread) ** 2) for k in range(reach + 1)]
    out = {}
    for rank, box in boxes.items():
        if box is None:
            out[rank] = None
            continue
        side = symmetric(boxes, rank, reach)
        total, sums = 0.0, [0.0] * 4
        for k in range(-side, side + 1):
            weight = weights[abs(k)]
            total += weight
            sums = [s + weight * v for s, v in zip(sums, boxes[rank + k])]
        out[rank] = tuple(s / total for s in sums)
    return out


def symmetric(boxes, rank, reach):
    """Le plus grand `k ≤ reach` tel que le sujet est vu de `rank − k` à
    `rank + k`."""
    side = 0
    while side < reach and boxes.get(rank - side - 1) and boxes.get(rank + side + 1):
        side += 1
    return side


def bounded(box):
    """`box` ramené dans l'image, au centième : le cœur refuse une boîte
    qui déborde de 0 à 100 % (`track_out_of_bounds`)."""
    x, y, w, h = box
    x0, y0 = max(0.0, x), max(0.0, y)
    x1, y1 = min(100.0, x + w), min(100.0, y + h)
    if x1 - x0 <= 0 or y1 - y0 <= 0:
        return None
    x0, y0 = math.ceil(x0 * 100) / 100, math.ceil(y0 * 100) / 100
    return {"id": SUBJECT, "x": x0, "y": y0,
            "w": math.floor((x1 - x0) * 100) / 100, "h": math.floor((y1 - y0) * 100) / 100}


def document(boxes, fps, size):
    """Le fichier de suivi de SV-486 : une entrée par image où le sujet
    est vu, `f` compté depuis le début du fichier vidéo."""
    frames = []
    for rank in sorted(boxes):
        box = boxes[rank] and bounded(boxes[rank])
        if box and box["w"] > 0 and box["h"] > 0:
            frames.append({"f": rank, "boxes": [box]})
    return {"fps": round(fps, 3), "width": size[0], "height": size[1], "frames": frames}
