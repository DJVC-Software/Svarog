// Les épreuves de l'extension : `npm test` dans ce dossier.
//
// Le client MCP du SDK parle au serveur en mémoire, comme la fenêtre lui
// parle par son tube : mêmes outils, mêmes schémas, mêmes réponses.

import assert from "node:assert/strict";
import { test } from "node:test";

import { Client } from "@modelcontextprotocol/sdk/client/index.js";
import { InMemoryTransport } from "@modelcontextprotocol/sdk/inMemory.js";

import { build } from "./server.mjs";

test("l'outil dit où en est la fenêtre", async () => {
  const [near, far] = InMemoryTransport.createLinkedPair();
  await build().connect(far);
  const client = new Client({ name: "epreuve", version: "0.0.0" });
  await client.connect(near);
  const { tools } = await client.listTools();
  assert.deepEqual(
    tools.map((tool) => tool.name),
    ["hello"],
  );
  const svarog = { playhead: "5/2", selection: ["clip-1", "clip-2"] };
  const result = await client.callTool({ name: "hello", arguments: { name: "Ana", svarog } });
  assert.notEqual(result.isError, true);
  assert.match(result.content[0].text, /Ana.*5\/2.*2 clip\(s\)/);
  await client.close();
});
