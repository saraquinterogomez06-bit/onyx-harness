# Windows v0.2.5 verification

## What changed when a reply was interrupted?

A continuous stream used to restart a 600 ms timer on every update. The chat now keeps the first deadline for a group of changes. A new task and a completed task still request an immediate write. IndexedDB stores committed text. A pool member's temporary answer lives separately until it succeeds. A crash can still lose the newest unwritten changes.

The recovery action prepares a new message from the original prompt and up to 12 unique paths reported in the turn. It excludes tool logs and provider drafts. Review it before sending, especially after a terminal command, a browser action or a request with an attachment. Reattach any required image. Inspect the worktree and checkpoints to confirm what already ran. A model can still repeat a command after you send the message.

## Measurements

| Fixture | v0.2.2 main | v0.2.5 | Scope |
| --- | ---: | ---: | --- |
| 40 text events, 4 ASCII bytes each, 50 ms apart | 0 of 160 bytes | 160 of 160 bytes | One IndexedDB sample during streaming in Edge. Timing varies. The test requires progress before the final event. |
| 32,768 queued pool fragments of four bytes | 32,768 events forwarded individually by design | 128 payloads, identical text | Rust queue test. The first ready fragment is sent without waiting for more. |

These counts measure persistence and traffic between Rust and the UI. A provider sending one fragment at a time may see no batching. The receiver combines up to 256 consecutive ready fragments, stops after reaching 16 KiB, and keeps draft and committed events separate. A single event can exceed that size.

### Installed Windows x64 app

| Version | Three launches to license screen (seconds) | Median | Median CPU time | Highest peak working set |
| --- | --- | ---: | ---: | ---: |
| 0.2.2 | 6.035, 11.779, 5.908 | 6.035 s | 343.8 ms | 32.28 MiB |
| 0.2.5 | 4.247, 4.6, 4.517 | 4.517 s | 265.6 ms | 32.48 MiB |

The NSIS installers ran silently with /S /NS and separate /D destinations. Each measurement used the installed executable with --startup-bench, an empty working directory and fresh TEMP, TMP and WebView2 data directories. The app reported success after configuration and two animation frames. CPU uses GetProcessTimes and memory uses GetProcessMemoryInfo for the main process only. WebView2 subprocesses are excluded. The build host was also compiling during some measurements. Three launches in sequence do not establish a general speedup. One launch inside a restricted test environment timed out after 75 seconds. The installed binary started three times in the normal desktop environment.

### Installer and upgrade

The two test setups used their own empty directories in an isolated Windows profile. The 0.2.2 installer matched its existing checksum. Running the 0.2.5 installer over that copy preserved a marker file placed in the test directory. The updated executable matched the freshly installed 0.2.5 binary byte for byte. The silent uninstaller removed the executable. This covers the application files. A separate account with live OAuth grants, paid features and saved projects still needs validation.

### Release-mode engine tests

| Workload | Samples | p50 | p95 |
| --- | ---: | ---: | ---: |
| Dispatch to local event channel | 10,000 | 200 ns | 300 ns |
| Five matches in 512 memory entries | 300 | 151.5 us | 274.5 us |
| RepoMap, 96 files, empty cache | 10 | 7.626 ms | 8.115 ms |
| RepoMap, 96 files, warm | 10 | 6.627 ms | 8.421 ms |
| Apply patch and write checkpoint | 11 | 30.912 ms | 46.148 ms |
| Two worktrees and private copies | 5 | 754.080 ms | 1053.430 ms |

## Coverage and open checks

| Surface | Evidence | Further verification |
| --- | --- | --- |
| Rust engine, roles, context, model switching | Routing and charge tests, repository map, session restart, three streaming protocols | Long tasks on live providers |
| Direct APIs, Ollama format, Free Pool, Pro pools | Local HTTP/SSE tests, quota cooldown, member selection, failed tool stream, prior result reuse, protected key round trip | Real quotas, OAuth renewal, local model inference and paid accounts |
| Patches, verifier, worktrees, checkpoints | Atomic patch rejection, external changes, real verifier, undo, parallel worktree isolation | Recovery with externally modified large projects |
| Terminal, embedded browser and permissions | Interactive terminal, command policy, HTTP address validation, dialog correlation | Full native browsing and terminal workflow after an upgrade |
| MCP and Skills | Catalog, temporary stdio / HTTP servers, failed handshake, credential storage, installation tests | Third-party services and external account grants |
| Free and Pro | Configuration limits, access checks, memory, parallel workers and saved profiles | Licensed Pro activation and live billing. The issuer-only test requires private signing material and was skipped. |
| Chat and storage | Edge running React with mocked IPC and real IndexedDB, local Rust stream tests | Forced power loss and long-running real agent sessions |
| Windows distribution | x64 NSIS, installed payload comparison, first screen, isolated uninstall | Migration of live account settings |

64 Rust tests passed in the default workspace run, 5 additional opt-in benchmarks passed and 4 Node tests passed. The baseline had 4 desktop and 56 core unit tests. Remote model quality, task completion time, billed tokens, money saved and retention were not measured. The local fixtures make zero billable requests.

## Reproduce

From the repository root on Windows with the desktop prerequisites, Edge and Playwright installed for the test runner:

~~~powershell
npm ci
npm install --no-save --package-lock=false playwright
npm run build
node --test src/catalog.test.mjs src/terminalProtocol.test.mjs
cargo test --locked --workspace -- --nocapture
cargo test --release --locked -p onyx-core --test benchmark -- --ignored --nocapture --test-threads=1
node tests/recovery.cjs
npm run tauri -- build --bundles nsis
~~~

For the browser control, export the tracked src directory of commit c4ffbec10b into a separate folder. Set APP_DIR to the directory containing src and run node tests/recovery.cjs --baseline. Clear APP_DIR and run the test again. Both runs use the same dependencies, CSS, mocked desktop events and a fresh browser context. Check the logged byte count. The current run also checks draft removal, one committed reply, recovery and protection of a new edit.

## Product comparison

[Aider](https://aider.chat/docs/usage/commands.html) lets developers switch models with /model and undo edits. [Claude Code](https://code.claude.com/docs/en/how-claude-code-works) exposes checkpoints and permission controls. OnyxHarness combines routing by role, pool failover and a reviewable follow-up inside the desktop thread. The recorded comparison above uses two versions of OnyxHarness. The measurements use local fixtures so every run can use the same event sequence.
