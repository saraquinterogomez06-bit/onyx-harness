# MCP directory · 0.1.8

The [versioned directory](../src/catalog.json) is shared by the desktop UI and Rust. The directory is local, with no background requests for product listings or icons. The desktop client connects to an MCP server after a user action or when resuming an enabled server. The first run of a local package can download dependencies.

## Evidence and scope

The 317 records have distinct names, stable IDs and connection targets. The review used the [MCP Registry](https://registry.modelcontextprotocol.io/), project repositories, official product documentation and package registries. A registry listing identifies the publisher. It is not a security review. Each `source` points to the underlying documentation or provider page. Registry records include a `registry` name. For example, [Linear](https://mcp.linear.app/docs) documents its remote server. [GitHub](https://github.com/github/github-mcp-server) documents its endpoint and token option. [The reference servers](https://github.com/modelcontextprotocol/servers) document local examples.

The review checked provider or project pages for 317 entries, including 276 with registry metadata. Where the source is a reference implementation, we checked the project documentation and package instead of relying on the directory description. The snapshot reports the following results.

| Probe | Count | What passed |
| --- | ---: | --- |
| Remote handshake | 110 | Streamable HTTP initialization and a tools list without user credentials |
| Local handshake | 4 | stdio initialization and a tools list in disposable folders |
| Access required | 185 | A remote request returned HTTP 401 or 403. An authorized session is needed to finish testing |
| Remaining local launches | 18 | Installation instructions and configuration checked. No successful handshake recorded |

The **114 successful handshakes** did not exercise tool actions, provider accounts, write permissions or billing. The 185 access responses include servers that may also require roles, subscriptions or organization approval. The **18 remaining local entries** can have additional setup requirements. Server behavior and access rules can change. HTTP checks used a short-lived client and the connection settings in this snapshot. Each record includes a review date, origin, provider, verification status, transport, requirements and authentication hint. Community labels also cover publishers whose official relationship to the service was not established.

The local probes ran Filesystem, Playwright, Memory and Sequential Thinking. The four processes returned 18, 25, 9 and 1 tools respectively. The desktop tests used an isolated project and local fixtures for HTTP, legacy SSE and failed replacement. We did not use private provider accounts in those tests.

**Authentication details.** A credentials response is an HTTP challenge, not a successful login. The UI can offer a bearer field or browser authorization based on the endpoint. The token prompt is password-masked. Windows DPAPI protects saved variable values. The user must still approve the provider or enter the token.

## Quick connection

- For local servers install **Node.js LTS** for `npx`, **uv** for `uvx` or **Docker Desktop** for a Docker command. Open the integration details before launching. Pinned package versions appear in `target`. Some tools require a pre-existing CLI login, database or cluster profile.
- For a local file or folder, supply the path when asked. Filesystem receives the selected folder. The process itself runs with your account's permissions.
- Use the dedicated credential field. The system browser opens the configured key page for integrations that have one. On Windows the app seals saved MCP environment values with DPAPI for the current Windows user. Existing `env:VARIABLE` references are supported. Keep credentials out of commands, URLs and prompts.
- OAuth support covers HTTPS providers with discovery, dynamic client registration, compatible scopes and PKCE. The browser returns to a loopback callback. Cancel in the app or retry if the callback expires. A provider with fixed client registration, extra scopes or a custom authorization scheme may require an independently issued access token or manual setup. Check provider details before authorizing. Reconfigure an expired credential in **Connected**.
- A server becomes active after MCP initialization and tool discovery. The Free limit is enforced in Rust. If you have more saved servers from an older profile, they remain available. On a new Free session the engine starts at most three. Free keeps standard Auto-Verify, per-turn metrics, local chat and manual configuration.

## Maintaining the list

Keep one record per integration. Use the provider's endpoint or a pinned package version, document extra arguments and never put secret values in the catalog. For community entries include the upstream source and check both the publisher domain and the tool list. Store the platform, date and result of the probe with the entry. Use a category glyph when the brand is unavailable. The bundled local brand symbols come from [Simple Icons](https://github.com/simple-icons/simple-icons) under [CC0](https://github.com/simple-icons/simple-icons/blob/develop/LICENSE.md). Brands belong to their owners. Their presence identifies the integration.

Run `node --test src/catalog.test.mjs` and `cargo test --locked -p onyx-core ext::` to validate the snapshot without connecting to third parties. To reproduce an HTTP check, use a fresh unauthenticated MCP client, send `initialize`, then `notifications/initialized`, then `tools/list` with the negotiated session ID and version. Record an authorization challenge separately. Stop at discovery. Tool calls require a separate task.
