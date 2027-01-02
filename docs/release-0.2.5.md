# OnyxHarness v0.2.5

## Continue after an interruption

Choose **Prepare follow-up** in an interrupted turn. The composer opens with an editable request to verify the current state, a list of files to check and your original prompt. Review the changes, choose the next model and send when ready. The action appears when the composer is empty and the workspace is idle. Slash commands are excluded.

![Review the next request after a failed turn](assets/recovery-0.2.5.gif)

## Improvements

- The Windows bridge combines consecutive queued text fragments. It forwards the first available text without a timer. Draft resets and verification headings stay in order.
- The chat requests a local save during continuous streaming. A discarded pool attempt stays out of the stored reply.
- The follow-up action is available in English and Spanish. It uses up to 12 unique paths from the saved turn and leaves a typed draft alone.
- Settings, routing roles, existing checkpoints and the conversation database keep their current formats.

## Windows x64

The v0.2.5 package is staged for validation. [Current public installers](https://github.com/saraquinterogomez06-bit/onyx-harness/releases) remain available. Build this branch from the repository root with npm ci and npm run tauri -- build --bundles nsis. The product version is 0.2.5.

| File | SHA-256 |
| --- | --- |
| OnyxHarness_0.2.5_x64-setup.exe | c8b0d2cbbc974df6069e006d5fb4603d1bae77852e673b08d49ed2b14b175ecb |

To verify the file, run the following in the download directory and compare the printed digest with the row above.

~~~powershell
Get-FileHash -Algorithm SHA256 .\OnyxHarness_0.2.5_x64-setup.exe
~~~

## Tests and limitations

The Windows installer completed a clean installation in a separate directory. The installed executable matched the release binary with the expected NSIS marker. A separate v0.2.2 installation upgraded to the identical executable and retained a test file. The uninstaller removed the test application. Three launches reached the license screen with fresh profiles.

[Methods, results and remaining checks](verification-0.2.5.md) &middot; [Previous release](release-0.2.2.md)

The GIFs show the production React components in Edge with injected test events. In that scenario the first draft is discarded and its replacement appears once. No external model or account was contacted for the recording.
