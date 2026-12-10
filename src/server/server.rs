use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard},
    thread::JoinHandle,
};

use crate::{
    index::File,
    manifest::Tag,
    server::{
        FILE_NOT_FOUND, INVALID_PARAMS, INVALID_REQUEST, METHOD_NOT_FOUND, SERVER_NOT_INITIALIZED,
        file_watcher::spawn_watcher_thread, outgoing::OutgoingNotification, parameters::*,
        results::*, workspace::Workspace,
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

pub struct SharedServerState {
    pub shutting_down: Arc<RwLock<bool>>, // To avoid sharing "lifecycle_state".
    pub workspaces: Arc<RwLock<HashMap<u64, Workspace>>>,
    pub notifications: Arc<Mutex<Vec<OutgoingNotification>>>,
}

impl SharedServerState {
    pub fn new() -> Self {
        Self {
            shutting_down: Arc::new(RwLock::new(false)),
            workspaces: Arc::new(RwLock::new(HashMap::new())),
            notifications: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub fn get_shutting_down_lock(&self) -> RwLockReadGuard<'_, bool> {
        self.shutting_down.read().unwrap()
    }

    pub fn get_shutting_down_lock_mut(&mut self) -> RwLockWriteGuard<'_, bool> {
        self.shutting_down.write().unwrap()
    }

    pub fn get_workspaces_lock(&self) -> RwLockReadGuard<'_, HashMap<u64, Workspace>> {
        self.workspaces.read().unwrap()
    }

    pub fn get_workspaces_lock_mut(&mut self) -> RwLockWriteGuard<'_, HashMap<u64, Workspace>> {
        self.workspaces.write().unwrap()
    }
}

#[derive(Debug)]
pub enum MainThreadMessage {
    WorkspaceOpened { identifier: u64, root: PathBuf },
    WorkspaceClosed { identifier: u64, root: PathBuf },
}

pub struct Server {
    lifecycle_state: LifecycleState,
    next_workspace_id: u64,
    shared_server_state: SharedServerState,
    specialized_threads: Vec<JoinHandle<()>>,
    main_thread_message_sender: spmc::Sender<MainThreadMessage>,
}

impl Server {
    pub fn new() -> Self {
        let (sender, receiver) = spmc::channel();

        let mut server: Server = Self {
            lifecycle_state: LifecycleState::Uninitialized,
            next_workspace_id: 0,
            shared_server_state: SharedServerState::new(),
            specialized_threads: Vec::new(),
            main_thread_message_sender: sender,
        };

        server.specialized_threads.push(spawn_watcher_thread(
            &server.shared_server_state,
            receiver.clone(),
        ));

        return server;
    }

    pub fn poll_notifications(&mut self) -> Option<Vec<OutgoingNotification>> {
        let mut notifications: MutexGuard<Vec<OutgoingNotification>> =
            self.shared_server_state.notifications.lock().unwrap();

        if notifications.is_empty() {
            return None;
        }

        Some(notifications.drain(..).collect())
    }

    pub fn push_notification(&mut self, notification: OutgoingNotification) {
        self.shared_server_state
            .notifications
            .lock()
            .unwrap()
            .push(notification);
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

                self.push_notification(OutgoingNotification::new("initialized", None));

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
                "Server has not been initialized.",
            )),

            (LifecycleState::Running, "shutdown") => {
                self.lifecycle_state = LifecycleState::ShutdownRequested;

                let mut shutting_down: RwLockWriteGuard<bool> =
                    self.shared_server_state.get_shutting_down_lock_mut();

                *shutting_down = true;

                drop(shutting_down);

                self.specialized_threads
                    .drain(..)
                    .into_iter()
                    .for_each(|thread| {
                        thread.join().unwrap();
                    });

                Ok(Value::Null)
            }

            (LifecycleState::ShutdownRequested, _) => Err(ResponseError::new(
                INVALID_REQUEST,
                "Server is shutting down.",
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
            "workspaces/open" => self.workspaces_open(parameters),
            "workspaces/close" => self.workspaces_close(parameters),

            "files/list" => self.files_list(parameters),
            "files/get" => self.files_get(parameters),
            "files/match" => self.files_match(parameters),
            "files/add" => self.files_add(parameters),
            "files/remove" => self.files_remove(parameters),

            "tags/list" => self.tags_list(parameters),
            "tags/create" => self.tags_create(parameters),
            "tags/update" => self.tags_update(parameters),
            "tags/delete" => self.tags_delete(parameters),
            "tags/assign" => self.tags_assign(parameters),
            "tags/unassign" => self.tags_unassign(parameters),

            // TODO: Rest of the methods
            _ => Err(ResponseError::new(
                METHOD_NOT_FOUND,
                format!("Method not found: \"{method}\"."),
            )),
        }
    }

    pub fn workspaces_open(&mut self, parameters: Value) -> Result<Value, ResponseError> {
        let parameters: WorkspaceOpenParameters = serde_json::from_value(parameters)?;
        let mut root: PathBuf = PathBuf::from(&parameters.path);

        if let Ok(canonical_root) = root.canonicalize() {
            root = canonical_root;
        }

        let mut workspaces: RwLockWriteGuard<HashMap<u64, Workspace>> =
            self.shared_server_state.workspaces.write().unwrap();

        for (id, workspace) in workspaces.iter() {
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

        workspaces.insert(workspace_id, workspace);

        let _ = self
            .main_thread_message_sender
            .send(MainThreadMessage::WorkspaceOpened {
                identifier: workspace_id,
                root: root.clone(),
            });

        self.next_workspace_id += 1;

        Ok(serde_json::to_value(WorkspaceOpenResult {
            workspace_id,
            root,
            version,
        })
        .unwrap())
    }

    pub fn workspaces_close(&mut self, parameters: Value) -> Result<Value, ResponseError> {
        let parameters: WorkspaceCloseParameters = serde_json::from_value(parameters)?;

        let mut workspaces: RwLockWriteGuard<HashMap<u64, Workspace>> =
            self.shared_server_state.get_workspaces_lock_mut();

        let workspace: Workspace = match workspaces.remove(&parameters.id) {
            Some(workspace) => workspace,
            None => return Err(ResponseError::new(INVALID_PARAMS, "Invalid workspace ID.")),
        };

        let _ = self
            .main_thread_message_sender
            .send(MainThreadMessage::WorkspaceClosed {
                identifier: parameters.id,
                root: workspace.root.clone(),
            });

        workspace.write();

        Ok(json!(null))
    }

    fn get_workspace<'a>(
        &self,
        id: u64,
        workspaces_lock: &'a RwLockReadGuard<HashMap<u64, Workspace>>,
    ) -> Result<&'a Workspace, ResponseError> {
        match workspaces_lock.get(&id) {
            Some(workspace) => Ok(workspace),
            None => Err(ResponseError::new(INVALID_PARAMS, "Invalid workspace ID.")),
        }
    }

    pub fn files_list(&mut self, parameters: Value) -> Result<Value, ResponseError> {
        let parameters: FilesListParameters = serde_json::from_value(parameters)?;

        let workspaces_lock: RwLockReadGuard<HashMap<u64, Workspace>> =
            self.shared_server_state.get_workspaces_lock();

        let workspace: &Workspace =
            self.get_workspace(parameters.workspace_id, &workspaces_lock)?;

        let files_list: Vec<File> = workspace.index.list_files(&parameters.tags);

        Ok(serde_json::to_value(files_list).unwrap())
    }

    pub fn files_get(&self, parameters: Value) -> Result<Value, ResponseError> {
        let parameters: FilesGetParameters = serde_json::from_value(parameters)?;

        let workspaces_lock: RwLockReadGuard<HashMap<u64, Workspace>> =
            self.shared_server_state.get_workspaces_lock();

        let workspace: &Workspace =
            self.get_workspace(parameters.workspace_id, &workspaces_lock)?;

        let tags: Vec<String> = match workspace.index.files.get(&parameters.name) {
            Some(tags) => tags.clone(),
            None => return Err(ResponseError::new(FILE_NOT_FOUND, "File not found.")),
        };

        Ok(serde_json::to_value(File {
            name: parameters.name,
            tags,
        })
        .unwrap())
    }

    pub fn files_match(&mut self, parameters: Value) -> Result<Value, ResponseError> {
        let parameters: FilesMatchParameters = serde_json::from_value(parameters)?;

        let workspaces_lock: RwLockReadGuard<HashMap<u64, Workspace>> =
            self.shared_server_state.get_workspaces_lock();

        let workspace: &Workspace =
            self.get_workspace(parameters.workspace_id, &workspaces_lock)?;

        let files_list: Vec<File> = workspace.index.match_files(&parameters.pattern);

        Ok(serde_json::to_value(files_list).unwrap())
    }

    pub fn files_add(&mut self, parameters: Value) -> Result<Value, ResponseError> {
        let parameters: FilesAddParameters = serde_json::from_value(parameters)?;

        let mut workspaces_lock: RwLockWriteGuard<HashMap<u64, Workspace>> =
            self.shared_server_state.get_workspaces_lock_mut();

        let workspace: &mut Workspace = match workspaces_lock.get_mut(&parameters.workspace_id) {
            Some(workspace) => workspace,
            None => return Err(ResponseError::new(INVALID_PARAMS, "Invalid workspace ID.")),
        };

        let added_files: Vec<File> = workspace.add_files(parameters.names);

        Ok(serde_json::to_value(added_files).unwrap())
    }

    pub fn files_remove(&mut self, parameters: Value) -> Result<Value, ResponseError> {
        let parameters: FilesAddParameters = serde_json::from_value(parameters)?;

        let mut workspaces_lock: RwLockWriteGuard<HashMap<u64, Workspace>> =
            self.shared_server_state.get_workspaces_lock_mut();

        let workspace: &mut Workspace = match workspaces_lock.get_mut(&parameters.workspace_id) {
            Some(workspace) => workspace,
            None => return Err(ResponseError::new(INVALID_PARAMS, "Invalid workspace ID.")),
        };

        let removed_files: Vec<File> = workspace.remove_files(parameters.names);

        Ok(serde_json::to_value(removed_files).unwrap())
    }

    pub fn tags_list(&mut self, parameters: Value) -> Result<Value, ResponseError> {
        let parameters: TagsListParameters = serde_json::from_value(parameters)?;

        let workspaces_lock: RwLockReadGuard<HashMap<u64, Workspace>> =
            self.shared_server_state.get_workspaces_lock();

        let workspace: &Workspace =
            self.get_workspace(parameters.workspace_id, &workspaces_lock)?;

        Ok(serde_json::to_value(workspace.get_manifest().list_tags()).unwrap())
    }

    pub fn tags_create(&mut self, parameters: Value) -> Result<Value, ResponseError> {
        let parameters: TagsCreateParameters = serde_json::from_value(parameters)?;

        let mut workspaces_lock: RwLockWriteGuard<HashMap<u64, Workspace>> =
            self.shared_server_state.get_workspaces_lock_mut();

        let workspace: &mut Workspace = match workspaces_lock.get_mut(&parameters.workspace_id) {
            Some(workspace) => workspace,
            None => return Err(ResponseError::new(INVALID_PARAMS, "Invalid workspace ID.")),
        };

        let created_tags: Vec<Tag> = workspace
            .create_tags(parameters.tags)
            .map_err(|error| ResponseError::new(INVALID_PARAMS, error))?;

        Ok(serde_json::to_value(created_tags).unwrap())
    }

    pub fn tags_update(&mut self, parameters: Value) -> Result<Value, ResponseError> {
        let parameters: TagsUpdateParameters = serde_json::from_value(parameters)?;

        let mut workspaces_lock: RwLockWriteGuard<HashMap<u64, Workspace>> =
            self.shared_server_state.get_workspaces_lock_mut();

        let workspace: &mut Workspace = match workspaces_lock.get_mut(&parameters.workspace_id) {
            Some(workspace) => workspace,
            None => return Err(ResponseError::new(INVALID_PARAMS, "Invalid workspace ID.")),
        };

        let updated_tags: Vec<Tag> = workspace
            .update_tags(parameters.tags)
            .map_err(|error| ResponseError::new(INVALID_PARAMS, error))?;

        Ok(serde_json::to_value(updated_tags).unwrap())
    }

    pub fn tags_delete(&mut self, parameters: Value) -> Result<Value, ResponseError> {
        let parameters: TagsDeleteParameters = serde_json::from_value(parameters)?;

        let mut workspaces_lock: RwLockWriteGuard<HashMap<u64, Workspace>> =
            self.shared_server_state.get_workspaces_lock_mut();

        let workspace: &mut Workspace = match workspaces_lock.get_mut(&parameters.workspace_id) {
            Some(workspace) => workspace,
            None => return Err(ResponseError::new(INVALID_PARAMS, "Invalid workspace ID.")),
        };

        let deleted_tags: Vec<Tag> = workspace
            .delete_tags(parameters.tags)
            .map_err(|error| ResponseError::new(INVALID_PARAMS, error))?;

        Ok(serde_json::to_value(deleted_tags).unwrap())
    }

    pub fn tags_assign(&mut self, parameters: Value) -> Result<Value, ResponseError> {
        let parameters: TagsAssignParameters = serde_json::from_value(parameters)?;

        let mut workspaces_lock: RwLockWriteGuard<HashMap<u64, Workspace>> =
            self.shared_server_state.get_workspaces_lock_mut();

        let workspace: &mut Workspace = match workspaces_lock.get_mut(&parameters.workspace_id) {
            Some(workspace) => workspace,
            None => return Err(ResponseError::new(INVALID_PARAMS, "Invalid workspace ID.")),
        };

        let (names, tags) = workspace.assign_tags(parameters.names, parameters.tags);

        Ok(serde_json::to_value(TagsAffectResult { names, tags }).unwrap())
    }

    pub fn tags_unassign(&mut self, parameters: Value) -> Result<Value, ResponseError> {
        let parameters: TagsUnassignParameters = serde_json::from_value(parameters)?;

        let mut workspaces_lock: RwLockWriteGuard<HashMap<u64, Workspace>> =
            self.shared_server_state.get_workspaces_lock_mut();

        let workspace: &mut Workspace = match workspaces_lock.get_mut(&parameters.workspace_id) {
            Some(workspace) => workspace,
            None => return Err(ResponseError::new(INVALID_PARAMS, "Invalid workspace ID.")),
        };

        let (names, tags) = workspace.unassign_tags(parameters.names, parameters.tags);

        Ok(serde_json::to_value(TagsAffectResult { names, tags }).unwrap())
    }
}
