//! Only these compiled endpoints can receive catalog credentials.
use crate::config::ApiProvider;
use anyhow::{ensure, Context, Result};
use serde::Serialize;

#[derive(Clone, Copy, Serialize)]
pub enum Protocol {
    OpenAICompatible,
    GeminiNative,
    AnthropicNative,
}
#[derive(Clone, Copy, Serialize)]
pub enum Role {
    Explorer,
    Architect,
    Both,
}
#[derive(Serialize)]
pub struct Model {
    pub model_id: &'static str,
    pub display_name: &'static str,
    pub recommended_role: Role,
    pub context_window: usize,
    pub supports_tools: bool,
}
#[derive(Serialize)]
pub struct Provider {
    pub id: &'static str,
    pub name: &'static str,
    pub badge: &'static str,
    pub signup_url: &'static str,
    pub base_url: &'static str,
    pub protocol: Protocol,
    pub rpm_hint: Option<u32>,
    pub rpd_hint: Option<u32>,
    pub models: &'static [Model],
}
const fn model(
    model_id: &'static str,
    display_name: &'static str,
    recommended_role: Role,
    context_window: usize,
    supports_tools: bool,
) -> Model {
    Model {
        model_id,
        display_name,
        recommended_role,
        context_window,
        supports_tools,
    }
}
use Protocol::*;
use Role::*;
const K: usize = 1024;
pub static CATALOG: &[Provider] = &[
    Provider {
        id: "google_ai_studio",
        name: "Google AI Studio",
        badge: "Cuota por proyecto",
        signup_url: "https://aistudio.google.com/apikey",
        base_url: "https://generativelanguage.googleapis.com/v1beta",
        protocol: GeminiNative,
        rpm_hint: Some(10),
        rpd_hint: Some(250),
        models: &[
            model("gemini-2.5-flash", "Gemini 2.5 Flash", Both, 1024 * K, true),
            model(
                "gemini-2.5-pro",
                "Gemini 2.5 Pro",
                Architect,
                1024 * K,
                true,
            ),
            model(
                "gemini-2.5-flash-lite",
                "Gemini 2.5 Flash Lite",
                Explorer,
                1024 * K,
                true,
            ),
        ],
    },
    Provider {
        id: "groq",
        name: "Groq",
        badge: "Sin tarjeta · Alta velocidad",
        signup_url: "https://console.groq.com/keys",
        base_url: "https://api.groq.com/openai/v1",
        protocol: OpenAICompatible,
        rpm_hint: Some(30),
        rpd_hint: Some(14400),
        models: &[
            model(
                "llama-3.3-70b-versatile",
                "Llama 3.3 70B",
                Architect,
                128 * K,
                true,
            ),
            model(
                "llama-3.1-8b-instant",
                "Llama 3.1 8B Instant",
                Explorer,
                128 * K,
                true,
            ),
            model(
                "qwen-qwq-32b",
                "QwQ 32B · Retirado",
                Architect,
                128 * K,
                true,
            ),
            model("qwen/qwen3-32b", "Qwen 3 32B", Architect, 128 * K, true),
        ],
    },
    Provider {
        id: "cerebras",
        name: "Cerebras",
        badge: "Inferencia rápida · Según cuenta",
        signup_url: "https://cloud.cerebras.ai/platform/api-keys",
        base_url: "https://api.cerebras.ai/v1",
        protocol: OpenAICompatible,
        rpm_hint: Some(30),
        rpd_hint: Some(14400),
        models: &[
            model("llama-3.3-70b", "Llama 3.3 70B", Architect, 128 * K, true),
            model("llama3.1-8b", "Llama 3.1 8B", Explorer, 128 * K, true),
        ],
    },
    Provider {
        id: "github_models",
        name: "GitHub Models",
        badge: "API retirada · Referencia",
        signup_url: "https://github.com/settings/tokens",
        base_url: "https://models.github.ai/inference",
        protocol: OpenAICompatible,
        rpm_hint: None,
        rpd_hint: None,
        models: &[
            model("gpt-4o", "GPT-4o", Architect, 128 * K, true),
            model("gpt-4o-mini", "GPT-4o mini", Explorer, 128 * K, true),
            model("DeepSeek-R1", "DeepSeek R1", Architect, 128 * K, false),
        ],
    },
    Provider {
        id: "openrouter_free",
        name: "OpenRouter Free",
        badge: "Modelos :free",
        signup_url: "https://openrouter.ai/settings/keys",
        base_url: "https://openrouter.ai/api/v1",
        protocol: OpenAICompatible,
        rpm_hint: Some(20),
        rpd_hint: Some(50),
        models: &[
            model(
                "qwen/qwen3-coder:free",
                "Qwen 3 Coder",
                Architect,
                262144,
                true,
            ),
            model(
                "meta-llama/llama-3.3-70b-instruct:free",
                "Llama 3.3 70B",
                Both,
                128 * K,
                true,
            ),
            model(
                "google/gemma-3-27b-it:free",
                "Gemma 3 27B",
                Explorer,
                128 * K,
                false,
            ),
        ],
    },
    Provider {
        id: "mistral",
        name: "Mistral",
        badge: "Experimentación · Según plan",
        signup_url: "https://console.mistral.ai/api-keys",
        base_url: "https://api.mistral.ai/v1",
        protocol: OpenAICompatible,
        rpm_hint: Some(60),
        rpd_hint: None,
        models: &[
            model("codestral-latest", "Codestral", Architect, 256 * K, true),
            model(
                "mistral-small-latest",
                "Mistral Small",
                Explorer,
                256 * K,
                true,
            ),
        ],
    },
    Provider {
        id: "nvidia_nim",
        name: "NVIDIA NIM",
        badge: "Créditos de evaluación",
        signup_url: "https://build.nvidia.com/settings/api-keys",
        base_url: "https://integrate.api.nvidia.com/v1",
        protocol: OpenAICompatible,
        rpm_hint: Some(40),
        rpd_hint: None,
        models: &[
            model(
                "qwen/qwen2.5-coder-32b-instruct",
                "Qwen 2.5 Coder 32B",
                Architect,
                32 * K,
                true,
            ),
            model(
                "meta/llama-3.3-70b-instruct",
                "Llama 3.3 70B",
                Both,
                128 * K,
                true,
            ),
        ],
    },
    Provider {
        id: "sambanova",
        name: "SambaNova",
        badge: "Prueba según cuenta",
        signup_url: "https://cloud.sambanova.ai/apis",
        base_url: "https://api.sambanova.ai/v1",
        protocol: OpenAICompatible,
        rpm_hint: Some(10),
        rpd_hint: None,
        models: &[
            model(
                "Meta-Llama-3.3-70B-Instruct",
                "Llama 3.3 70B",
                Architect,
                128 * K,
                true,
            ),
            model(
                "Meta-Llama-3.1-8B-Instruct",
                "Llama 3.1 8B",
                Explorer,
                128 * K,
                true,
            ),
        ],
    },
    Provider {
        id: "cloudflare_ai",
        name: "Cloudflare Workers AI",
        badge: "10.000 neuronas/día",
        signup_url: "https://dash.cloudflare.com/profile/api-tokens",
        base_url: "https://api.cloudflare.com/client/v4/accounts/{account_id}/ai/v1",
        protocol: OpenAICompatible,
        rpm_hint: None,
        rpd_hint: None,
        models: &[model(
            "@cf/meta/llama-3.3-70b-instruct-fp8-fast",
            "Llama 3.3 70B FP8",
            Both,
            128 * K,
            true,
        )],
    },
    Provider {
        id: "cohere",
        name: "Cohere",
        badge: "Clave de evaluación",
        signup_url: "https://dashboard.cohere.com/api-keys",
        base_url: "https://api.cohere.com/compatibility/v1",
        protocol: OpenAICompatible,
        rpm_hint: Some(20),
        rpd_hint: None,
        models: &[
            model(
                "command-r-plus-08-2024",
                "Command R+",
                Architect,
                128 * K,
                true,
            ),
            model("command-r-08-2024", "Command R", Explorer, 128 * K, true),
        ],
    },
    Provider {
        id: "together_free",
        name: "Together Free",
        badge: "Comprueba créditos y facturación",
        signup_url: "https://api.together.ai/settings/api-keys",
        base_url: "https://api.together.xyz/v1",
        protocol: OpenAICompatible,
        rpm_hint: None,
        rpd_hint: None,
        models: &[model(
            "meta-llama/Llama-3.3-70B-Instruct-Turbo-Free",
            "Llama 3.3 70B Turbo Free",
            Both,
            128 * K,
            true,
        )],
    },
];

pub fn lookup(id: &str) -> Result<&'static Provider> {
    CATALOG
        .iter()
        .find(|p| p.id == id)
        .context("Proveedor desconocido")
}
impl Provider {
    pub fn model(&self, id: &str) -> Result<&'static Model> {
        self.models
            .iter()
            .find(|m| m.model_id == id)
            .context("Modelo desconocido")
    }
    pub fn client(&self, secret: &str) -> Result<ApiProvider> {
        let (base_url, key) = if self.id == "cloudflare_ai" {
            let (account, key) = secret.split_once(':').context("Usa Account ID:API Token")?;
            ensure!(
                account.len() == 32 && account.bytes().all(|b| b.is_ascii_hexdigit()),
                "Account ID inválido"
            );
            (self.base_url.replace("{account_id}", account), key)
        } else {
            (self.base_url.into(), secret)
        };
        ensure!(
            !key.is_empty()
                && key.bytes().all(|b| b.is_ascii_graphic())
                && !key.starts_with("oauth:")
                && !key.starts_with("env:"),
            "Clave inválida"
        );
        let format = match self.protocol {
            OpenAICompatible => "openai",
            GeminiNative => "gemini",
            AnthropicNative => "anthropic",
        };
        Ok(ApiProvider {
            name: self.name.into(),
            format: format.into(),
            base_url,
            api_key: key.into(),
        })
    }
}
