//! Files the operating system asked the player to open (macOS Finder,
//! `open -a`, a double click on a `.mkv`). The macOS hook queues them from
//! the main thread, and the app takes the last one on its next frame, the
//! same way as a dropped file. Other platforms never queue anything.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use eframe::egui;

/// Shared queue of open requests, cloned into the hook and the app.
#[derive(Debug, Clone, Default)]
pub struct OpenRequests {
    queued: Arc<Mutex<Vec<PathBuf>>>,
    /// Set once the window exists, so a request can wake the event loop.
    repaint: Arc<OnceLock<egui::Context>>,
}

impl OpenRequests {
    /// Queues paths from one open request and asks for a frame.
    pub fn push(&self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        match self.queued.lock() {
            Ok(mut queued) => queued.extend(paths),
            // A poisoned queue still holds every path pushed so far.
            Err(poisoned) => poisoned.into_inner().extend(paths),
        }
        if let Some(ctx) = self.repaint.get() {
            ctx.request_repaint();
        }
    }

    /// Connects the queue to the window: requests made before this call wait
    /// for the first frame, later ones also request a repaint.
    pub fn attach(&self, ctx: &egui::Context) {
        let _ = self.repaint.set(ctx.clone());
    }

    /// Removes every queued path and returns the last one (the file to open).
    /// The earlier ones are dropped: only the most recent request is opened.
    pub fn take_last(&self) -> Option<PathBuf> {
        let mut queued = match self.queued.lock() {
            Ok(queued) => queued,
            Err(poisoned) => poisoned.into_inner(),
        };
        let last = queued.pop();
        queued.clear();
        last
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_last_queued_path_and_clears_the_rest() {
        let requests = OpenRequests::default();
        assert_eq!(requests.take_last(), None);
        requests.push(vec![PathBuf::from("a.mkv"), PathBuf::from("b.mkv")]);
        requests.push(vec![PathBuf::from("c.srt")]);
        assert_eq!(requests.take_last(), Some(PathBuf::from("c.srt")));
        assert_eq!(requests.take_last(), None);
    }

    #[test]
    fn an_empty_request_queues_nothing() {
        let requests = OpenRequests::default();
        requests.push(Vec::new());
        assert_eq!(requests.take_last(), None);
    }

    #[test]
    fn clones_share_one_queue() {
        let hook_side = OpenRequests::default();
        let app_side = hook_side.clone();
        hook_side.push(vec![PathBuf::from("film.mkv")]);
        assert_eq!(app_side.take_last(), Some(PathBuf::from("film.mkv")));
    }
}
