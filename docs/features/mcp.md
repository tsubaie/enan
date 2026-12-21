# Remote MCP

Phase 0 transport spike for [issue #159](https://github.com/tsubaie/enan/issues/159). Only the test application mounts the adapter. The marker tests extension propagation, not authentication.

- **MCP-S01** The normal application returns 404 for GET and POST `/mcp`.
- **MCP-S02** An unprefixed test-only POST `/mcp` bridges Laravel requests and responses to the official `rmcp` Streamable HTTP service in process. Two JSON-RPC `initialize` calls through the same service must each receive their own request ID and server-side marker, with no MCP session or tools advertised.

Tests: `tests/suite/mcp.rs`.
