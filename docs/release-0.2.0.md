![OnyxHarness 0.2.0 · Free Providers & Pools](assets/update-0.2.0.gif)

## New in v0.2.0

[Download the Windows x64 installer](https://github.com/saraquinterogomez06-bit/onyx-harness/releases/download/v0.2.0/OnyxHarness_0.2.0_x64-setup.exe) · [SHA-256 checksum](https://github.com/saraquinterogomez06-bit/onyx-harness/releases/download/v0.2.0/SHA256SUMS.txt)

**Choose a provider.** Open **Settings → Free Providers & Pools**. Search 11 providers by model or role. Follow the key link to the provider console. Select a model, enter your key and choose **Probar** to measure a short live request. Windows protects saved keys with DPAPI. For Cloudflare use `Account ID:API Token`.

![Provider catalog with the role filter and key controls](assets/v020-catalog.png)

**Build your Free Pool.** Select models under **Free Pool & Pools**. Use the arrows to set priority and the checkbox to pause a member. You can also add a model from a connected ChatGPT or Claude account or a configured Ollama instance. Choose the pool for Explorer, Architect or both. The lightning selector above the send button assigns both roles.

![Three ordered providers in Free Pool](assets/v020-pool.png)

**Choose a routing strategy.** Cascade follows priority. Round Robin rotates the starting provider. Smart routing checks estimated context and tool support on each request. When an endpoint fails, the next eligible provider receives the same conversation and tool results. The chat indicator tracks the current model and available members. Pooled replies appear once an attempt finishes.

![Automatic selection and priority controls](assets/v020-smart.png)

**Control where your project goes.** Only include providers you trust with the request and its context. With approval enabled, OnyxHarness asks about remote destinations before routing. Quotas, tool support and availability vary by account. Trials may require credits and paid accounts can incur charges. [GitHub Models](https://docs.github.com/en/github-models) and [retired Groq IDs](https://console.groq.com/docs/deprecations) are marked for reference. Always check the chosen model.

**Free** includes the catalog, one Free Pool, three members and one key per provider. **OnyxHarness Pro** adds multiple keys per provider, unlimited pools and members, request counts, latency and cooldown totals. The public installer is the Free build.

*Screenshots show the React interface with sample accounts and routing state.*

## Windows x64

Run **OnyxHarness_0.2.0_x64-setup.exe** with WebView2 installed. SHA-256 `2822beb49e72cf933d463736e7f52ada0cacb8d625cf043eb556c7d83aa0f2c9`.

[Source and setup guide](https://github.com/saraquinterogomez06-bit/onyx-harness/tree/v0.2.0) · [Previous release](https://github.com/saraquinterogomez06-bit/onyx-harness/releases/tag/v0.1.9)
