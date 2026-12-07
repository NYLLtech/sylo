use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};

use crate::{
    classifier::Matcher,
    index::File,
    server::{
        FILE_NOT_FOUND, INVALID_PARAMS, INVALID_REQUEST, METHOD_NOT_FOUND, SERVER_NOT_INITIALIZED,
        outgoing::OutgoingNotification, parameters::*, results::*, workspace::Workspace,
    },
};

use serde_json::{Value, json};

use crate::server::outgoing::ResponseError;

#[derive(Debug, PartialEq)]
enum LifecycleState {
    Uninitialized,
    Running,
    ShutdownRequested,
}

pub struct Server {
    lifecycle_state: LifecycleState,
    workspaces: HashMap<u64, Workspace>,
    next_workspace_id: u64,
    notifications: HashSet<OutgoingNotification>,
}

impl Server {
    pub fn new() -> Self {
        Self {
            lifecycle_state: LifecycleState::Uninitialized,
            workspaces: HashMap::new(),
            next_workspace_id: 0,
            notifications: HashSet::new(),
        }
    }

    pub fn poll_notifications(&mut self) -> Option<HashSet<OutgoingNotification>> {
        if self.notifications.is_empty() {
            return None;
        }

        Some(self.notifications.drain().collect())
    }

    /// Handles a request that expects a response.
    pub fn handle_request(
        &mut self,
        method: &str,
        parameters: Value,
    ) -> Result<Value, ResponseError> {
        match (&self.lifecycle_state, method) {
            (LifecycleState::Uninitialized, "initialize") => {
                self.lifecycle_state = LifecycleState::Running;

                self.notifications
                    .insert(OutgoingNotification::new("initialized", None));

                Ok(serde_json::to_value(InitializeResult {
                    version: 0,
                    server_info: ServerInfo {
                        name: "Sylo".to_string(),
                        version: env!("CARGO_PKG_VERSION").to_string(),
                    },
                })
                .unwrap())
            }

            (LifecycleState::Uninitialized, _) => Err(ResponseError::new(
                SERVER_NOT_INITIALIZED,
                "server has not been initialized.",
            )),

            (LifecycleState::Running, "shutdown") => {
                self.lifecycle_state = LifecycleState::ShutdownRequested;

                Ok(Value::Null)
            }

            (LifecycleState::ShutdownRequested, _) => Err(ResponseError::new(
                INVALID_REQUEST,
                "server is shutting down.",
            )),

            (LifecycleState::Running, _) => self.handle_method(method, parameters),
        }
    }

    /// Handles a notification (no response is ever sent).
    /// Returns `Some(exit_code)` when the server should terminate.
    pub fn handle_notification(&mut self, method: &str, _parameters: Value) -> Option<i32> {
        match method {
            "exit" => Some(
                if self.lifecycle_state == LifecycleState::ShutdownRequested {
                    0
                } else {
                    1
                },
            ),

            _ => None,
        }
    }

    pub fn handle_method(
        &mut self,
        method: &str,
        parameters: Value,
    ) -> Result<Value, ResponseError> {
        match method {
            "workspace/open" => self.workspace_open(parameters),
            "workspace/close" => self.workspace_close(parameters),
            "files/list" => self.files_list(parameters),
            "files/get" => self.files_get(parameters),
            "files/match" => self.files_match(parameters),
            "files/add" => self.files_add(parameters),
            "files/remove" => self.files_remove(parameters),

            // TODO: Rest of the methods
            _ => Err(ResponseError::new(
                METHOD_NOT_FOUND,
                format!("method not found: \"{method}\"."),
            )),
        }
    }

    pub fn workspace_open(&mut self, parameters: Value) -> Result<Value, ResponseError> {
        let parameters: WorkspaceOpenParameters = serde_json::from_value(parameters)?;
        let mut root: PathBuf = PathBuf::from(&parameters.path);

        if let Ok(canonical_root) = root.canonicalize() {
            root = canonical_root;
        }

        for (id, workspace) in &self.workspaces {
            if workspace.root != root {
                continue;
            }

            return Ok(serde_json::to_value(WorkspaceOpenResult {
                workspace_id: *id,
                root,
                version: workspace.get_manifest().version,
            })
            .unwrap());
        }

        let workspace_id: u64 = self.next_workspace_id;
        let workspace: Workspace = Workspace::new(&root);
        let version: u32 = workspace.get_manifest().version;

        self.workspaces.insert(workspace_id, workspace);

        self.next_workspace_id += 1;

        Ok(serde_json::to_value(WorkspaceOpenResult {
            workspace_id,
            root,
            version,
        })
        .unwrap())
    }

    pub fn workspace_close(&mut self, parameters: Value) -> Result<Value, ResponseError> {
        let parameters: WorkspaceCloseParameters = serde_json::from_value(parameters)?;

        let workspace: Workspace = match self.workspaces.remove(&parameters.id) {
            Some(workspace) => workspace,
            None => return Err(ResponseError::new(INVALID_PARAMS, "invalid workspace ID.")),
        };

        workspace.write();

        Ok(json!(null))
    }

    fn get_workspace(&mut self, id: u64) -> Result<&Workspace, ResponseError> {
        match self.workspaces.get(&id) {
            Some(workspace) => Ok(workspace),
            None => Err(ResponseError::new(INVALID_PARAMS, "invalid workspace ID.")),
        }
    }

    fn get_workspace_mut(&mut self, id: u64) -> Result<&mut Workspace, ResponseError> {
        match self.workspaces.get_mut(&id) {
            Some(workspace) => Ok(workspace),
            None => Err(ResponseError::new(INVALID_PARAMS, "invalid workspace ID.")),
        }
    }

    pub fn files_list(&mut self, parameters: Value) -> Result<Value, ResponseError> {
        let parameters: FilesListParameters = serde_json::from_value(parameters)?;
        let workspace: &Workspace = self.get_workspace(parameters.workspace_id)?;

        let files_list: Vec<File> = workspace.index.list_files(&parameters.tags);

        Ok(serde_json::to_value(files_list).unwrap())
    }

    pub fn files_get(&mut self, parameters: Value) -> Result<Value, ResponseError> {
        let parameters: FilesGetParameters = serde_json::from_value(parameters)?;
        let workspace: &Workspace = self.get_workspace(parameters.workspace_id)?;

        let tags: Vec<String> = match workspace.index.files.get(&parameters.name) {
            Some(tags) => tags.clone(),
            None => return Err(ResponseError::new(FILE_NOT_FOUND, "file not found.")),
        };

        Ok(serde_json::to_value(File {
            name: parameters.name,
            tags,
        })
        .unwrap())
    }

    pub fn files_match(&mut self, parameters: Value) -> Result<Value, ResponseError> {
        let parameters: FilesMatchParameters = serde_json::from_value(parameters)?;
        let workspace: &Workspace = self.get_workspace(parameters.workspace_id)?;

        let files_list: Vec<File> = workspace.index.match_files(&parameters.pattern);

        Ok(serde_json::to_value(files_list).unwrap())
    }

    pub fn files_add(&mut self, parameters: Value) -> Result<Value, ResponseError> {
        let parameters: FilesAddParameters = serde_json::from_value(parameters)?;
        let workspace: &mut Workspace = self.get_workspace_mut(parameters.workspace_id)?;
        let matcher: &Matcher = workspace.get_matcher();

        let files: Vec<File> = parameters
            .names
            .into_iter()
            .map(|name| File {
                name: name.to_string(),
                tags: matcher.get_tags(name),
            })
            .collect();

        let mut added_files: Vec<File> = Vec::with_capacity(files.len());

        for file in files {
            if workspace.index.files.contains_key(&file.name) {
                continue;
            }

            added_files.push(file.clone());
            workspace.index.files.insert(file.name, file.tags);
        }

        Ok(serde_json::to_value(added_files).unwrap())
    }

    pub fn files_remove(&mut self, parameters: Value) -> Result<Value, ResponseError> {
        let parameters: FilesAddParameters = serde_json::from_value(parameters)?;
        let workspace: &mut Workspace = self.get_workspace_mut(parameters.workspace_id)?;

        let mut removed_files: Vec<File> = Vec::with_capacity(parameters.names.len());

        for name in parameters.names {
            if let Some(tags) = workspace.index.files.remove(&name) {
                removed_files.push(File { name, tags });
            }
        }

        Ok(serde_json::to_value(removed_files).unwrap())
    }
}
