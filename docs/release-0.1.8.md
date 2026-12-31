# OnyxHarness v0.1.8

![OnyxHarness · NEW UPDATE · v0.1.8 · Pro · Coming soon](assets/update-0.1.8.gif)

## New in v0.1.8

Search **317 MCP servers**, check their origin and connect from the directory or the current chat. Try *“Review pull request #42 on GitHub”*, *“Inspect the Supabase schema”* or *“Read the Notion project brief”*. Choose **Connect** to set up a server or **Ignore** to continue the task with the tools you already have.

- **MCP servers** now has Explore, Connected and Add manually. Search by name, provider or keyword, filter by category and see the tool count of each connected server.
- **Free** supports three active servers at a time. Save additional configurations and switch without retyping credentials. A failed replacement leaves your existing connections available.
- **Local setup** shows commands and permissions before package execution. Remote servers support bearer tokens and compatible browser-based OAuth providers. Windows protects saved credential fields using DPAPI.
- The dark interface includes a compact chat suggestion, project tools, accessible keyboard focus and a Free vs. Pro comparison. The integrated terminal, search, Auto-Verify, /undo, model profiles and Markdown export remain available in Free.

## Windows x64

Download **OnyxHarness_0.1.8_x64-setup.exe** and follow the setup wizard. Keep WebView2 Runtime available. Hosted integrations use HTTPS. Local servers require the runtime on their card, such as Node.js, uv or Docker Desktop. Some providers require an account or paid access. Model providers bill separately.

## Catalog checks

317 source-linked entries · 114 successful handshakes (110 hosted and 4 local) · 185 authorization challenges · 18 local launches pending. Handshakes test protocol negotiation and tool discovery. Provider account workflows are separate. See [connection details](mcp-directory.md).

## Pro · Coming soon

Existing licensed editions keep Swarm and gain unlimited active MCP servers while the license is valid. Project MCP profiles, advanced verification sequences and usage trends are planned. The installer is the public Free edition.


## Installer verification

| Windows x64 | v0.1.8 |
| --- | --- |
| Product and file version | 0.1.8 |
| Installer | [OnyxHarness_0.1.8_x64-setup.exe](https://github.com/saraquinterogomez06-bit/onyx-harness/releases/download/v0.1.8/OnyxHarness_0.1.8_x64-setup.exe) |
| Size | 6,852,408 bytes |
| Authenticode | Unsigned |
| SHA-256 | `89f313de27efcd8d76db0133d9e59fa51d4d9463ff734d4c278cb4b0c078123f` |

From PowerShell in your download folder, run `Get-FileHash .\OnyxHarness_0.1.8_x64-setup.exe -Algorithm SHA256` and compare the result with the value above.

## What we tested

- 48 Rust tests passed across the desktop and engine, including the Free quota, replacement rollback, saved configurations, credential protection, lifetime and expiring plans, stdio and local HTTP/SSE fixtures. Five benchmark cases were skipped.
- Directory and search tests covered unique IDs, names, targets, metadata, icons and all six filters. We tested the directory, search, a narrow window, the suggestion card and plans in Windows WebView2. We captured the screenshots in a desktop test build with an isolated demo workspace, the production UI and the Rust engine. We used no personal profile or live provider account.
- The x64 payload extracted from the NSIS installer reached the license screen in an isolated startup probe and exited with code 0. The public executable and the packaged executable differ only in Tauri's installer marker.
- Provider-specific OAuth sign-in, paid tools, live model conversations, clean installation and upgrading an existing Windows profile still need end-to-end testing.

## English desktop screenshots

### Explore the directory

![Explore the directory](assets/v018-directory.png)

### Search for a server

![Search for a server](assets/v018-search.png)

### Connect without leaving the conversation

![Connect without leaving the conversation](assets/v018-chat.png)

### Compare plans

![Compare plans](assets/v018-plans.png)

Captured in the Windows desktop app using an isolated demo workspace. The GitHub prompt illustrates a review request. No repository connection or model account was necessary to display the suggestion.
