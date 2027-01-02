"""Suivi de mouvement : le paquet qui écrit le fichier de suivi d'un clip
et le branche (SV-545).

Un serveur MCP sur stdio, écrit avec le SDK MCP officiel, version 2. Son
outil lit le média du clip choisi, y suit un visage ou un objet par
OpenCV, écrit le fichier de suivi de SV-486 dans le dossier `suivi/` du
projet, puis monte par le serveur de Svarog comme un agent : ce qu'il
pose entre dans l'historique, et Ctrl+Z le défait.
"""

import asyncio
import json
import os
import re
import sys
from typing import Annotated, Any, Literal

from mcp.server.mcpserver import MCPServer
from pydantic import Field

# Le protocole est en UTF-8 ; sous Windows, un tube serait sinon lu et
# écrit dans la page de code de la console (SV-539).
sys.stdin.reconfigure(encoding="utf-8")
sys.stdout.reconfigure(encoding="utf-8")
# Le paquet s'installe tel quel : aucun __pycache__ ne s'écrit à côté de
# son code, qu'une mise à jour comparerait à son archive.
sys.dont_write_bytecode = True

import attach  # noqa: E402
import detect  # noqa: E402
import link  # noqa: E402
import smooth  # noqa: E402

server = MCPServer("suivi", version="0.1.0")

OUTSIDE = "Lancée hors de Svarog : aucun projet à lire."
USES = Literal["recadrer", "éviter", "accrocher", "fichier seul"]


def parsed_box(text):
    """Le cadre « x, y, l, h » en pour cent, ou `None` s'il est vide."""
    if not text or not text.strip():
        return None
    parts = [part.replace(",", ".") for part in re.split(r"[\s;]+|,\s+", text.strip()) if part]
    try:
        box = tuple(float(part) for part in parts)
    except ValueError:
        box = ()
    if len(box) != 4 or box[2] <= 0 or box[3] <= 0 or min(box) < 0 or box[0] + box[2] > 100 \
            or box[1] + box[3] > 100:
        raise RuntimeError(f"cadre « {text} » illisible : quatre nombres en %, « x, y, l, h »")
    return box


def tracked(cv2, path, clip, asked):
    """Le fichier de suivi du média `path`, sur les images que `clip`
    montre, et la part des images où le sujet est vu."""
    video = detect.Video(cv2, path)
    try:
        first, last = attach.frame_range(clip, video.fps)
        if asked["subject"] == "objet":
            if asked["box"] is None:
                raise RuntimeError("pour un objet, donnez son cadre de départ : « x, y, l, h » en %")
            boxes = detect.followed(cv2, video, first, last, asked["box"])
        else:
            boxes = smooth.chained(detect.faces(cv2, video, first, last), video.fps, asked["box"])
        boxes = smooth.smoothed(smooth.filled(boxes, video.fps), video.fps, asked["smoothing"])
        document = smooth.document(boxes, video.fps, (video.width, video.height))
    finally:
        video.close()
    return document, len(document["frames"]) / max(1, len(boxes))


def written(project, shot, document):
    """Le fichier de suivi posé dans `suivi/` à côté du projet."""
    folder = os.path.join(os.path.dirname(project), "suivi")
    os.makedirs(folder, exist_ok=True)
    stem = os.path.splitext(shot["info"]["file_name"])[0]
    path = os.path.join(folder, f"{stem}-{shot['clip']['media_id']}.json")
    with open(path, "w", encoding="utf-8") as out:
        json.dump(document, out, ensure_ascii=False)
    return path


def chosen(view, svarog, count):
    """Les `count` premiers clips choisis, dans l'ordre du choix."""
    clips = {clip["id"]: clip for clip in view["clips"]}
    picked = [clips[i] for i in svarog.get("selection", []) if i in clips]
    if len(picked) < count:
        raise RuntimeError(
            "choisissez le clip filmé, puis Maj+clic sur celui qui doit le suivre"
            if count == 2 else "choisissez d'abord le clip dont il faut suivre le sujet"
        )
    return picked[:count]


async def plugged(svarog, use, path, shot, asked):
    """Le fichier branché selon `use`, et ce qu'on en dit."""
    clip = shot["clip"]
    if use == "recadrer":
        follow = {"track_file": path, "zoom": asked["zoom"]}
        op = {"op": "set_clip", "clip_id": clip["id"], "transform": {"follow": follow}}
        [answer] = await link.ask(svarog, [("timeline_edit", op)])
        keys = (answer.get("followed") or [{}])[0].get("keys", {})
        return f"recadrage posé : {keys.get('x', 0)} images clés en x, {keys.get('y', 0)} en y"
    if use == "éviter":
        avoid = {"checks": True, "avoid": [{"track_file": path, "media_id": clip["media_id"]}],
                 "fix": True}
        [answer] = await link.ask(svarog, [("timeline_inspect", avoid)])
        return f"{answer.get('fixed', 0)} texte(s) écarté(s) du sujet"
    if use == "accrocher":
        with open(path, encoding="utf-8") as read:
            members = attach.attached(shot, shot["overlay"], json.load(read))
        op = {"op": "set_clip", "clip_id": shot["overlay"]["id"], "transform": members}
        await link.ask(svarog, [("timeline_edit", op)])
        return f"le clip accroché suit le sujet : {len(members['x']['keys'])} images clés"
    return "rien n'est branché : la carte Transformation le reprend par « Parcourir… »"


async def shot_of(svarog, use):
    """Le clip suivi, son média et le cadre du projet ; le clip accroché
    en plus pour « accrocher »."""
    view = await link.timeline(svarog)
    picked = chosen(view, svarog, 2 if use == "accrocher" else 1)
    clip = picked[0]
    [info, page] = await link.ask(svarog, [("media_info", {"media_id": clip["media_id"]}),
                                           ("timeline_inspect", {"limit": 1})])
    streams = (info.get("info") or {}).get("streams", [])
    video = next((stream for stream in streams if stream.get("kind") == "video"), None)
    if video is None:
        raise RuntimeError(f"« {info['file_name']} » n'a pas d'image à suivre")
    resolution = page["resolution"]
    return {
        "clip": clip, "info": info, "overlay": picked[1] if len(picked) > 1 else None,
        "media": (video["width"], video["height"]),
        "frame": (resolution["width"], resolution["height"]),
        "rate": attach.seconds(page["frame_rate"]),
    }


@server.tool(
    title="Détecter et suivre le sujet",
    description="Suit un visage, ou un objet dont on donne le cadre de départ, dans le clip "
    "choisi ; écrit le fichier de suivi dans le dossier « suivi » du projet, puis recadre le "
    "clip sur le sujet, écarte du sujet les sous-titres et les titres, ou y accroche un second "
    "clip choisi. Demande OpenCV : pip install --user opencv-python-headless.",
)
async def track_subject(
    use: Annotated[USES, Field(title="Usage")] = "recadrer",
    subject: Annotated[Literal["visage", "objet"], Field(title="Sujet")] = "visage",
    box: Annotated[str, Field(
        title="Cadre de départ (x, y, l, h en %)",
        description="L'objet à suivre à la première image du clip ; pour un visage, celui "
        "qui est le plus près de ce cadre, sinon le plus grand.")] = "",
    zoom: Annotated[int, Field(title="Zoom du recadrage (%)", ge=100, le=400)] = 100,
    smoothing: Annotated[float, Field(title="Lissage (s)", ge=0, le=5)] = 0.2,
    svarog: dict[str, Any] | None = None,
) -> str:
    if not svarog or not svarog.get("server"):
        return OUTSIDE
    try:
        cv2 = detect.load_cv2()
        asked = {"subject": subject, "box": parsed_box(box), "zoom": zoom,
                 "smoothing": smoothing}
        shot = await shot_of(svarog, use)
        document, seen = await asyncio.to_thread(
            tracked, cv2, shot["info"]["path"], shot["clip"], asked)
        if not document["frames"]:
            raise RuntimeError(f"aucun {subject} vu dans le clip : rien n'est écrit")
        path = written(svarog["project"], shot, document)
        said = await plugged(svarog, use, path, shot, asked)
    except (detect.Missing, detect.Unreadable, attach.Refusal, link.Refused) as refused:
        raise RuntimeError(str(refused)) from refused
    share = f"{round(seen * 100)} %".replace(".", ",")
    return f"Sujet vu sur {share} des images ; {os.path.basename(path)} écrit dans « suivi » ; {said}."


if __name__ == "__main__":
    server.run("stdio")
