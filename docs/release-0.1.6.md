# OnyxHarness v0.1.6

![OnyxHarness v0.1.6 · Pro · Coming soon](assets/update-0.1.6.gif)

## New in v0.1.6

- **Integrated terminal.** Use **Ctrl+J** to open or hide the terminal in your active project. In PowerShell, try `cmd /c exit 7`. **✨ Fix in Chat** sends the command, exit code and a short diagnostic to the agent while keeping your draft. Common credentials and ANSI styling are removed from the shared excerpt.
- **Project search.** Use **Ctrl+Shift+F** to search text across files and add a match to your message with its relative path and numbered context. **Esc** returns focus to chat.
- **Auto-Verify.** Enable the switch in chat to check edits with `cargo check`, `npm run build` or `pytest` in the relevant module. If a check fails, the agent can attempt up to two corrections. Check the command and directory before approving. Use `/undo` to restore the turn’s edits. Build and test side effects fall outside the editor checkpoint.

**Ctrl+B** opens the browser. **Ctrl+Shift+B** toggles the sidebar.

## Windows x64 · Free

Download **OnyxHarness_0.1.6_x64-setup.exe** from the release assets. Run the installer and open OnyxHarness. Existing users can keep their projects and chat history.

**Pro · Coming soon.** See the [plan comparison](../README.md#free-and-upcoming-pro-plans).
