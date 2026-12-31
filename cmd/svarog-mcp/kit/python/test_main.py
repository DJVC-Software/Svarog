"""Les épreuves de l'extension : `python3 -m unittest` dans ce dossier.

Le client MCP du SDK parle au serveur en mémoire, comme la fenêtre lui
parle par son tube : mêmes outils, mêmes schémas, mêmes réponses.
"""

import asyncio
import unittest

from mcp.client.client import Client

import main


async def listed_and_called():
    async with Client(main.server) as client:
        listed = await client.list_tools()
        svarog = {"playhead": "5/2", "selection": ["clip-1", "clip-2"]}
        result = await client.call_tool("hello", {"name": "Ana", "svarog": svarog})
        return listed, result


class Hello(unittest.TestCase):
    def test_the_tool_says_where_the_window_is(self):
        listed, result = asyncio.run(listed_and_called())
        self.assertEqual([tool.name for tool in listed.tools], ["hello"])
        self.assertFalse(result.is_error)
        text = result.content[0].text
        self.assertIn("Ana", text)
        self.assertIn("5/2", text)
        self.assertIn("2 clip(s)", text)


if __name__ == "__main__":
    unittest.main()
