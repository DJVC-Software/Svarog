"""Multicaméra : le paquet qui synchronise plusieurs prises par le son et
coupe entre les angles (SV-536).

Un serveur MCP sur stdio, écrit avec le SDK MCP officiel, version 2. La
fenêtre de Svarog appelle `panel_render` pour l'onglet « Multicam » ; ses
vignettes (bloc `frames`, ADR 0024) et son bouton appellent les deux
autres outils, qui montent par le serveur de Svarog comme un agent : tout
ce qu'ils écrivent entre dans l'historique, et Ctrl+Z le défait.
"""

import sys
from fractions import Fraction
from typing import Annotated, Any

from mcp.server.mcpserver import MCPServer
from pydantic import Field

# Le paquet s'installe tel quel : aucun __pycache__ ne s'écrit à côté de
# son code, qu'une mise à jour comparerait à son archive.
sys.dont_write_bytecode = True

import link  # noqa: E402
import panel  # noqa: E402
import plan  # noqa: E402
import sync  # noqa: E402

server = MCPServer("multicam", version="0.1.0")

OUTSIDE = "Lancée hors de Svarog : aucun projet à lire."


@server.tool(description="Les blocs de l'onglet Multicam.")
async def panel_render(svarog: dict[str, Any] | None = None) -> dict[str, Any]:
    if not svarog or not svarog.get("server"):
        return {"blocks": [{"type": "text", "text": OUTSIDE, "style": "told"}]}
    try:
        view = await link.timeline(svarog)
    except link.Refused as refused:
        return {"blocks": [{"type": "text", "text": str(refused), "style": "told"}]}
    if not plan.existing(view["tracks"]):
        return {"blocks": panel.waiting(sync.lacking())}
    return {"blocks": panel.switching(view, Fraction(svarog.get("playhead") or "0"))}


@server.tool(
    title="Synchroniser les prises",
    description="Aligne les prises par le son (corrélation croisée) et les pose sur des "
    "pistes « Angle N » et « Micro N », sous une piste « Montage ». Les prises sont les "
    "clips choisis, ou les fichiers de `paths` ; la première sert de référence.",
)
async def multicam_sync(
    paths: Annotated[list[str] | None, Field(title="Fichiers des prises")] = None,
    seconds: Annotated[float, Field(title="Secondes analysées", gt=1, le=3600)] = 300,
    svarog: dict[str, Any] | None = None,
) -> str:
    if not svarog or not svarog.get("server"):
        return OUTSIDE
    lacking = sync.lacking()
    if lacking:
        raise RuntimeError(" ; ".join(lacking))
    view = await link.timeline(svarog)
    if plan.existing(view["tracks"]):
        raise RuntimeError("une multicam existe déjà : Ctrl+Z, ou retirez sa piste « Montage »")
    takes, files, lifted = await gathered(svarog, view, paths or [])
    if len(takes) < 2:
        raise RuntimeError("choisissez au moins deux prises sur la timeline")
    try:
        offsets = sync.aligned(files, seconds)
        ops = plan.sync_ops(takes, offsets, lifted)
    except (sync.Unsynced, plan.Refusal) as refused:
        raise RuntimeError(str(refused)) from refused
    await link.ask(svarog, [("timeline_edit", {"op": "batch", "ops": ops})])
    said = ", ".join(f"{take.name} {panel.seconds(at)}" for take, at in
                     zip(takes, plan.placed(offsets)))
    return f"{len(takes)} prises synchronisées : {said}."


async def gathered(svarog: dict[str, Any], view: dict[str, Any], paths: list[str]):
    """Les prises, leurs fichiers, et les clips d'origine à retirer : les
    fichiers de `paths`, importés, ou les clips choisis, dans l'ordre du
    choix."""
    lifted: list[str] = []
    if paths:
        imported = await link.ask(svarog, [("media_import", {"path": p}) for p in paths])
        media = [answer["media_id"] for answer in imported]
    else:
        clips = {clip["id"]: clip for clip in view["clips"]}
        lifted = [clip_id for clip_id in svarog.get("selection", []) if clip_id in clips]
        media = list(dict.fromkeys(clips[clip_id]["media_id"] for clip_id in lifted))
    described = await link.ask(svarog, [("media_info", {"media_id": m}) for m in media])
    takes, files = [], []
    for media_id, info in zip(media, described):
        streams = (info.get("info") or {}).get("streams", [])
        video = any(stream["kind"] == "video" for stream in streams)
        takes.append(plan.Take(media_id=media_id, name=info["file_name"], video=video))
        files.append(info["path"])
    return takes, files, lifted


@server.tool(
    title="Couper sur un angle",
    description="Coupe la piste « Montage » à la tête de lecture et y pose l'angle choisi, "
    "au même instant de la scène, jusqu'à la fin du plan.",
)
async def multicam_cut(
    angle: Annotated[int, Field(title="Angle", ge=1, le=9)],
    svarog: dict[str, Any] | None = None,
) -> str:
    if not svarog or not svarog.get("server"):
        return OUTSIDE
    view = await link.timeline(svarog)
    try:
        op = plan.cut_op(view, angle, Fraction(svarog.get("playhead") or "0"))
    except plan.Refusal as refused:
        raise RuntimeError(str(refused)) from refused
    await link.ask(svarog, [("timeline_edit", op)])
    return f"« Montage » passe sur l'angle {angle}."


if __name__ == "__main__":
    server.run("stdio")
