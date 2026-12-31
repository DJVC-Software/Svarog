// Ce que la fenêtre de Svarog lance : le serveur de `server.mjs` sur stdio.

import { StdioServerTransport } from "@modelcontextprotocol/sdk/server/stdio.js";

import { build } from "./server.mjs";

await build().connect(new StdioServerTransport());
