use serde_json::Value;

#[derive(Clone)]
pub struct Tool {
    pub name: String,
    pub description: String,
    pub schema: Value,
}

#[derive(Clone, Debug)]
pub struct Call {
    pub id: String,
    pub name: String,
    pub arguments: Value,
}

#[derive(Default, Debug, Clone, Copy)]
pub struct Usage {
    pub input: Option<u64>,
    pub output: Option<u64>,
    pub cached: u64,
    pub charged_usd: Option<f64>,
}

#[derive(Default)]
pub struct Answer {
    /// Local routing metadata, never serialized into the provider history.
    pub pool_member: Option<String>,
    pub text: String,
    pub calls: Vec<Call>,
    pub usage: Usage,
    pub parts: Vec<Value>,
}

pub struct Exchange {
    pub answer: Answer,
    pub results: Vec<String>,
}

pub struct Request<'a> {
    pub system: &'a str,
    pub input_limit: usize,
    pub model: &'a str,
    pub prompt: &'a str,
    pub tools: &'a [Tool],
    pub history: &'a [Exchange],
}
