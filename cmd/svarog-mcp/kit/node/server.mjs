// {{titre}} : une extension Svarog (docs/extensions/).
//
// Un serveur MCP, écrit avec le SDK MCP officiel. La fenêtre de Svarog le
// lance depuis ce dossier (`main.mjs`), lit ses outils et en tire un
// formulaire par outil, puis appelle l'outil avec les champs remplis, plus
// un objet `svarog` : le serveur où monter, son jeton, le projet, la tête
// de lecture et les clips choisis.
//
// Écris tes traces avec `console.error`, jamais `console.log` : la sortie
// standard porte MCP.

import { McpServer } from "@modelcontextprotocol/sdk/server/mcp.js";
import { z } from "zod";

/** La phrase de l'outil : la tête de lecture et le compte des clips choisis. */
export function said(name, svarog = {}) {
  const playhead = svarog.playhead ?? "0/1";
  const chosen = (svarog.selection ?? []).length;
  return `Bonjour ${name} : tête de lecture à ${playhead} s, ${chosen} clip(s) choisi(s).`;
}

/** Le serveur et son outil. */
export function build() {
  const server = new McpServer({ name: "{{nom}}", version: "0.1.0" });
  server.registerTool(
    "hello",
    {
      title: "Dire bonjour",
      description: "Dit où en est la fenêtre : la tête de lecture et les clips choisis.",
      inputSchema: {
        name: z.string().default("monde").describe("Prénom"),
        // Déclaré facultatif, il n'est pas montré au formulaire.
        svarog: z.object({}).passthrough().optional(),
      },
    },
    async ({ name, svarog }) => ({
      content: [{ type: "text", text: said(name, svarog) }],
    }),
  );
  return server;
}
