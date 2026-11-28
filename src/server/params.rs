use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct WorkspaceOpenParams {
    pub path: String,
}

#[derive(Debug, Deserialize)]
pub struct WorkspaceCloseParams {
    pub id: u64,
}
