"""Les blocs de l'onglet « Multicam » (docs/extensions/blocs.md) : avant la
synchronisation, ce qu'il faut faire et ce qui manque ; après, les angles
côte à côte, chacun à sa touche, et le tableau des prises.
"""

from fractions import Fraction
from typing import Any

import plan

CUT = "multicam_cut"
SYNC = "multicam_sync"


def seconds(value: Fraction) -> str:
    """Un décalage à la française, signé, à la milliseconde : « +1,300 s »."""
    return f"{float(value):+.3f}".replace(".", ",") + "\u00a0s"


def waiting(lacking: list[str]) -> list[dict[str, Any]]:
    """L'onglet sans multicam : comment en faire une, ou ce qui manque."""
    blocks: list[dict[str, Any]] = [
        {"type": "text", "text": "Multicaméra", "style": "title"},
        {
            "type": "text",
            "text": "Choisissez les prises sur la timeline (Maj+clic), caméras et micros, "
            "puis synchronisez-les par le son. La première choisie sert de référence.",
            "style": "detail",
        },
    ]
    if lacking:
        blocks += [{"type": "text", "text": said, "style": "told"} for said in lacking]
        return blocks
    button = {"label": "Synchroniser les prises choisies", "tool": SYNC, "primary": True}
    blocks.append({"type": "buttons", "buttons": [button]})
    return blocks


def switching(view: dict[str, Any], at: Fraction) -> list[dict[str, Any]]:
    """L'onglet d'une multicam : les angles, celui à l'antenne marqué."""
    found = plan.angles(view)[:9]
    live = plan.on_air(view, at)
    frames = [
        {
            "clip_id": angle["clip"]["id"], "label": angle["track"], "tool": CUT,
            "arguments": {"angle": angle["rank"]}, "key": str(index),
            "chosen": angle["rank"] == live,
        }
        for index, angle in enumerate(found, start=1)
    ]
    rows = [
        [angle["track"], seconds(Fraction(angle["clip"]["position"]))]
        for angle in found
    ]
    count = len(found)
    return [
        {"type": "text", "text": f"{count} angle(s)", "style": "title"},
        {
            "type": "text",
            "text": f"Cliquez un angle, ou pressez 1 à {count} : « Montage » passe sur lui "
            "à la tête de lecture.",
            "style": "detail",
        },
        {"type": "frames", "frames": frames},
        {"type": "table", "columns": ["Angle", "Début"], "rows": rows},
    ]
