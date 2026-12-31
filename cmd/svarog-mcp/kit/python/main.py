"""{{titre}} : une extension Svarog (docs/extensions/).

Un serveur MCP sur stdio, écrit avec le SDK MCP officiel, version 2
(`pip install --user "mcp>=2"`). La fenêtre de Svarog le lance depuis ce
dossier, lit ses outils et en tire un formulaire par outil, puis appelle
l'outil avec les champs remplis, plus un objet `svarog` : le serveur où
monter, son jeton, le projet, la tête de lecture et les clips choisis.

Écris tes traces sur la sortie d'erreur, jamais sur la sortie standard,
qui porte MCP.
"""

from typing import Annotated, Any

from mcp.server.mcpserver import MCPServer
from pydantic import Field

server = MCPServer("{{nom}}", version="0.1.0")


def said(name: str, svarog: dict[str, Any]) -> str:
    """La phrase de l'outil : la tête de lecture et le compte des clips choisis."""
    playhead = svarog.get("playhead", "0/1")
    chosen = len(svarog.get("selection", []))
    return f"Bonjour {name} : tête de lecture à {playhead} s, {chosen} clip(s) choisi(s)."


@server.tool(
    title="Dire bonjour",
    description="Dit où en est la fenêtre : la tête de lecture et les clips choisis.",
)
def hello(
    name: Annotated[str, Field(title="Prénom")] = "monde",
    svarog: dict[str, Any] | None = None,
) -> str:
    """Le champ `svarog`, déclaré facultatif, n'est pas montré au formulaire."""
    return said(name, svarog or {})


if __name__ == "__main__":
    server.run("stdio")
