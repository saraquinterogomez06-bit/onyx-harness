use super::types::Usage;
use crate::config::{ApiProvider, Config};
use anyhow::Result;

#[derive(Default)]
pub struct SmartRouter {
    pub profile: RoutingProfile,
    pub turn: TurnUsage,
    pub input: u64,
    pub output: u64,
    cost: f64,
    baseline: f64,
    missing_cost: bool,
    missing_baseline: bool,
    missing_tokens: bool,
}

#[derive(Default, serde::Serialize)]
pub struct TurnUsage {
    pub input: u64,
    pub output: u64,
    pub cached: u64,
    pub partial: bool,
}

fn price(cfg: &Config, provider: &ApiProvider, model: &str, usage: Usage) -> Option<f64> {
    let input = usage.input?;
    let output = usage.output?;
    let key = format!("{}/{}", provider.name, model);
    let [prompt, completion, cached] = if let Some(rate) = cfg.prices.get(&key) {
        *rate
    } else if provider.format == "ollama" {
        [0.0; 3]
    } else {
        match (provider.name.to_ascii_lowercase().as_str(), model) {
            ("openai", "gpt-4o-mini") | ("openrouter", "openai/gpt-4o-mini") => [0.15, 0.60, 0.075],
            ("openai", "gpt-4o") | ("openrouter", "openai/gpt-4o") => [2.5, 10.0, 1.25],
            ("anthropic", "claude-haiku-4-5") => [1., 5., 0.1],
            ("anthropic", "claude-sonnet-4-5") => [3., 15., 0.3],
            ("gemini", "gemini-2.5-flash") => [0.30, 2.50, 0.03],
            ("gemini", "gemini-2.5-pro") if input > 200000 => [2.50, 15., 0.25],
            ("gemini", "gemini-2.5-pro") => [1.25, 10., 0.125],
            _ => return None,
        }
    };
    let value = (input.saturating_sub(usage.cached) as f64 * prompt
        + usage.cached as f64 * cached
        + output as f64 * completion)
        / 1e6;
    (value.is_finite() && value >= 0.).then_some(value)
}

#[derive(Clone, Copy, Default, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RoutingProfile {
    #[default]
    Auto,
    Explorer,
    Architect,
}

impl RoutingProfile {
    pub fn task(self, task: Task) -> Task {
        match self {
            Self::Auto => task,
            Self::Explorer => Task::Read,
            Self::Architect => Task::Design,
        }
    }
}

pub enum Task {
    Read,
    Design,
}

impl From<&str> for Task {
    fn from(text: &str) -> Self {
        let text = text.to_lowercase();
        let words = text.split(|c: char| !c.is_alphabetic()).collect::<Vec<_>>();
        let design = words.iter().any(|w| {
            [
                "diseña",
                "diseñar",
                "diseño",
                "arquitectura",
                "crea",
                "genera",
                "edita",
                "corrige",
                "arregla",
                "modifica",
                "parche",
                "aplica",
                "implementa",
                "añade",
                "cambia",
                "refactoriza",
                "fix",
                "design",
                "patch",
                "edit",
                "implement",
                "write",
                "update",
                "refactor",
            ]
            .contains(w)
        });
        let read = words.iter().any(|w| {
            [
                "busca",
                "buscar",
                "búsqueda",
                "encuentra",
                "localiza",
                "lee",
                "leer",
                "lectura",
                "lista",
                "muestra",
                "dónde",
                "search",
                "find",
                "read",
                "list",
                "grep",
                "grep_search",
                "describe",
            ]
            .contains(w)
        }) || text.starts_with("read_file_lines")
            || text.starts_with("list_files");
        if read && !design {
            Self::Read
        } else {
            Self::Design
        }
    }
}

impl SmartRouter {
    pub fn route(cfg: &Config, task: impl Into<Task>) -> Result<(ApiProvider, String)> {
        let (name, model) = match task.into() {
            Task::Read => (&cfg.explorer_provider, &cfg.explorer_model),
            Task::Design => (&cfg.architect_provider, &cfg.architect_model),
        };
        Ok((cfg.provider(name)?.clone(), model.clone()))
    }
    pub fn record(&mut self, cfg: &Config, p: &ApiProvider, model: &str, u: Usage) {
        self.turn.input += u.input.unwrap_or_default();
        self.turn.output += u.output.unwrap_or_default();
        self.turn.cached += u.cached;
        self.turn.partial |= u.input.is_none() || u.output.is_none();
        self.input += u.input.unwrap_or_default();
        self.output += u.output.unwrap_or_default();
        self.missing_tokens |= u.input.is_none() || u.output.is_none();
        let actual = u.charged_usd.or_else(|| price(cfg, p, model, u));
        let baseline = if cfg.architect_provider == p.name && cfg.architect_model == model {
            actual
        } else {
            cfg.provider(&cfg.architect_provider)
                .ok()
                .and_then(|a| price(cfg, a, &cfg.architect_model, u))
        };
        self.missing_cost |= actual.is_none();
        self.missing_baseline |= baseline.is_none();
        self.cost += actual.unwrap_or_default();
        self.baseline += baseline.unwrap_or_default();
    }
    pub fn saving(&self) -> Option<(f64, f64)> {
        if self.missing_cost || self.missing_baseline {
            return None;
        }
        let delta = self.baseline - self.cost;
        if self.baseline == 0. && self.cost != 0. {
            return None;
        }
        Some((
            delta,
            if self.baseline == 0. {
                0.
            } else {
                delta / self.baseline * 100.
            },
        ))
    }
    pub fn report(&self) -> String {
        let cost = if self.missing_cost {
            "sin tarifa o uso".into()
        } else {
            format!("USD {:.6}", self.cost)
        };
        let savings = self.saving().map_or_else(
            || "sin datos".into(),
            |(d, p)| format!("USD {d:.6} ({p:.2} %)"),
        );
        format!(
            "Entrada {} · Salida {} tokens{}\nCoste {cost} · Ahorro {savings}",
            self.input,
            self.output,
            if self.missing_tokens {
                " (parcial)"
            } else {
                ""
            }
        )
    }
}
