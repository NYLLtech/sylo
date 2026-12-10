use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, RwLock, mpsc::channel},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use crate::{
    server::{
        outgoing::OutgoingNotification,
        parameters::{FilesAddParameters, FilesystemRenamedParameters},
        server::{MainThreadMessage, SharedServerState},
        workspace::Workspace,
    },
    utils::normalize_path,
};

use notify::{
    Config, Event, EventKind, EventKindMask, RecommendedWatcher, RecursiveMode, WatchPathConfig,
    Watcher,
    event::{CreateKind, ModifyKind, RemoveKind, RenameMode},
};
use serde_json::Value;
use spmc::Receiver;

#[inline(always)]
fn path_into_name(workspace_root: impl AsRef<Path>, path: PathBuf) -> String {
    normalize_path(path.strip_prefix(&workspace_root).unwrap())
}

/// Note: Also strips away any directory from the output.
#[inline(always)]
fn paths_into_names(workspace_root: impl AsRef<Path>, paths: Vec<PathBuf>) -> Vec<String> {
    paths
        .into_iter()
        .filter(|path| !path.is_dir()) // Unverifiable paths will pass through.
        .map(|path| path_into_name(&workspace_root, path))
        .collect()
}

#[inline(always)]
fn filesystem_added_notification(
    workspace_id: u64,
    workspace_root: impl AsRef<Path>,
    paths: Vec<PathBuf>,
) -> Option<OutgoingNotification> {
    let names: Vec<String> = paths_into_names(workspace_root, paths);

    if names.is_empty() {
        return None;
    }

    let parameters: Option<Value> = Some(
        serde_json::to_value(FilesAddParameters {
            workspace_id,
            names,
        })
        .unwrap(),
    );

    Some(OutgoingNotification::new("filesystem/added", parameters))
}

#[inline(always)]
fn filesystem_removed_notification(
    workspace_id: u64,
    workspace_root: impl AsRef<Path>,
    paths: Vec<PathBuf>,
) -> Option<OutgoingNotification> {
    let names: Vec<String> = paths_into_names(workspace_root, paths);

    if names.is_empty() {
        return None;
    }

    let parameters: Option<Value> = Some(
        serde_json::to_value(FilesAddParameters {
            workspace_id,
            names,
        })
        .unwrap(),
    );

    Some(OutgoingNotification::new("filesystem/removed", parameters))
}

#[inline(always)]
fn filesystem_renamed_notification(
    workspace_id: u64,
    workspace_root: impl AsRef<Path>,
    paths: Vec<PathBuf>,
) -> Option<OutgoingNotification> {
    let files: HashMap<String, String> = paths
        .into_iter()
        .array_chunks::<2>()
        .filter(|[_, new_path]| !new_path.is_dir())
        .map(|[old_path, new_path]| {
            (
                path_into_name(&workspace_root, old_path),
                path_into_name(&workspace_root, new_path),
            )
        })
        .collect();

    if files.is_empty() {
        return None;
    }

    let parameters: Option<Value> = Some(
        serde_json::to_value(FilesystemRenamedParameters {
            workspace_id,
            files,
        })
        .unwrap(),
    );

    Some(OutgoingNotification::new("filesystem/renamed", parameters))
}

#[inline(always)]
fn postprocess_event(mut event: Event) -> Option<Event> {
    let new_kind: EventKind = match event.kind {
        EventKind::Modify(ModifyKind::Name(RenameMode::Any)) => {
            let mut assumed_rename_mode: Option<RenameMode> = None;

            for path in &event.paths {
                let exists: bool = path.try_exists().ok()?;

                let rename_mode_of_path: RenameMode = if exists {
                    RenameMode::To
                } else {
                    RenameMode::From
                };

                match (assumed_rename_mode, exists) {
                    (None, _) => assumed_rename_mode = Some(rename_mode_of_path),
                    (Some(RenameMode::From), true) => return None,
                    (Some(RenameMode::To), false) => return None,
                    _ => unreachable!(),
                }
            }

            EventKind::Modify(ModifyKind::Name(assumed_rename_mode?))
        }
        EventKind::Remove(RemoveKind::Any) => EventKind::Remove(RemoveKind::File), // This assumption will be later enforced (best-effort but not certain) to be true by "paths_into_names".
        _ => event.kind,
    };

    event.kind = new_kind;

    Some(event)
}

const WRITE_DELAY_MS: u64 = 50;

#[inline(always)]
fn watch(
    shutting_down: Arc<RwLock<bool>>,
    workspaces: Arc<RwLock<HashMap<u64, Workspace>>>,
    notifications: Arc<Mutex<Vec<OutgoingNotification>>>,
    main_thread_message_receiver: Receiver<MainThreadMessage>,
) {
    eprintln!("[FILE WATCHER] Thread started.");

    let mut workspaces: HashMap<u64, PathBuf> = workspaces
        .read()
        .unwrap()
        .iter()
        .map(|(idenfitier, workspace)| (*idenfitier, workspace.root.clone()))
        .collect();

    let (sender, receiver) = channel();

    let watcher_configuration: Config = Config::default().with_event_kinds(
        EventKindMask::CREATE | EventKindMask::REMOVE | EventKindMask::MODIFY_NAME,
    );

    let mut watcher: RecommendedWatcher =
        RecommendedWatcher::new(sender, watcher_configuration).unwrap();

    let mut pending_notifications: Vec<OutgoingNotification> = Vec::new();
    let mut write_deadline: Instant = Instant::now() + Duration::from_millis(WRITE_DELAY_MS);

    loop {
        let is_shutting_down: bool = match shutting_down.read().ok() {
            Some(shutting_down) => *shutting_down,
            None => true,
        };

        if is_shutting_down {
            break;
        }

        if let Some(message) = main_thread_message_receiver.try_recv().ok() {
            eprintln!(
                "[FILE WATCHER] File watcher received a message: {:?}",
                &message
            );

            match message {
                MainThreadMessage::WorkspaceOpened { identifier, root } => {
                    // TODO: Periodically retry to watch.
                    if let Err(error) = watcher.watch_with(
                        &root,
                        WatchPathConfig::new(RecursiveMode::Recursive).with_user_data(identifier),
                    ) {
                        eprintln!("[FILE WATCHER] Failed to watch directory: {error}");
                    };

                    workspaces.insert(identifier, root);
                }
                MainThreadMessage::WorkspaceClosed { identifier, root } => {
                    if let Err(error) = watcher.unwatch(&root) {
                        eprintln!("[FILE WATCHER] Failed to unwatch directory: {error}");
                    };

                    workspaces.remove(&identifier);
                }
            }

            eprintln!("[FILE WATCHER] Workspaces: {:?}", workspaces);
        }

        if Instant::now() >= write_deadline {
            write_deadline = Instant::now() + Duration::from_millis(WRITE_DELAY_MS);

            if !pending_notifications.is_empty() {
                eprintln!("[FILE WATCHER] Writing notifications");

                notifications
                    .lock()
                    .unwrap()
                    .append(&mut pending_notifications);

                eprintln!("[FILE WATCHER] Wrote notifications");
            }
        }

        let event: Result<Event, notify::Error> = if let Some(event) = receiver.try_recv().ok() {
            event
        } else {
            continue;
        };

        let event: Event = match event {
            Ok(event) => event,
            Err(e) => {
                eprintln!("[FILE WATCHER] Watch error: {:?}", e);

                continue;
            }
        };

        let workspace_id: u64 = event.user_data().unwrap();

        let workspace_root: &Path = if let Some(workspace_root) = workspaces.get(&workspace_id) {
            workspace_root
        } else {
            continue;
        };

        let event: Event = if let Some(event) = postprocess_event(event) {
            event
        } else {
            continue;
        };

        eprintln!("{event:?}");

        let notification: Option<OutgoingNotification> = match event.kind {
            EventKind::Create(CreateKind::File)
            | EventKind::Modify(ModifyKind::Name(RenameMode::To)) => {
                filesystem_added_notification(workspace_id, workspace_root, event.paths)
            }
            EventKind::Modify(ModifyKind::Name(RenameMode::Both)) => {
                filesystem_renamed_notification(workspace_id, workspace_root, event.paths)
            }
            EventKind::Remove(RemoveKind::File)
            | EventKind::Modify(ModifyKind::Name(RenameMode::From)) => {
                filesystem_removed_notification(workspace_id, workspace_root, event.paths)
            }
            _ => continue,
        };

        if let Some(notification) = notification {
            pending_notifications.push(notification);
        }
    }

    eprintln!("[FILE WATCHER] Thread stopped.");
}

pub fn spawn_watcher_thread(
    shared_server_state: &SharedServerState,
    main_thread_message_receiver: Receiver<MainThreadMessage>,
) -> JoinHandle<()> {
    let shutting_down: Arc<RwLock<bool>> = shared_server_state.shutting_down.clone();
    let workspaces: Arc<RwLock<HashMap<u64, Workspace>>> = shared_server_state.workspaces.clone();
    let notifications: Arc<Mutex<Vec<OutgoingNotification>>> =
        shared_server_state.notifications.clone();

    thread::spawn(move || {
        watch(
            shutting_down,
            workspaces,
            notifications,
            main_thread_message_receiver,
        );
    })
}
