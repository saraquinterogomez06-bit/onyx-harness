# OnyxHarness

**Use a local model to explore a repo. Choose a different model for the patch.** See the diff, run checks and undo changes from the same Windows workspace.

[Download for Windows x64](https://github.com/saraquinterogomez06-bit/onyx-harness/releases/download/v0.2.2/OnyxHarness_0.2.2_x64-setup.exe) &nbsp; [Verify the installer](https://github.com/saraquinterogomez06-bit/onyx-harness/releases/download/v0.2.2/SHA256SUMS.txt) &nbsp; [Try the first task](#get-started-on-windows) &nbsp; [Build v0.2.5](docs/release-0.2.5.md)

## Pick up an interrupted task

**v0.2.5 preview** &middot; Choose **Prepare follow-up** after a failed chat turn. Review the original request and the files to check, choose a provider and send when ready. A draft stays local until you send it.

![A provider disconnects, Free Pool changes models and the user prepares an editable follow-up](docs/assets/update-0.2.5.gif)

*Real React interface with simulated provider events. The download above follows the latest published Windows release.*

| What you want to do | Where to start |
| --- | --- |
| Keep repository exploration local | Connect Ollama and assign a local model to the exploration role. Review which context goes to the model that edits files. |
| Keep working through a quota limit | Add eligible models to Free Pool. Choose the pool for one role or both. Provider quotas and terms apply. |
| Check an edit before moving on | Review the patch, run verification, then use the checkpoint if you need to undo it. |
| Bring an existing account | Use authorized sign-in where available or configure an API key in Settings. |

[Changes and test results](docs/release-0.2.5.md) &middot; [Changelog](CHANGELOG.md) &middot; [Checkpoints and chat recovery](docs/verification-0.2.5.md)

## Free Pool in the current stable release

**Free Pool works like [FreeLLMAPI](https://github.com/tashfeenahmed/freellmapi) in OnyxHarness.** If one model hits its limit, the next takes over.

**Prefer FreeLLMAPI?** Keep using its API at `http://localhost:3001/v1` with your unified key and the `openai` format.

OnyxHarness and FreeLLMAPI are independent projects.

![OnyxHarness v0.2.2 - Free Pool switches models at quota limits. FreeLLMAPI is still available via localhost.](docs/assets/update-0.2.2.gif)

Explore a repository, review a patch, and check the result in a browser alongside your chat. OnyxHarness runs its coding engine locally in Rust and gives you control over which models read the project and which model writes the changes.

### Streaming in v0.2.2

[Release notes](docs/release-0.2.2.md)

[Windows x64 installer](https://github.com/saraquinterogomez06-bit/onyx-harness/releases/download/v0.2.2/OnyxHarness_0.2.2_x64-setup.exe) · [SHA-256](https://github.com/saraquinterogomez06-bit/onyx-harness/releases/download/v0.2.2/SHA256SUMS.txt) · [Previous release](https://github.com/saraquinterogomez06-bit/onyx-harness/releases/tag/v0.2.1)

**Replies stream automatically** with direct providers, Free Pool and Pro pools. Existing profiles switch on upgrade. There is nothing to configure.

![The start of a reply in chat](docs/assets/v022-streaming.png)

**If a stream breaks**, the next available member receives the conversation and prior tool results. The chat replaces unfinished text and saves the completed reply once.

![A replacement provider continues the turn](docs/assets/v022-failover.png)

**Free Pool remains optional.** Choose it for Explorer, Architect or both. Your saved keys, priority order and routing strategy stay in place.

![The original routing controls in Free Pool](docs/assets/v022-routing.png)

The demo uses the React chat interface with simulated provider events. Regression tests use local SSE servers to interrupt a reply during a tool call and verify that the replacement produces a single result.

## Free Providers & Pools

**Choose a provider.** Open **Settings → Free Providers & Pools**. Search 11 providers by model or role. Follow the key link to the provider console. Select a model, enter your key and choose **Probar** to measure a short live request. Windows protects saved keys with DPAPI. For Cloudflare use `Account ID:API Token`.

![Provider catalog with the role filter and key controls](docs/assets/v020-catalog.png)

**Build your Free Pool.** Select models under **Free Pool & Pools**. Use the arrows to set priority and the checkbox to pause a member. You can also add a model from a connected ChatGPT or Claude account or a configured Ollama instance. Choose the pool for Explorer, Architect or both. The lightning selector above the send button assigns both roles.

![Three ordered providers in Free Pool](docs/assets/v020-pool.png)

**Choose a routing strategy.** Cascade follows priority. Round Robin rotates the starting provider. Smart routing checks estimated context and tool support on each request. When an endpoint fails, the next eligible provider receives the same conversation and tool results. The chat indicator tracks the current model and available members. All three strategies stream automatically.

![Automatic selection and priority controls](docs/assets/v020-smart.png)

**Control where your project goes.** Only include providers you trust with the request and its context. With approval enabled, OnyxHarness asks about remote destinations before routing. Quotas, tool support and availability vary by account. Trials may require credits and paid accounts can incur charges. [GitHub Models](https://docs.github.com/en/github-models) and [retired Groq IDs](https://console.groq.com/docs/deprecations) are marked for reference. Always check the chosen model.

**Free** includes the catalog, one Free Pool, three members and one key per provider. **OnyxHarness Pro** adds multiple keys per provider, unlimited pools and members, request counts, latency and cooldown totals. The public installer is the Free build.

*Screenshots show the React interface with sample accounts and routing state.*

## Free vs. Pro

**Free is available today. Pro · Coming soon.** Existing license holders can continue using eligible features in their licensed build. The Windows installer is the public Free build.

| Feature | Free | Pro |
| --- | --- | --- |
| Free Providers & Pools | 1 pool, 3 members, 1 key per provider | Unlimited pools, members and stacked keys, detailed telemetry |
| Directory, filters, manual setup, OAuth and agent suggestions | All 317 entries and unlimited suggestions | Included |
| Skills gallery, chat suggestions and visual checkpoints | All 208 skills and recent project checkpoints | Included |
| Active MCP servers | 3 at a time, keep additional configurations | No plan limit, subject to machine resources |
| Chat, model profiles, BYOK, Ollama, terminal, browser and project search | Included | Included |
| Patch review, /undo, code copy, Markdown export and per-turn usage | Included | Included |
| Auto-Verify | Automatic command detection and up to two repair rounds | Standard included. Planned project-specific lint, test and build steps will keep approvals and the two-round cap |
| Swarm | Pro only | Parallel comparison in licensed builds |
| MCP profiles per project | — | Planned. Switch sets when opening a project and duplicate a profile without secrets |
| Advanced statistics | — | Planned. Usage and savings trends by model, project and period |

![Free and Pro comparison with prices and planned features](docs/assets/v018-plans.png)

Model API usage is billed separately. Your workspace, saved MCP configurations and Free features stay available after a monthly license expires. Switch off a server to make room for a different one. See [license terms and existing prices](#license-options).

## v0.1.8 · MCP directory and chat suggestions

[Release notes](docs/release-0.1.8.md) · [Catalog and verification](docs/mcp-directory.md)

**Search 317 MCP servers in the desktop app.** Open **MCP servers** from the sidebar or type **/mcp**. Search for `PostgreSQL`, `GitHub` or `design`, then narrow the results by category. Select a server's icon to inspect its provider, source, transport and requirements.

![Explore the MCP directory with search, category filters and the active server count](docs/assets/v018-directory.png)

**Connect from the directory or the conversation.** Ask *“Review pull request #42 on GitHub and check the new sign-in flow.”* When GitHub is missing, choose **Connect** to authorize the integration, or **Ignore** to keep working with the available tools. Both choices keep the original request in the same turn. The engine looks up relevant entries locally.

![OnyxHarness suggests GitHub during a pull request review, with Connect and Ignore actions](docs/assets/v018-chat.png)

**Keep your setup.** Select **+** and review the requested access and any package command. For Filesystem, choose the one folder you want to share. For GitHub, create a scoped personal access token in your system browser and paste it into the protected field. Reopen **Connected** to check, pause or reconfigure a server. Choosing a replacement at the Free limit keeps the current connections when the new handshake fails.

**Connect a custom server.** Select **Add manually** and enter a local command such as `npx -y @modelcontextprotocol/server-memory` or a bare HTTPS MCP URL. Use the credential prompt for secrets. Local commands run with your Windows account's permissions. Install the runtime listed on the card first. Model and integration providers may require separate accounts or charge for use.

## v0.1.6 · Terminal, search and verification

- **Terminal and ✨ Fix in Chat.** Press **Ctrl+J** in chat to open a shell in your project. Run `cmd /c exit 7` in PowerShell. Click **Fix in Chat** to send the command, exit code and recent diagnostic lines to the agent. Your draft stays in the composer. Press **Ctrl+J** again to hide the session or **Ctrl+C** to interrupt a running command.
- **Project search.** Press **Ctrl+Shift+F**, type `TODO` and select a line to append its path and surrounding code to your draft. Search is literal and case-sensitive. Refine the query if you reach 150 matches. Press **Esc** to return to chat.
- **Auto-Verify.** Turn it on next to the chat box before asking for an edit. For example, a patch in `src/main.rs` runs `cargo check` in its crate. JavaScript packages with a build script use `npm run build` and Python projects use `pytest`. Review each command and folder when prompted. The agent can try two corrections in the same turn. Use **/undo** to restore the edited files together.

Auto-Verify starts off and remembers your choice. Its checks use your existing execution permissions. The terminal runs commands you enter directly. Review terminal output before sharing it with a provider. Fix in Chat masks common credentials, but custom secrets may still appear.

## Highlights from [v0.1.5](https://github.com/saraquinterogomez06-bit/onyx-harness/commit/ed41da433538058d1eeb7336cae3d2f8049430f7)

- **Start a chat.** Sign in with ChatGPT or Claude, or configure a free API or Ollama.
- **Find a file or command.** Type `@` to search your workspace or `/` to see commands. Use the arrow keys and Enter to choose.
- **Choose a model.** Switch between Auto Router, Explorer Only and Architect Only beside the send button. Check token usage and estimated savings below each reply when your provider reports them.
- **Review changes.** Expand the file count above the chat box to see what changed. Use `/undo` to restore the last edit.
- **Share your work.** Press **Ctrl+B** to open the browser and choose **Send URL to Chat** to add the current page to your draft. Copy individual code blocks or export the conversation as Markdown.

**Pro · Coming soon.** [Compare plans](#free-vs-pro).

## From a question to a verified patch

1. **Find the relevant code.** The Explorer reads the repository map, searches symbols, and selects files for the task. Assign it a fast, economical model.
2. **Make the change.** The Architect uses that focused context to propose edits. You can require approval before an action, review diffs and undo a change from the session.
3. **Check the result.** Open a local preview alongside the conversation. In AI Mode, review the page text or the screenshot before sharing it with the selected model.

The two roles can substantially reduce the number of tokens sent to the more expensive model. Savings depend on repository size, model pricing, cache hits and the task. The session view shows token usage when a provider reports it.

## License options

| Free | Pro Monthly | Pro Lifetime |
| :--- | :--- | :--- |
| **$0** | **€12.99/mo** | **€29.99** |
| Local workspace, Explorer and Architect | Everything in Free | Everything in Pro Monthly |
| BYOK, MCP servers, Skills and integrated browser | Parallel solution comparison with Pro strategies | The same Pro features with no subscription renewal |
| No activation file | Renew with a signed license valid for 32 days from issue | One signed license with no expiry |

**Free is available now.** This repository contains the Free application and its Rust engine. Pro is coming soon as a separate desktop distribution. See the EULA for redistribution terms.

Model providers bill separately. The price of a Pro license covers OnyxHarness features. A monthly license expires at the UTC timestamp printed in the license details. Import your renewed file in **Settings → OnyxHarness Pro**. Your workspace remains accessible after expiry.

## Local performance measurements

[Windows v0.2.5 measurements and methodology](docs/verification-0.2.5.md) cover installed startup, streaming, storage and release-mode Rust tests. The tables below preserve earlier measurements and their original scopes.

| Operation | Reported result | Scope |
| :--- | ---: | :--- |
| Rust message dispatch | **0,100 µs** | Median for text validation and local ID assignment across 10,000 calls |
| SQLite lookup | **0,0227 ms** | Median for a warm SQL query returning five rows |
| Base RAM | **~3,4 MB** | Project estimate for the base process. A measurement log and a breakdown of WebView memory are unavailable. |

The dispatch measurement ends before scheduling and model inference. The SQL measurement covers the database query alone.

### Message intake and application startup

| Measurement | OnyxHarness / Rust | Node.js or Electron control | Claude Code |
| :--- | :--- | :--- | :--- |
| Validate text and assign a local ID, 10,000 samples | p50 **0.100 µs**, p95 **0.200 µs**, p99 **0.200 µs** | Node.js p50 **0.200 µs**, p95 **0.600 µs**, p99 **1.100 µs** | No matching sample |
| Rust admission including the Tokio engine lock and event channel | **0–2 ms target**. Full test pending | No equivalent sample | No equivalent sample |
| Launch to first main window handle | **810.072 ms** · Carbon, one launch | Electron unmeasured | Unmeasured |
| Launch to first visible, enabled browser control | **3,167.447 ms** · same launch | Electron unmeasured | Unmeasured |
| Launch to usable workspace after history, local index and two render frames | Awaiting an instrumented release | Unmeasured | Unmeasured |

The Rust and Node controls used the same short message, 100 warmups and 10,000 timed calls. Rust used an optimized standalone test of the production admission function with empty lock and channel factories. Node used a standalone JavaScript control with a monotonic ID counter. Clock precision matters at this scale. The table excludes desktop IPC, scheduling, inference and rendering a reply. Node is a runtime control, not an Electron application.

Claude Code’s reported **~49 ms** is an external reference. Its version, fixture and timing boundaries are unknown, so a direct speedup estimate would be misleading. The [Claude Code changelog](https://code.claude.com/docs/en/changelog) distinguishes several kinds of startup and request latency. For a cross-agent comparison, record the same start event and ready condition on the same machine and workspace.

### Pro workspace measurements

Windows x64 · Intel Core i7-7700HQ · local temporary fixtures. Times below include the work inside the stated boundary. Setup, model calls and network requests are excluded.

| Operation | Median | p95 | Scope |
| :--- | ---: | ---: | :--- |
| SQLite: read five newest lessons | **0.0227 ms** | **0.0569 ms** | 300 warm SQL reads, five rows materialized |
| SQLite: read all 512 lessons | **0.3528 ms** | **0.6069 ms** | 300 warm SQL reads, all rows materialized |
| Two linked Git worktrees, serial | **1,679.794 ms** | — | Three runs, 96 private files per tree |
| Two linked Git worktrees, parallel | **1,153.982 ms** | — | Three runs, same files and Git options |
| RepoMap, 96 Rust, TypeScript and Python files | Pending | — | Empty and populated symbol caches measured separately |
| FuzzyPatcher | Pending | — | Patch rendering and full application timed separately |
| GitShadow | Pending | — | Initial checkpoint and subsequent snapshots timed separately |

In the Swarm benchmark, parallel worktree setup reduced median elapsed time by **31.3%** in the Git control. Git 2.56.1.windows.2 shared the local object database through detached linked worktrees. Each candidate received a private copy of the editable files, including uncommitted changes. The test checked isolation and removal after every run. The three serial samples were 1,679.794, 1,782.926 and 1,432.601 ms. The three parallel samples were 1,187.130, 1,153.982 and 913.361 ms. This measures Git plus file copying from Node, excluding the Rust scheduler, model inference and verification. The few-millisecond startup goal remains open.

The SQLite control used SQLite 3.54.1, a temporary disk database, WAL, synchronous NORMAL, a covering index and 512 rules for one project. It discarded 20 warmups per case. The five-row control uses LIMIT 5. Production scans up to 512 candidates to find five distinct matching rules. The **0.5 ms** goal applies to the complete Rust recall call, including project lookup, matching and deduplication. The SQL control alone cannot establish that result.

### Reproduce the measurements

Run the following from the repository root. The JavaScript controls require a recent Node.js with node:sqlite and Git on PATH. The Rust suite uses a disposable workspace. The full command may compile dependencies on a fresh machine.

~~~text
node onyx-core/tests/node-control.mjs
node onyx-core/tests/sqlite-control.mjs
node onyx-core/tests/worktree-control.mjs
cargo test --release -p onyx-core --test benchmark -- --ignored --nocapture --test-threads=1
~~~

For the short, dependency-free control, compile only onyx-core/tests/admission.rs as an optimized Rust 2021 test with rustc, then run that test binary with --nocapture. The release suite reports nearest-rank p50, p95 and p99 in nanoseconds. Its full dispatch test measures validation, the uncontended Tokio lock, task ID and event-channel creation before asynchronous scheduling. The indexing fixture contains 32 files per grammar. A separate correctness test rewrites a file while preserving length and modification time, then deletes it. A fresh cache does not flush the operating system file cache.

## Sign in from the desktop

In the welcome screen or **Settings**, choose **Continue with ChatGPT** or **Continue with Claude**. Approve access in your system browser. The desktop app uses a random loopback port and PKCE. It stores its own credentials in `the local application profile`. The connected indicator refers to the grant for OnyxHarness. Detected Codex and Claude Code sessions help identify accounts on this computer.

ChatGPT uses the [OpenAI desktop authorization flow](https://developers.openai.com/siwc/token-sharing-open-source/sign-in) and the Responses API. Plan permissions determine which models are available.

Claude requires an approved [linked billing application](https://platform.claude.com/docs/en/manage-claude/oauth-apps/linked-billing) and organization approval. For a private installation, register the loopback redirect and configure the operator’s HTTPS service URL with a trailing slash in `ONYX_CLAUDE_OAUTH_SERVICE` when packaging the app. The operator must provide the OAuth service and store client credentials on the server.

## Connect your tools

- **Bring your own key.** Choose a provider in Settings and assign a model to each role. For FreeLLMAPI, use an OpenAI-compatible endpoint, its base URL and a model ID your account can access. Provider availability and quotas apply.
- **MCP and Skills.** Connect an MCP server for external tools or save a repeatable workflow as a Skill. Review the proposed connection or procedure before saving.
- **Native browsing.** Open a tab with **+**, search files or enter a URL. Pick a personal profile to keep sessions locally or browse as a guest. Drag the divider to collapse chat back into its tab.
- **Language.** English is the default. Choose **Settings → Language → Español** to switch the interface on this device.

## Get started on Windows

Download the Free x64 installer from [GitHub Releases](https://github.com/saraquinterogomez06-bit/onyx-harness/releases), run it and follow the setup wizard. Open OnyxHarness, review the agreements, choose a workspace and configure a model provider. Try *“Find the entry point and explain which files handle a new message.”* Then open the project map to check the files the Explorer identified.

| Shortcut | Action |
| --- | --- |
| Ctrl+J | Show or hide the terminal |
| Ctrl+C | Interrupt a terminal command when no text is selected |
| Ctrl+Shift+F | Search project text |
| Esc | Close search and return to chat |
| Ctrl+B | Show or hide the browser |
| Ctrl+Shift+B | Toggle the sidebar |
| Ctrl+L | Focus the browser address bar |
| Shift+Enter | Start a new line in chat |


## How Pro activation will work

When Pro launches, use the issuer’s desktop distribution to activate an encrypted license. Public builds run Free and lack the decryption material for v2 licenses.

Select the **pro.bundle** file issued for your purchase and complete the Pro agreement. The desktop runtime checks the issuer's Ed25519 signature, authenticates the encrypted payload and validates the plan against UTC. Monthly access lasts 32 days from issue. Lifetime access has no expiry. Older, valid v1 licenses use their original public key and remain readable.

The v2 file uses ChaCha20-Poly1305 with a fresh nonce and a SHA-256-derived key. The signature covers the versioned header, nonce, ciphertext and authentication tag. Offline decryption requires key material on the client, so a distributed binary cannot guarantee secrecy against its owner. The issuer keeps the Ed25519 signing key private.

## Source layout

- **onyx-core** contains the Rust engine, repository indexing and license verifier.
- **src-tauri** connects desktop commands to the engine and manages native webviews.
- **src** contains the React, TypeScript and Tailwind interface.

Public source builds can run the Free tier without the issuer's keys. The private signing utility and issued bundles are excluded from public distribution.
