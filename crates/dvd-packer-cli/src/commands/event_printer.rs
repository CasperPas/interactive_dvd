//! Prints pack events on a background thread: progress on stderr (at most
//! one line per 5 % step per domain or segment), everything else on stdout.

use std::collections::BTreeMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

use dvd_transcode::PackEvent;

/// The printing thread and the sender that feeds it.
#[derive(Debug)]
pub struct EventPrinter {
    tx: Sender<PackEvent>,
    handle: JoinHandle<()>,
}

impl EventPrinter {
    pub fn start() -> Self {
        let (tx, rx) = channel();
        let handle = std::thread::spawn(move || print_events(&rx));
        Self { tx, handle }
    }

    pub fn sender(&self) -> Sender<PackEvent> {
        self.tx.clone()
    }

    /// Waits until every event sent so far is printed (all other senders
    /// must be dropped first).
    pub fn finish(self) {
        drop(self.tx);
        let _ = self.handle.join();
    }
}

fn print_events(rx: &Receiver<PackEvent>) {
    let mut steps: BTreeMap<String, u64> = BTreeMap::new();
    let mut step = |key: &str, done: f64, total: f64| -> Option<u64> {
        let percent = if total > 0.0 {
            (done / total * 100.0) as u64
        } else {
            100
        };
        let s = percent.min(100) / 5;
        (steps.insert(key.to_owned(), s) != Some(s)).then_some(percent.min(100))
    };
    for event in rx {
        match event {
            PackEvent::Stage(s) => println!("== {s:?}"),
            PackEvent::Info(line) => println!("{line}"),
            PackEvent::Warning(line) => println!("warning: {line}"),
            PackEvent::Extract {
                domain,
                sectors_done,
                sectors_total,
                resumed,
            } => {
                if let Some(p) = step(&domain, sectors_done as f64, sectors_total as f64) {
                    let note = if resumed { ", resumed" } else { "" };
                    eprintln!("[{domain}] {p:3}% ({sectors_done}/{sectors_total} sectors){note}");
                }
            }
            PackEvent::EncodePlan { segments } => {
                let seconds: f64 = segments.iter().map(|s| s.1).sum();
                println!("{} segment(s), {seconds:.1} s of source", segments.len());
            }
            PackEvent::SegmentResumed { segment } => {
                println!("{segment}: already encoded with these settings, reused")
            }
            PackEvent::SegmentStarted { segment, seconds } => {
                println!("{segment}: encoding {seconds:.3} s")
            }
            PackEvent::Encode {
                segment,
                done_seconds,
                total_seconds,
                fps,
                speed,
            } => {
                if let Some(p) = step(&segment, done_seconds, total_seconds) {
                    let fps = fps.map_or_else(String::new, |f| format!(", {f:.0} fps"));
                    let speed = speed.map_or_else(String::new, |s| format!(", {s:.1}x"));
                    eprintln!("[{segment}] {p:3}%{fps}{speed}");
                }
            }
            PackEvent::SegmentFinished {
                segment,
                elapsed_seconds,
            } => {
                println!("{segment}: encoded in {elapsed_seconds:.1} s")
            }
            PackEvent::Mux {
                done_seconds,
                total_seconds,
            } => {
                if let Some(p) = step("mux", done_seconds, total_seconds) {
                    eprintln!("[mux] {p:3}%");
                }
            }
        }
    }
}
