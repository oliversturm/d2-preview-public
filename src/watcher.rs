use anyhow::Result;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

pub struct FileWatcher {
    _watcher: RecommendedWatcher,
    pub receiver: Receiver<Result<Event, notify::Error>>,
    watched_path: Option<PathBuf>,
}

impl FileWatcher {
    pub fn new() -> Result<Self> {
        let (tx, rx) = mpsc::channel();

        let watcher = RecommendedWatcher::new(
            move |res| {
                let _ = tx.send(res);
            },
            notify::Config::default(),
        )?;

        Ok(Self {
            _watcher: watcher,
            receiver: rx,
            watched_path: None,
        })
    }

    pub fn watch(&mut self, path: &Path) -> Result<()> {
        // Unwatch previous path if any
        if let Some(ref old_path) = self.watched_path {
            let _ = self._watcher.unwatch(old_path);
        }

        // Watch new path
        self._watcher.watch(path, RecursiveMode::NonRecursive)?;
        self.watched_path = Some(path.to_path_buf());

        Ok(())
    }

    pub fn has_changes(&self) -> bool {
        // Non-blocking check for content modification events only
        // Filter out access, metadata, and other non-content events
        while let Ok(event_result) = self.receiver.try_recv() {
            if let Ok(event) = event_result {
                if is_content_change(&event.kind) {
                    return true;
                }
            }
        }
        false
    }

    pub fn drain_events(&self) {
        // Drain all pending events
        while self.receiver.try_recv().is_ok() {}
    }
}

/// Check if an event kind represents actual content modification
fn is_content_change(kind: &EventKind) -> bool {
    use notify::event::{CreateKind, DataChange, ModifyKind};

    matches!(
        kind,
        EventKind::Create(CreateKind::File)
            | EventKind::Modify(ModifyKind::Data(DataChange::Content))
            | EventKind::Modify(ModifyKind::Data(DataChange::Any))
            | EventKind::Modify(ModifyKind::Any)
    )
}
