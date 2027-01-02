"""Le lien au serveur de Svarog, en MCP sur HTTP, avec le jeton de l'objet
`svarog` : le paquet monte comme un agent, et ce qu'il écrit entre dans
l'historique du projet (docs/extensions/README.md, § 6).
"""

import json
from typing import Any

import httpx2
from mcp.client.client import Client
from mcp.client.streamable_http import streamable_http_client

# Assez de pages pour un long montage, assez peu pour répondre vite.
PAGES_MAX = 20


class Refused(RuntimeError):
    """Un refus du serveur de Svarog, dit tel qu'il l'a dit."""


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
    async with httpx2.AsyncClient(auth=Bearer(token) if token else None, timeout=120) as http:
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
        raise Refused(refused)
    return answers


def answer(result: Any) -> Any:
    """Le contenu structuré de `result`, sinon son texte lu en JSON."""
    if result.structured_content is not None:
        return result.structured_content
    text = "".join(getattr(block, "text", "") for block in result.content)
    return json.loads(text) if text else None


async def timeline(svarog: dict[str, Any]) -> dict[str, Any]:
    """La timeline entière : ses pistes et tous ses clips, toutes pages lues."""
    clips, tracks, cursor = [], [], None
    for _ in range(PAGES_MAX):
        arguments = {"limit": 100} if cursor is None else {"limit": 100, "cursor": cursor}
        [page] = await ask(svarog, [("timeline_inspect", arguments)])
        if not tracks:
            tracks = page["tracks"]
        clips.extend(page["clips"])
        cursor = page.get("next_cursor")
        if cursor is None:
            break
    return {"tracks": tracks, "clips": clips}
