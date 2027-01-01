# OnyxHarness v0.1.9

![OnyxHarness · NEW UPDATE · v0.1.9 · Pro · Coming soon](assets/update-0.1.9.gif)

## New in v0.1.9

**208 skills in eight categories.** Open **Explore Skills** or type `/skills`. Search for a task such as inspecting a PostgreSQL query or reviewing React renders. Click the icon to read a procedure and **+** to install it as local Markdown. Open **Installed** to switch a skill on or off. Use **Create New** to write or import your own.

**Suggestions in chat.** When a task calls for a specialized workflow, the agent can offer a catalog entry with its name and description. Choose **Install** to use it immediately or **Ignore** to continue. The catalog ships in Spanish.

**Visual checkpoints.** Click **Checkpoints** above the chat box to see up to 20 recent edits for the current workspace, including the time and affected files. Selecting a row restores the state just before that edit, including rolling back later edits. OnyxHarness checks the files for external changes first. Existing approval preferences apply.

## Windows x64

Download **OnyxHarness_0.1.9_x64-setup.exe** and follow the setup wizard. Keep the WebView2 Runtime available. The skills catalog is included in the installer. Model usage depends on the provider you configure.

## Pro · Coming soon

The public Windows installer follows the Free distribution. Licensed builds verify the signature before activation, recognize UTF-8 markers and surrounding whitespace, and save a validated copy in app data after the agreement. Settings distinguishes an invalid signature, an expired subscription and a malformed file.

## Installer verification

| Windows x64 | v0.1.9 |
| --- | --- |
| Product and file version | 0.1.9 |
| Installer | [OnyxHarness_0.1.9_x64-setup.exe](https://github.com/saraquinterogomez06-bit/onyx-harness/releases/download/v0.1.9/OnyxHarness_0.1.9_x64-setup.exe) |
| Size | 6,923,101 bytes |
| Authenticode | Unsigned |
| SHA-256 | `2dbb41e53757b188c6a32eeed240c17d8f904cb94e804e518fe9cade360f838b` |

Run `Get-FileHash .\OnyxHarness_0.1.9_x64-setup.exe -Algorithm SHA256` in PowerShell from the download folder and compare it with [SHA256SUMS.txt](https://github.com/saraquinterogomez06-bit/onyx-harness/releases/download/v0.1.9/SHA256SUMS.txt).

## What we tested

- 51 Rust tests passed across the workspace. A separate local issuer test checked the production key pair, signed and reopened a temporary license, activated Pro features and rejected a modified signature.
- All 208 Markdown procedures were installed and reloaded in a temporary directory. Tests also covered duplicate installation, accepting and declining a suggestion, and multi-step restore with an external edit.
- The frontend build, Rust workspace checks and the Windows x64 installer build passed. We checked startup in an isolated profile.

## English desktop screenshots

### Explore 208 skills

![Browse the Skills gallery by category and see the install buttons on each card](assets/v019-directory.png)

### Search the catalog

![Find PostgreSQL workflows with instant search](assets/v019-search.png)

### Manage installed skills

![Inspect the installed skills and their active state](assets/v019-installed.png)

### Install from chat

![A React review in the Windows desktop app with a skill suggestion and Install and Ignore buttons](assets/v019-chat.png)

### Restore a checkpoint

![Recent changes with timestamps and file names in the chat toolbar](assets/v019-history.png)

Captured in the Windows desktop app with an isolated demo project and a local test provider. The Rust engine handled skill installation, chat suggestions and checkpoints.
