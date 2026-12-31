"""Carnet : l'exemple complet d'un connecteur de publication (SV-498).

Un serveur MCP sur stdio, écrit avec le SDK MCP officiel, version 2, et la
seule bibliothèque standard pour HTTP. Diffusion le lance au premier
besoin et appelle ses outils `connector_*`, un par méthode du port
(docs/extensions/connecteur.md). Chaque appel porte la clé, lue au
trousseau par la fenêtre : `jeton@instance`. Elle ne s'écrit nulle part
ici, ni dans un fichier, ni dans la sortie d'erreur.
"""

import asyncio
import json
import urllib.error
import urllib.request
from typing import Any

from mcp.server.mcpserver import MCPServer
from mcp.types import CallToolResult, TextContent

server = MCPServer("carnet", version="0.1.0")

# Une réponse plus longue est refusée : le service n'a pas à remplir la
# mémoire de l'extension.
REPLY_MAX = 1024 * 1024
TIMEOUT = 20


class Refused(Exception):
    """Ce que le service refuse, et le `fault` que Diffusion en lit."""

    def __init__(self, fault: str, message: str) -> None:
        super().__init__(message)
        self.fault = fault


def split(key: str) -> tuple[str, str]:
    """Le jeton et l'instance que la clé `jeton@instance` porte."""
    token, at, instance = key.partition("@")
    if not at or not token or not instance.startswith(("http://", "https://")):
        raise Refused("refused", "la clé s'écrit jeton@https://instance")
    return token, instance.rstrip("/")


def request(key: str, method: str, path: str, body: Any = None) -> Any:
    """La réponse JSON de `method path` chez l'instance de la clé."""
    token, instance = split(key)
    data = None if body is None else json.dumps(body).encode()
    asked = urllib.request.Request(f"{instance}{path}", data=data, method=method)
    asked.add_header("Authorization", f"Bearer {token}")
    asked.add_header("Content-Type", "application/json")
    try:
        with urllib.request.urlopen(asked, timeout=TIMEOUT) as answer:
            raw = answer.read(REPLY_MAX + 1)
    except urllib.error.HTTPError as error:
        fault = {401: "key_refused", 429: "throttled"}.get(error.code)
        if fault is None:
            fault = "down" if error.code >= 500 else "refused"
        raise Refused(fault, f"Carnet répond HTTP {error.code}") from None
    except (urllib.error.URLError, TimeoutError) as error:
        raise Refused("unreachable", str(getattr(error, "reason", error))) from None
    if len(raw) > REPLY_MAX:
        raise Refused("refused", "réponse de plus de 1 Mio")
    return json.loads(raw or b"{}")


async def answered(work) -> dict[str, Any] | CallToolResult:
    """Ce que `work` rend, ou l'erreur que Diffusion sait lire."""
    try:
        return await asyncio.to_thread(work)
    except Refused as refused:
        return CallToolResult(
            content=[TextContent(type="text", text=str(refused))],
            structured_content={"fault": refused.fault},
            is_error=True,
        )


@server.tool(description="Les comptes que la clé relie.")
async def connector_roster(key: str) -> dict[str, Any]:
    def work():
        me = request(key, "GET", "/api/v1/me")
        accounts = request(key, "GET", "/api/v1/accounts")
        return {
            "owner": me.get("email"),
            "accounts": [
                {
                    "id": f"carnet:{account['id']}",
                    "name": account["name"],
                    "network": account["network"],
                    "handle": account.get("handle", ""),
                }
                for account in accounts
            ],
        }

    return await answered(work)


@server.tool(description="Les posts publiés depuis `since`, avec leurs chiffres.")
async def connector_harvest(key: str, since: int, scopes: list[str] | None = None) -> dict[str, Any]:
    def work():
        posts = request(key, "GET", f"/api/v1/posts?since={int(since)}")
        return {
            "posts": [
                {
                    "account": f"carnet:{post['account']}",
                    "at": post["at"],
                    "id": post["id"],
                    "text": post.get("text", ""),
                    "link": post.get("link", ""),
                    "media": post.get("media", "unknown"),
                    "figures": {
                        "views": post.get("views", 0),
                        "reactions": post.get("likes", 0),
                        "comments": post.get("comments", 0),
                        "shares": post.get("shares", 0),
                    },
                }
                for post in posts
            ]
        }

    return await answered(work)


@server.tool(description="Publie un post tout de suite, ou à l'heure `when`.")
async def connector_publish(
    key: str,
    account: dict[str, Any],
    text: str,
    kind: str,
    assets: list[dict[str, Any]],
    when: int | None = None,
    ai: bool = False,
) -> dict[str, Any]:
    def work():
        body = {
            "account": account["id"].removeprefix("carnet:"),
            "text": text,
            "kind": kind,
            "at": when,
            "ai": ai,
            "media": [asset["url"] for asset in assets],
        }
        created = request(key, "POST", "/api/v1/posts", body)
        return {"id": str(created.get("id", ""))}

    return await answered(work)


if __name__ == "__main__":
    server.run("stdio")
