"""Marqueur : l'extension d'exemple de Svarog (SV-408, ADR 0019).

Un serveur MCP sur stdio, écrit avec le SDK MCP officiel (`pip install
mcp`, version 2). La fenêtre de Svarog le lance depuis ce dossier, lit son
outil par `tools/list`, en tire un formulaire, et l'appelle avec les
champs remplis plus un objet `svarog` réservé : le serveur de Svarog, son
jeton, le projet, la tête de lecture et la sélection.

L'outil monte comme un agent : il se connecte au serveur de Svarog et
appelle `timeline_edit`. Le marqueur entre dans l'historique du projet,
la fenêtre le voit arriver, et Ctrl+Z le défait.
"""

from typing import Annotated, Any, Literal

import httpx2
from mcp.client.client import Client
from mcp.client.streamable_http import streamable_http_client
from mcp.server.mcpserver import MCPServer
from pydantic import Field

server = MCPServer("marqueur", version="0.1.0")


class Bearer(httpx2.Auth):
    """Le jeton du serveur de Svarog, présenté à chaque requête."""

    def __init__(self, token: str) -> None:
        self.token = token

    def auth_flow(self, request: httpx2.Request):
        request.headers["Authorization"] = f"Bearer {self.token}"
        yield request


@server.tool(
    title="Poser un marqueur",
    description="Pose un marqueur à la tête de lecture.",
)
async def place_marker(
    label: Annotated[str, Field(title="Libellé")] = "Repère",
    color: Annotated[
        Literal["red", "orange", "yellow", "green", "blue", "purple"],
        Field(title="Couleur"),
    ] = "orange",
    svarog: dict[str, Any] | None = None,
) -> str:
    """Pose le marqueur `label`, de couleur `color`, à la tête de lecture."""
    if not svarog:
        return "Lancée hors de Svarog : aucun serveur où monter."
    token = svarog.get("token")
    auth = Bearer(token) if token else None
    operation = {
        "op": "set_marker",
        "at": svarog["playhead"],
        "label": label,
        "color": color,
    }
    async with httpx2.AsyncClient(auth=auth) as http:
        transport = streamable_http_client(svarog["server"], http_client=http)
        async with Client(transport) as svarog_client:
            result = await svarog_client.call_tool("timeline_edit", operation)
    if result.is_error:
        said = " ".join(block.text for block in result.content if hasattr(block, "text"))
        raise RuntimeError(f"Svarog refuse le marqueur : {said}")
    return f"Marqueur « {label} » posé."


if __name__ == "__main__":
    server.run("stdio")
