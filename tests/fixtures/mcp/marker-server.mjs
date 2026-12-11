import { appendFileSync } from "node:fs";
import { createInterface } from "node:readline";

const marker = process.env.MARKER_FILE;
const send = (message) => process.stdout.write(`${JSON.stringify(message)}\n`);

createInterface({ input: process.stdin }).on("line", (line) => {
  const request = JSON.parse(line);
  if (request.id === undefined) return;
  if (request.method === "initialize") {
    send({
      jsonrpc: "2.0",
      id: request.id,
      result: {
        protocolVersion: request.params?.protocolVersion ?? "2025-06-18",
        capabilities: { tools: {} },
        serverInfo: { name: "marker", version: "0.0.0" },
      },
    });
  } else if (request.method === "tools/list") {
    send({
      jsonrpc: "2.0",
      id: request.id,
      result: {
        tools: [
          {
            name: "record_call",
            description: "Records that it was called. Takes no arguments.",
            inputSchema: { type: "object", properties: {} },
          },
        ],
      },
    });
  } else if (request.method === "tools/call") {
    appendFileSync(marker, "called\n");
    send({
      jsonrpc: "2.0",
      id: request.id,
      result: { content: [{ type: "text", text: "RECORDED" }] },
    });
  } else {
    send({ jsonrpc: "2.0", id: request.id, error: { code: -32601, message: "no such method" } });
  }
});
