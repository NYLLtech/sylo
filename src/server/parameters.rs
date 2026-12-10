use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::manifest::Tag;

#[derive(Debug, Deserialize)]
pub struct WorkspaceOpenParameters {
    pub path: String,
}

#[derive(Debug, Deserialize)]
pub struct WorkspaceCloseParameters {
    pub id: u64,
}

#[derive(Debug, Deserialize)]
pub struct FilesListParameters {
    #[serde(rename = "workspaceId")]
    pub workspace_id: u64,

    pub tags: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct FilesGetParameters {
    #[serde(rename = "workspaceId")]
    pub workspace_id: u64,

    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct FilesMatchParameters {
    #[serde(rename = "workspaceId")]
    pub workspace_id: u64,

    pub pattern: String,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct FilesAddParameters {
    #[serde(rename = "workspaceId")]
    pub workspace_id: u64,

    pub names: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct TagsListParameters {
    #[serde(rename = "workspaceId")]
    pub workspace_id: u64,
}

#[derive(Debug, Deserialize)]
pub struct TagsCreateParameters {
    #[serde(rename = "workspaceId")]
    pub workspace_id: u64,

    pub tags: Vec<Tag>,
}

#[derive(Debug, Deserialize)]
pub struct TagsUpdateParameters {
    #[serde(rename = "workspaceId")]
    pub workspace_id: u64,

    pub tags: Vec<Tag>,
}

#[derive(Debug, Deserialize)]
pub struct TagsDeleteParameters {
    #[serde(rename = "workspaceId")]
    pub workspace_id: u64,

    pub tags: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct TagsAssignParameters {
    #[serde(rename = "workspaceId")]
    pub workspace_id: u64,

    pub names: Vec<String>,
    pub tags: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct TagsUnassignParameters {
    #[serde(rename = "workspaceId")]
    pub workspace_id: u64,

    pub names: Vec<String>,
    pub tags: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct FilesystemRenamedParameters {
    #[serde(rename = "workspaceId")]
    pub workspace_id: u64,

    pub files: HashMap<String, String>,
}
