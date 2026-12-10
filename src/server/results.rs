use std::path::PathBuf;

use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct ServerInfo {
    pub name: String,
    pub version: String,
}

#[derive(Debug, Serialize)]
pub struct InitializeResult {
    pub version: u8,

    #[serde(rename = "serverInfo")]
    pub server_info: ServerInfo,
}

#[derive(Debug, Serialize)]
pub struct WorkspaceOpenResult {
    #[serde(rename = "workspaceId")]
    pub workspace_id: u64,

    pub root: PathBuf,
    pub version: u32,
}

#[derive(Debug, Serialize)]
pub struct TagsAffectResult {
    pub names: Vec<String>,
    pub tags: Vec<String>,
}
