"""Plans : l'exemple complet d'un onglet fait de blocs (SV-498).

Un serveur MCP sur stdio, écrit avec le SDK MCP officiel, version 2. La
fenêtre de Svarog appelle `panel_render` quand l'onglet s'ouvre, après
chaque bouton et sur Actualiser ; l'outil lit la timeline par le serveur
de Svarog (`timeline_inspect`) et rend des blocs que la fenêtre dessine
dans son style (docs/extensions/blocs.md). Le bouton appelle
`mark_long`, qui pose un marqueur sur chaque plan trop long : il entre
dans l'historique, et Ctrl+Z le défait.
"""

import json
from fractions import Fraction
from typing import Annotated, Any

import httpx2
from mcp.client.client import Client
from mcp.client.streamable_http import streamable_http_client
from mcp.server.mcpserver import MCPServer
from pydantic import Field

server = MCPServer("plans", version="0.1.0")

# Assez de pages pour un long montage, assez peu pour répondre vite.
PAGES_MAX = 20
LONG = 4.0


class Bearer(httpx2.Auth):
    """Le jeton du serveur de Svarog, présenté à chaque requête."""

    def __init__(self, token: str) -> None:
        self.token = token

    def auth_flow(self, request: httpx2.Request):
        request.headers["Authorization"] = f"Bearer {self.token}"
        yield request


async def ask(svarog: dict[str, Any], calls: list[tuple[str, dict[str, Any]]]) -> list[Any]:
    """La réponse de chaque outil de Svarog de `calls`, dans l'ordre."""
    token = svarog.get("token")
    answers, refused = [], None
    async with httpx2.AsyncClient(auth=Bearer(token) if token else None) as http:
        transport = streamable_http_client(svarog["server"], http_client=http)
        async with Client(transport) as svarog_client:
            for tool, arguments in calls:
                result = await svarog_client.call_tool(tool, arguments)
                if result.is_error:
                    said = " ".join(getattr(block, "text", "") for block in result.content)
                    refused = f"Svarog refuse {tool} : {said}"
                    break
                answers.append(answer(result))
    # Levée hors du client : dedans, elle sortirait enveloppée dans un
    # groupe d'exceptions.
    if refused:
        raise RuntimeError(refused)
    return answers


def answer(result: Any) -> Any:
    """Le contenu structuré de `result`, sinon son texte lu en JSON."""
    if result.structured_content is not None:
        return result.structured_content
    text = "".join(getattr(block, "text", "") for block in result.content)
    return json.loads(text) if text else None


async def shots(svarog: dict[str, Any]) -> list[dict[str, Any]]:
    """Les plans vidéo de la timeline, dans l'ordre : piste, début, durée."""
    clips, tracks, cursor = [], {}, None
    for _ in range(PAGES_MAX):
        arguments = {"limit": 100} if cursor is None else {"limit": 100, "cursor": cursor}
        [page] = await ask(svarog, [("timeline_inspect", arguments)])
        for track in page["tracks"]:
            tracks[track["track_id"]] = track
        clips.extend(page["clips"])
        cursor = page.get("next_cursor")
        if cursor is None:
            break
    video = [clip for clip in clips if tracks.get(clip["track_id"], {}).get("kind") == "video"]
    video.sort(key=lambda clip: Fraction(clip["position"]))
    return [
        {
            "track": tracks[clip["track_id"]]["name"],
            "at": clip["position"],
            "start": float(Fraction(clip["position"])),
            "length": float(Fraction(clip["duration"])),
        }
        for clip in video
    ]


def duration(value: float) -> str:
    """Une durée à la française : « 2,5 s »."""
    return f"{value:.1f}".replace(".", ",") + "\u00a0s"


def clock(value: float) -> str:
    """Un instant en m:ss, comme les listes de Svarog."""
    whole = int(value)
    return f"{whole // 60}:{whole % 60:02d}"


def blocks(found: list[dict[str, Any]]) -> list[dict[str, Any]]:
    """Les blocs de l'onglet pour les plans `found`."""
    if not found:
        return [{"type": "text", "text": "Aucun plan vidéo sur la timeline.", "style": "detail"}]
    total = sum(shot["length"] for shot in found)
    long = [shot for shot in found if shot["length"] > LONG]
    summary = f"{len(found)} plans · {duration(total / len(found))} en moyenne"
    return [
        {"type": "text", "text": summary, "style": "title"},
        {
            "type": "text",
            "text": f"{len(long)} plan(s) de plus de {duration(LONG)}.",
            "style": "told" if long else "detail",
        },
        {
            "type": "chart",
            "shape": "bars",
            "title": "Durée des plans",
            "unit": "s",
            "points": [
                {"label": f"Plan {rank}", "value": round(shot["length"], 1)}
                for rank, shot in enumerate(found, start=1)
            ],
        },
        {
            "type": "table",
            "columns": ["Plan", "Piste", "Début", "Durée"],
            "rows": [
                [str(rank), shot["track"], clock(shot["start"]), duration(shot["length"])]
                for rank, shot in enumerate(found[:200], start=1)
            ],
        },
        {
            "type": "buttons",
            "buttons": [
                {
                    "label": f"Marquer les plans de plus de {duration(LONG)}",
                    "tool": "mark_long",
                    "arguments": {"seconds": LONG},
                    "primary": True,
                }
            ],
        },
    ]


@server.tool(description="Les blocs de l'onglet Plans.")
async def panel_render(svarog: dict[str, Any] | None = None) -> dict[str, Any]:
    if not svarog or not svarog.get("server"):
        text = "Lancée hors de Svarog : aucun projet à lire."
        return {"blocks": [{"type": "text", "text": text, "style": "told"}]}
    try:
        found = await shots(svarog)
    except RuntimeError as refused:
        # Un refus de Svarog se lit dans l'onglet, à la place des blocs.
        return {"blocks": [{"type": "text", "text": str(refused), "style": "told"}]}
    return {"blocks": blocks(found)}


@server.tool(
    title="Marquer les plans longs",
    description="Pose un marqueur au début de chaque plan vidéo plus long que `seconds`.",
)
async def mark_long(
    seconds: Annotated[float, Field(title="Secondes")] = LONG,
    svarog: dict[str, Any] | None = None,
) -> str:
    if not svarog or not svarog.get("server"):
        return "Lancée hors de Svarog : aucun projet où marquer."
    long = [shot for shot in await shots(svarog) if shot["length"] > seconds]
    operations = [
        ("timeline_edit", {"op": "set_marker", "at": shot["at"], "label": "Plan long", "color": "orange"})
        for shot in long
    ]
    await ask(svarog, operations)
    return f"{len(long)} marqueur(s) posé(s)."


if __name__ == "__main__":
    server.run("stdio")
