**Free Pool works like [FreeLLMAPI](https://github.com/tashfeenahmed/freellmapi) in OnyxHarness.** If one model hits its limit, the next takes over.

**Prefer FreeLLMAPI?** Keep using its API at `http://localhost:3001/v1` with your unified key and the `openai` format.

OnyxHarness and FreeLLMAPI are independent projects.

![OnyxHarness v0.2.2 - Free Pool switches models at quota limits. FreeLLMAPI is still available via localhost.](assets/update-0.2.2.gif)

## New in v0.2.2

[Windows x64 installer](https://github.com/saraquinterogomez06-bit/onyx-harness/releases/download/v0.2.2/OnyxHarness_0.2.2_x64-setup.exe) · [SHA-256](https://github.com/saraquinterogomez06-bit/onyx-harness/releases/download/v0.2.2/SHA256SUMS.txt) · [Previous release](https://github.com/saraquinterogomez06-bit/onyx-harness/releases/tag/v0.2.1)

**Replies stream automatically** with direct providers, Free Pool and Pro pools. Existing profiles switch on upgrade. There is nothing to configure.

![The start of a reply in chat](assets/v022-streaming.png)

**If a stream breaks**, the next available member receives the conversation and prior tool results. The chat replaces unfinished text and saves the completed reply once.

![A replacement provider continues the turn](assets/v022-failover.png)

**Free Pool remains optional.** Choose it for Explorer, Architect or both. Your saved keys, priority order and routing strategy stay in place.

![The original routing controls in Free Pool](assets/v022-routing.png)

The demo uses the React chat interface with simulated provider events. Regression tests use local SSE servers to interrupt a reply during a tool call and verify that the replacement produces a single result.

## Windows x64

Run **OnyxHarness_0.2.2_x64-setup.exe** with WebView2 installed. SHA-256 `5bd04738351f608fbff02689dff9d463867df8ceb537bc05ecb3a416adc38311`.

[Source and setup guide](https://github.com/saraquinterogomez06-bit/onyx-harness/tree/v0.2.2)
