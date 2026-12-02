//! Adaptación de InvokeModelWithResponseStream al loop de chat.

use std::{collections::BTreeMap, env, time::Duration};

use aws_sdk_bedrockruntime::{
    Client,
    config::{BehaviorVersion, Region, timeout::TimeoutConfig},
    operation::invoke_model_with_response_stream::InvokeModelWithResponseStreamOutput,
    primitives::Blob,
    types::ResponseStream,
};
use serde_json::{Value, json};

use crate::llm::{JsonLlm, LlmError, settings_credentials};

pub(crate) struct ChatBedrock {
    client: Client,
    model: String,
    read_timeout: Duration,
}

impl ChatBedrock {
    pub(crate) async fn from_env() -> Result<Self, LlmError> {
        let region = env::var("BEDROCK_REGION").unwrap_or_else(|_| "us-east-1".into());
        let mut loader =
            aws_config::defaults(BehaviorVersion::latest()).region(Region::new(region));
        if let Some(credentials) = settings_credentials() {
            loader = loader.credentials_provider(credentials);
        }
        let read_timeout = env::var("GLYPHLOG_BEDROCK_CHAT_READ_TIMEOUT_MS")
            .ok()
            .map(|ms| ms.parse::<u64>().map(Duration::from_millis))
            .transpose()
            .map_err(|_| LlmError::Configuration)?
            .unwrap_or(Duration::from_secs(60));
        let sdk = loader.load().await;
        let config = aws_sdk_bedrockruntime::config::Builder::from(&sdk)
            .timeout_config(
                TimeoutConfig::builder()
                    .connect_timeout(Duration::from_secs(60))
                    .read_timeout(read_timeout)
                    .disable_operation_timeout()
                    .disable_operation_attempt_timeout()
                    .build(),
            )
            .build();
        Ok(Self {
            client: Client::from_conf(config),
            model: JsonLlm::bedrock_model(),
            read_timeout,
        })
    }

    pub(crate) async fn invoke(
        &self,
        system: &str,
        messages: &[Value],
        tools: &[Value],
    ) -> Result<Turn, LlmError> {
        let request = json!({
            "anthropic_version": "bedrock-2023-05-31",
            "max_tokens": 1024,
            "messages": messages,
            "system": system,
            "tools": tools,
        });
        let response = self
            .client
            .invoke_model_with_response_stream()
            .model_id(&self.model)
            .accept("application/json")
            .content_type("application/json")
            .body(Blob::new(request.to_string().into_bytes()))
            .send()
            .await
            .map_err(|_| LlmError::BedrockTransport)?;
        Ok(Turn {
            response,
            read_timeout: self.read_timeout,
            blocks: BTreeMap::new(),
        })
    }
}

pub(crate) struct ToolCall {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) input: Value,
}

enum Block {
    Text(String),
    Tool {
        id: String,
        name: String,
        input: String,
    },
}

pub(crate) struct Turn {
    response: InvokeModelWithResponseStreamOutput,
    read_timeout: Duration,
    blocks: BTreeMap<u64, Block>,
}

impl Turn {
    pub(crate) async fn next_delta(&mut self) -> Result<Option<String>, LlmError> {
        loop {
            // El timeout del cliente AWS no cubre las lecturas del receptor después de las cabeceras.
            let Some(frame) = tokio::time::timeout(self.read_timeout, self.response.body.recv())
                .await
                .map_err(|_| LlmError::BedrockTransport)?
                .map_err(|_| LlmError::BedrockTransport)?
            else {
                return Ok(None);
            };
            let ResponseStream::Chunk(chunk) = frame else {
                continue;
            };
            let json: Value =
                serde_json::from_slice(chunk.bytes().ok_or(LlmError::MissingField)?.as_ref())
                    .map_err(LlmError::InvalidJson)?;
            if let Some(delta) = self.accept_frame(&json)? {
                return Ok(Some(delta));
            }
        }
    }

    fn accept_frame(&mut self, frame: &Value) -> Result<Option<String>, LlmError> {
        match frame["type"].as_str() {
            Some("content_block_start") if frame["content_block"]["type"] == "tool_use" => {
                let index = frame["index"].as_u64().ok_or(LlmError::MissingField)?;
                let block = &frame["content_block"];
                self.blocks.insert(
                    index,
                    Block::Tool {
                        id: text(&block["id"])?.into(),
                        name: text(&block["name"])?.into(),
                        input: String::new(),
                    },
                );
            }
            Some("content_block_delta") => {
                let delta = &frame["delta"];
                match delta["type"].as_str() {
                    Some("text_delta") => {
                        let index = frame["index"].as_u64().ok_or(LlmError::MissingField)?;
                        let text = text(&delta["text"])?;
                        if let Block::Text(block) = self
                            .blocks
                            .entry(index)
                            .or_insert_with(|| Block::Text(String::new()))
                        {
                            block.push_str(text);
                        }
                        if !text.is_empty() {
                            return Ok(Some(text.to_owned()));
                        }
                    }
                    Some("input_json_delta") => {
                        let index = frame["index"].as_u64().ok_or(LlmError::MissingField)?;
                        if let Some(Block::Tool { input, .. }) = self.blocks.get_mut(&index) {
                            input.push_str(text(&delta["partial_json"])?);
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        Ok(None)
    }

    pub(crate) fn finish(self) -> (Vec<Value>, Vec<ToolCall>) {
        let mut content = Vec::new();
        let mut calls = Vec::new();
        for block in self.blocks.into_values() {
            match block {
                Block::Text(text) if !text.trim().is_empty() => {
                    content.push(json!({"type": "text", "text": text}));
                }
                Block::Text(_) => {}
                Block::Tool { id, name, input } => {
                    let input = if input.is_empty() {
                        Ok(json!({}))
                    } else {
                        serde_json::from_str(&input)
                    };
                    if let Ok(input @ Value::Object(_)) = input {
                        content.push(
                            json!({"type": "tool_use", "id": id, "name": name, "input": input}),
                        );
                        calls.push(ToolCall { id, name, input });
                    }
                }
            }
        }
        (content, calls)
    }
}

fn text(value: &Value) -> Result<&str, LlmError> {
    value.as_str().ok_or(LlmError::MissingField)
}
