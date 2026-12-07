use serde::Serialize;
use serde_json::Value;

use crate::server::INVALID_PARAMS;

#[derive(Debug, Serialize)]
pub struct ResponseError {
    code: i64,
    message: String,

    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<Value>,
}

impl ResponseError {
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }
}

impl From<serde_json::Error> for ResponseError {
    fn from(error: serde_json::Error) -> Self {
        Self {
            code: INVALID_PARAMS,
            message: error.to_string(),
            data: None,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct OutgoingResponse {
    #[serde(rename = "jsonrpc")]
    protocol_version: &'static str,

    #[serde(rename = "id")]
    identifier: Value,

    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,

    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<ResponseError>,
}

impl OutgoingResponse {
    pub fn success(identifier: Value, result: Value) -> Self {
        Self {
            protocol_version: "2.0",
            identifier,
            result: Some(result),
            error: None,
        }
    }

    pub fn failure(identifier: Value, error: ResponseError) -> Self {
        Self {
            protocol_version: "2.0",
            identifier,
            result: None,
            error: Some(error),
        }
    }
}

#[derive(Debug, Serialize, PartialEq, Eq, Hash)]
pub struct OutgoingNotification {
    #[serde(rename = "jsonrpc")]
    protocol_version: &'static str,

    method: &'static str,

    #[serde(rename = "params", default, skip_serializing_if = "Option::is_none")]
    parameters: Option<Value>,
}

impl OutgoingNotification {
    pub fn new(method: &'static str, parameters: Option<Value>) -> Self {
        Self {
            protocol_version: "2.0",
            method,
            parameters,
        }
    }
}
