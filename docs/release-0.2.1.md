![OnyxHarness v0.2.1 · Live streaming for Free Pool](assets/update-0.2.1.gif)

## New in v0.2.1

[Download the Windows x64 installer](https://github.com/saraquinterogomez06-bit/onyx-harness/releases/download/v0.2.1/OnyxHarness_0.2.1_x64-setup.exe) · [SHA-256 checksum](https://github.com/saraquinterogomez06-bit/onyx-harness/releases/download/v0.2.1/SHA256SUMS.txt) · [Previous release](https://github.com/saraquinterogomez06-bit/onyx-harness/releases/tag/v0.2.0)

**See text as it arrives.** In Settings, open **Free Providers & Pools → Free Pool & Pools**. Under **Entrega de la respuesta**, select **Streaming en tiempo real**. New pools start with live streaming. You can choose a different mode for each pool, on both Free and Pro.

![Live streaming selected in Free Pool](assets/v021-live.png)

**Keep the original delivery mode.** Pools saved in 0.2.0 open in **Respuesta completa**. Switch back at any time to see a single reply once a provider finishes. Changing this setting preserves the routing strategy, model order, credentials and assigned roles.

![Complete response mode with the same members](assets/v021-complete.png)

**What happens when a stream breaks?** An eligible replacement receives the conversation and completed tool results. The chat keeps matching text and replaces any part of the unfinished reply that differs. Earlier confirmed steps stay visible. Only a validated attempt can add a message to history or submit a tool call. A matching call from the preceding tool round can reuse its result when the pool changes members, even if the new provider assigns a different call ID.

![Live delivery with automatic routing](assets/v021-routing.png)

This update includes the 11-provider catalog, Windows DPAPI storage, model roles, three routing strategies, member health and the Free and Pro limits introduced in [0.2.0](https://github.com/saraquinterogomez06-bit/onyx-harness/releases/tag/v0.2.0). Both response modes are available in the public Free build. Screenshots use example accounts.

## Windows x64

Run **OnyxHarness_0.2.1_x64-setup.exe** with WebView2 installed. SHA-256 `9de554d248e02f6d61d5b336cd278bec4ab35b4bdfd5d7ed1560a2d06590b01c`.

[Source and setup guide](https://github.com/saraquinterogomez06-bit/onyx-harness/tree/v0.2.1)
