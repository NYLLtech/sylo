use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct WorkspaceOpenParams {
    pub path: String,
}

#[derive(Debug, Deserialize)]
pub struct WorkspaceCloseParams {
    pub id: u64,
}

#[derive(Debug, Deserialize)]
pub struct FilesListParams {
    #[serde(rename = "workspaceId")]
    pub workspace_id: u64,

    pub tags: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct FilesGetParams {
    #[serde(rename = "workspaceId")]
    pub workspace_id: u64,

    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct FilesMatchParams {
    #[serde(rename = "workspaceId")]
    pub workspace_id: u64,

    pub pattern: String,
}

#[derive(Debug, Deserialize)]
pub struct FilesAddParams {
    #[serde(rename = "workspaceId")]
    pub workspace_id: u64,

    pub names: Vec<String>,
}
