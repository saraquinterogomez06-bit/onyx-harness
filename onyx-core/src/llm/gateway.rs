use super::types::*;
use crate::config::ApiProvider;
use anyhow::{bail, ensure, Context, Result};
use eventsource_stream::Eventsource;
use futures_util::StreamExt;
use serde_json::{json, Value};
use std::{collections::BTreeMap, time::Duration};

pub struct Gateway(reqwest::Client, Option<String>);

impl Gateway {
    pub fn attach_view(&mut self, jpeg: String) {
        self.1 = Some(jpeg);
    }

    pub fn new() -> Result<Self> {
        Ok(Self(
            reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(12))
                .read_timeout(Duration::from_secs(90))
                .redirect(reqwest::redirect::Policy::none())
                .build()?,
            None,
        ))
    }

    pub(crate) fn size(&self,req:&Request<'_>)->Result<usize>{
        let body=serde_json::to_string(&payload("openai",req))?;
        Ok(crate::harness::context_manager::tokens(&body)+if self.1.is_some(){2048}else{0})
    }

    pub async fn routed(
        &self,
        cfg: &crate::config::Config,
        provider: ApiProvider,
        req: Request<'_>,
        mut emit: impl FnMut(crate::provider_pool::RoutedText) -> Result<()>,
    ) -> Result<(ApiProvider, String, Answer)> {
        if let Some(pool) = cfg.pool(&provider.name) {
            return pool.stream(cfg, self, req, emit).await;
        }
        let model = req.model.to_owned();
        let answer = self
            .stream(&provider, req, |delta| {
                std::future::ready(emit(crate::provider_pool::RoutedText::Text(delta)))
            })
            .await?;
        Ok((provider, model, answer))
    }

    pub async fn stream<F: std::future::Future<Output = Result<()>>>(
        &self,
        provider: &ApiProvider,
        request: Request<'_>,
        mut emit: impl FnMut(String) -> F,
    ) -> Result<Answer> {
        let oauth = crate::oauth_login::managed(provider);
        let responses = oauth && provider.name == "ChatGPT";
        let key = if oauth {
            crate::oauth_login::bearer(provider).await?
        } else {
            match provider.api_key.strip_prefix("env:") {
                Some(var) => std::env::var(var).context("Falta la variable de API")?,
                None => provider.api_key.clone(),
            }
        };
        ensure!(provider.available(), "Falta la clave de API");
        let base = provider.base_url.trim_end_matches('/');
        let format = provider.format.as_str();
        let model = request.model.trim_start_matches("models/");
        ensure!(!model.is_empty(), "Falta el modelo");
        let api = if base.ends_with("/inference") || base.ends_with("/compatibility") || base.ends_with("/v1") || base.ends_with("/beta") || base.ends_with("/v1beta") {
            base.to_string()
        } else {
            format!("{base}/v1")
        };
        let http = match format {
            "openai" if responses => self.0.post(format!("{api}/responses")).bearer_auth(key),
            "anthropic" if oauth => self.0.post(format!("{api}/messages"))
                .header("anthropic-version","2023-06-01").bearer_auth(key),
            "anthropic" => self
                .0
                .post(format!("{api}/messages"))
                .header("anthropic-version", "2023-06-01")
                .header("x-api-key", key),
            "gemini" => {
                ensure!(
                    model
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)),
                    "Modelo Gemini inválido"
                );
                let base = if base.ends_with("/v1beta") || base.ends_with("/v1") {
                    base.to_owned()
                } else {
                    format!("{base}/v1beta")
                };
                self.0
                    .post(format!(
                        "{base}/models/{model}:streamGenerateContent?alt=sse"
                    ))
                    .header("x-goog-api-key", key)
            }
            "openai" | "ollama" => {
                let http = self.0.post(format!("{api}/chat/completions"));
                if key.is_empty() {
                    http
                } else {
                    http.bearer_auth(key)
                }
            }
            _ => bail!("Formato de API desconocido"),
        };
        let mut data = payload(format, &request);
        if base.contains("api.mistral.ai/") || base.contains("integrate.api.nvidia.com/") || base.contains("api.cerebras.ai/"){
            data.as_object_mut().unwrap().remove("stream_options");
        }
        let body = serde_json::to_string(&data)?;
        let image_budget = if self.1.is_some() { 2048 } else { 0 };
        ensure!(
            crate::harness::context_manager::tokens(&body) + image_budget <= request.input_limit,
            "La solicitud supera la ventana de contexto. Acota el objetivo"
        );
        if let Some(jpeg) = self.1.as_deref() {
            attach_jpeg(&mut data, format, jpeg)?;
        }
        let body = if responses {
            serde_json::to_string(&responses_payload(&data))?
        } else if self.1.is_some() {
            serde_json::to_string(&data)?
        } else {
            body
        };
        let response = http
            .header("accept", "text/event-stream")
            .header("content-type", "application/json")
            .body(body)
            .send()
            .await?;
        if !response.status().is_success() {
            use crate::provider_pool::{HttpFailure,retry_ms};
            let code=response.status().as_u16();
            let retry=["retry-after","x-ratelimit-reset-requests","x-ratelimit-reset"]
                .iter().find_map(|h|retry_ms(response.headers().get(*h)?.to_str().ok()?));
            let message=if code==429 {response.text().await.unwrap_or_default().to_lowercase()}else{String::new()};
            let daily=["daily","per day","per_day","perday","rpd","tpd","/day","per-day"].iter().any(|k|message.contains(k));
            return Err(HttpFailure(code,retry,daily).into())
        }
        let mut events = response.bytes_stream().eventsource();
        let mut decoder = Decoder::default();
        while let Some(event) = events.next().await {
            let event=event?;
            let data=event.data;
            if data.trim() == "[DONE]" {
                decoder.done = true;
                break;
            }
            if data.trim().is_empty() {
                continue;
            }
            let v: Value = serde_json::from_str(&data).context("Evento SSE inválido")?;
            if let Some(error)=v.get("error").filter(|e| !e.is_null()){
                let code=error["code"].as_u64().or_else(||error["status"].as_u64()).unwrap_or_else(||match error["type"].as_str(){
                    Some("rate_limit_error")=>429,Some("authentication_error")=>401,Some("permission_error")=>403,_=>500
                });
                let msg=error.to_string().to_lowercase();
                let daily=["daily","per day","per_day","perday","rpd","tpd","/day","per-day"].iter().any(|k|msg.contains(k));
                return Err(crate::provider_pool::HttpFailure(code as u16,None,daily).into())
            }
            let offset = decoder.answer.text.len();
            match format {
                "openai" if responses => decoder.responses(&v)?,
                "anthropic" => decoder.anthropic(&v)?,
                "gemini" => decoder.gemini(&v)?,
                _ => decoder.openai(&v)?,
            }
            let delta = &decoder.answer.text[offset..];
            if !delta.is_empty() {
                emit(delta.to_owned()).await?;
            }
            if (responses || format == "anthropic") && decoder.done {
                break;
            }
        }
        decoder.finish()
    }
}

fn responses_payload(chat: &Value) -> Value {
    let mut input = Vec::new();
    for message in array(&chat["messages"]) {
        let role = string(&message["role"]);
        if role == "tool" {
            input.push(json!({"type":"function_call_output","call_id":message["tool_call_id"],"output":message["content"]}));
            continue;
        }
        let content = &message["content"];
        if content.is_array() {
            let parts = array(content).iter().map(|part| match string(&part["type"]) {
                "image_url" => json!({"type":"input_image","image_url":part["image_url"]["url"]}),
                _ => json!({"type":"input_text","text":part["text"]}),
            }).collect::<Vec<_>>();
            input.push(json!({"role":role,"content":parts}));
        } else if !string(content).is_empty() {
            input.push(json!({"role":role,"content":content}));
        }
        for call in array(&message["tool_calls"]) {
            let f = &call["function"];
            input.push(json!({"type":"function_call","call_id":call["id"],"name":f["name"],"arguments":f["arguments"]}));
        }
    }
    let tools = array(&chat["tools"]).iter().map(|tool| {
        let mut f = tool["function"].clone();
        f["type"] = json!("function");
        f["strict"] = json!(false);
        f
    }).collect::<Vec<_>>();
    json!({"model":chat["model"],"input":input,"tools":tools,"store":false,"stream":true})
}

fn payload(format: &str, r: &Request<'_>) -> Value {
    let gemini = format == "gemini";
    let anthropic = format == "anthropic";
    let mut messages = vec![if gemini {
        json!({"role":"user","parts":[{"text":r.prompt}]})
    } else {
        json!({"role":"user","content":r.prompt})
    }];
    if !r.system.is_empty() && !gemini && !anthropic {
        messages.insert(0, json!({"role":"system","content":r.system}));
    }
    for (turn,exchange) in r.history.iter().enumerate() {
        let answer = &exchange.answer;
        let mut calls = Vec::new();
        let mut results = Vec::new();
        if anthropic && !answer.text.is_empty() {
            calls.push(json!({"type":"text","text":answer.text}));
        }
        if gemini && answer.parts.is_empty() && !answer.text.is_empty(){calls.push(json!({"text":answer.text}));}
        for (index,(c, result)) in answer.calls.iter().zip(&exchange.results).enumerate() {
            let id=if c.id.is_empty(){format!("call_{turn}_{index}")}else{c.id.clone()};
            if gemini {
                if answer.parts.is_empty(){calls.push(json!({"functionCall":{"id":id,"name":c.name,"args":c.arguments}}));}
                let mut response = json!({"name":c.name,"response":{"result":result}});
                if !c.id.is_empty() || answer.parts.is_empty() {
                    response["id"] = json!(id);
                }
                results.push(json!({"functionResponse":response}));
            } else if anthropic {
                calls.push(json!({"type":"tool_use","id":id,"name":c.name,"input":c.arguments}));
                results.push(json!({"type":"tool_result","tool_use_id":id,"content":result}));
            } else {
                calls.push(json!({"type":"function","id":id,"function":{"name":c.name,"arguments":c.arguments.to_string()}}));
                results.push(json!({"role":"tool","tool_call_id":id,"content":result}));
            }
        }
        if gemini {
            messages.push(json!({"role":"model","parts":if answer.parts.is_empty(){&calls}else{&answer.parts}}));
            messages.push(json!({"role":"user","parts":results}));
        } else if anthropic {
            messages.push(json!({"role":"assistant","content":calls}));
            messages.push(json!({"role":"user","content":results}));
        } else {
            messages.push(json!({"role":"assistant","content":answer.text,"tool_calls":calls}));
            messages.extend(results);
        }
    }
    let mut body = if gemini {
        json!({"contents":messages})
    } else {
        json!({"model":r.model,"messages":messages,"stream":true})
    };
    if !r.system.is_empty() {
        if gemini {
            body["systemInstruction"] = json!({"parts":[{"text":r.system}]});
        }
        if anthropic {
            body["system"] = json!(r.system);
        }
    }
    if anthropic {
        body["max_tokens"] = json!(8192);
    } else if !gemini {
        body["stream_options"] = json!({"include_usage":true});
    }
    if !r.tools.is_empty() {
        let tools=r.tools.iter().map(|t|{
            if anthropic{return json!({"name":t.name,"description":t.description,"input_schema":t.schema})}
            let decl=json!({"name":t.name,"description":t.description,"parameters":t.schema});
            if gemini{decl}else{json!({"type":"function","function":decl})}
        }).collect::<Vec<_>>();
        body["tools"] = if gemini {
            json!([{"functionDeclarations":tools}])
        } else {
            json!(tools)
        };
    }
    body
}

#[derive(Default)]
struct Fragment {
    id: String,
    name: String,
    arguments: String,
    initial: Option<Value>,
}

#[derive(Default)]
struct Decoder {
    answer: Answer,
    fragments: BTreeMap<u64, Fragment>,
    done: bool,
}

fn string(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}
fn array(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

impl Decoder {
    fn responses(&mut self, v: &Value) -> Result<()> {
        match string(&v["type"]) {
            "response.output_text.delta" => self.answer.text.push_str(string(&v["delta"])),
            "response.completed" => {
                let response = &v["response"];
                for (i,item) in array(&response["output"]).iter().enumerate() {
                    if item["type"] == "function_call" {
                        self.fragments.insert(i as u64, Fragment {
                            id: string(&item["call_id"]).into(),
                            name: string(&item["name"]).into(),
                            arguments: string(&item["arguments"]).into(),
                            initial: None,
                        });
                    }
                }
                let usage = &mut self.answer.usage;
                let u = &response["usage"];
                usage.input = u["input_tokens"].as_u64();
                usage.output = u["output_tokens"].as_u64();
                usage.cached = u["input_tokens_details"]["cached_tokens"].as_u64().unwrap_or_default();
                self.done = true;
            }
            "response.failed" | "response.incomplete" | "error" => bail!("Respuesta de ChatGPT incompleta"),
            _ => {}
        }
        Ok(())
    }

    fn openai(&mut self, v: &Value) -> Result<()> {
        let choice = &v["choices"][0];
        let delta = &choice["delta"];
        self.answer.text.push_str(string(&delta["content"]));
        for call in array(&delta["tool_calls"]) {
            let f = self
                .fragments
                .entry(call["index"].as_u64().unwrap_or(0))
                .or_default();
            f.id.push_str(string(&call["id"]));
            f.name.push_str(string(&call["function"]["name"]));
            f.arguments.push_str(string(&call["function"]["arguments"]));
        }
        let u = &v["usage"];
        if u.is_object() {
            let usage = &mut self.answer.usage;
            usage.input = u["prompt_tokens"].as_u64().or(usage.input);
            usage.output = u["completion_tokens"].as_u64().or(usage.output);
            usage.cached = u["prompt_tokens_details"]["cached_tokens"]
                .as_u64()
                .unwrap_or(usage.cached);
            usage.charged_usd = u["cost"].as_f64().or(usage.charged_usd);
        }
        if let Some(reason) = choice["finish_reason"].as_str() {
            ensure!(
                matches!(reason, "stop" | "tool_calls" | "function_call"),
                "Respuesta interrumpida: {reason}"
            );
            self.done = true;
        }
        Ok(())
    }

    fn anthropic(&mut self, v: &Value) -> Result<()> {
        let i = v["index"].as_u64().unwrap_or_default();
        let usage = &mut self.answer.usage;
        match string(&v["type"]) {
            "message_start" => {
                let u = &v["message"]["usage"];
                usage.cached = u["cache_read_input_tokens"].as_u64().unwrap_or_default();
                usage.input = u["input_tokens"].as_u64().map(|n| {
                    n + usage.cached + u["cache_creation_input_tokens"].as_u64().unwrap_or(0)
                });
                usage.output = u["output_tokens"].as_u64();
            }
            "content_block_start" => {
                let block = &v["content_block"];
                if block["type"] == "tool_use" {
                    self.fragments.insert(
                        i,
                        Fragment {
                            id: string(&block["id"]).into(),
                            name: string(&block["name"]).into(),
                            initial: Some(block["input"].clone()),
                            ..Default::default()
                        },
                    );
                } else {
                    self.answer.text.push_str(string(&block["text"]));
                }
            }
            "content_block_delta" => {
                let d = &v["delta"];
                self.answer.text.push_str(string(&d["text"]));
                if let Some(part) = d["partial_json"].as_str() {
                    self.fragments
                        .get_mut(&i)
                        .context("Falta el inicio de herramienta")?
                        .arguments
                        .push_str(part);
                }
            }
            "message_delta" => {
                ensure!(
                    v["delta"]["stop_reason"] != "max_tokens",
                    "Respuesta truncada"
                );
                usage.output = v["usage"]["output_tokens"].as_u64().or(usage.output);
            }
            "message_stop" => self.done = true,
            _ => {}
        }
        Ok(())
    }

    fn gemini(&mut self, v: &Value) -> Result<()> {
        let c = &v["candidates"][0];
        for part in array(&c["content"]["parts"]) {
            self.answer.parts.push(part.clone());
            if part["thought"] != true {
                self.answer.text.push_str(string(&part["text"]));
            }
            if let Some(call) = part.get("functionCall") {
                self.answer.calls.push(Call {
                    id: string(&call["id"]).into(),
                    name: string(&call["name"]).into(),
                    arguments: call.get("args").cloned().unwrap_or_else(|| json!({})),
                });
            }
        }
        if let Some(reason) = c["finishReason"].as_str() {
            ensure!(reason == "STOP", "Respuesta interrumpida: {reason}");
            self.done = true;
        }
        let u = &v["usageMetadata"];
        if u.is_object() {
            let usage = &mut self.answer.usage;
            usage.input = u["promptTokenCount"].as_u64().or(usage.input);
            usage.cached = u["cachedContentTokenCount"]
                .as_u64()
                .unwrap_or(usage.cached);
            usage.output = u["candidatesTokenCount"]
                .as_u64()
                .map(|n| n + u["thoughtsTokenCount"].as_u64().unwrap_or(0))
                .or(usage.output);
        }
        Ok(())
    }

    fn finish(mut self) -> Result<Answer> {
        ensure!(self.done, "Flujo SSE incompleto");
        for (i, f) in self.fragments {
            let arguments = if f.arguments.is_empty() {
                f.initial.unwrap_or_else(|| json!({}))
            } else {
                serde_json::from_str(&f.arguments)?
            };
            ensure!(
                arguments.is_object() && !f.name.is_empty(),
                "Llamada de herramienta inválida"
            );
            self.answer.calls.push(Call {
                id: if f.id.is_empty() {
                    format!("call_{i}")
                } else {
                    f.id
                },
                name: f.name,
                arguments,
            });
        }
        ensure!(
            !self.answer.text.is_empty() || !self.answer.calls.is_empty(),
            "Respuesta vacía"
        );
        Ok(self.answer)
    }
}

// Attach pixels only to the initial user message, outside the persisted text history.
fn attach_jpeg(body: &mut Value, format: &str, jpeg: &str) -> Result<()> {
    if format == "gemini" {
        body["contents"][0]["parts"].as_array_mut().context("Falta el mensaje visual")?
            .push(json!({"inlineData":{"mimeType":"image/jpeg","data":jpeg}}));
    } else {
        let user = body["messages"].as_array_mut().context("Falta la conversación")?
            .iter_mut().find(|msg| msg["role"] == "user").context("Falta el mensaje visual")?;
        let text = user["content"].as_str().context("Falta el texto de la vista")?.to_owned();
        let image = if format == "anthropic" {
            json!({"type":"image","source":{"type":"base64","media_type":"image/jpeg","data":jpeg}})
        } else {
            json!({"type":"image_url","image_url":{"url":format!("data:image/jpeg;base64,{jpeg}")}})
        };
        user["content"] = json!([{"type":"text","text":text}, image]);
    }
    Ok(())
}
