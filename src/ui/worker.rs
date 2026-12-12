use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use eframe::egui;

use crate::document::compiler::{CompiledDocument, compile_document_with_mode};
use crate::document::model::Document;
use crate::document::profile::PrinterProfile;
use crate::simulator::canvas::{PaperEventMarker, simulate_commands};

pub struct RenderRequest {
    pub revision: u64,
    pub doc: Document,
    pub profile: PrinterProfile,
}

pub struct RenderResult {
    pub revision: u64,
    pub compiled: CompiledDocument,
    pub markers: Vec<PaperEventMarker>,
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
    pub truncated: bool,
}

/// Off-thread compiler + authentic dot-matrix rasterizer.
/// Coalesces rapid edits ("latest wins") so the egui UI thread never blocks while typing.
pub struct PreviewWorker {
    tx: Sender<RenderRequest>,
    rx: Receiver<RenderResult>,
}

impl PreviewWorker {
    pub fn spawn(ctx: egui::Context) -> Self {
        let (req_tx, req_rx) = mpsc::channel::<RenderRequest>();
        let (res_tx, res_rx) = mpsc::channel::<RenderResult>();

        thread::Builder::new()
            .name("sp300-preview-worker".into())
            .spawn(move || {
                while let Ok(mut req) = req_rx.recv() {
                    // Drain any newer queued requests so we only render the latest document state
                    while let Ok(newer) = req_rx.try_recv() {
                        req = newer;
                    }

                    let compiled = compile_document_with_mode(&req.doc, &req.profile, true);
                    let paper = simulate_commands(&compiled.commands, &req.profile);
                    let (width, height, rgba) = paper.render_rgba();

                    let result = RenderResult {
                        revision: req.revision,
                        compiled,
                        markers: paper.markers,
                        width,
                        height,
                        rgba,
                        truncated: paper.truncated,
                    };

                    if res_tx.send(result).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            })
            .expect("failed to spawn preview worker thread");

        Self {
            tx: req_tx,
            rx: res_rx,
        }
    }

    pub fn submit(&self, revision: u64, doc: Document, profile: PrinterProfile) {
        let _ = self.tx.send(RenderRequest {
            revision,
            doc,
            profile,
        });
    }

    /// Return the newest completed render result, discarding any older ones already in the queue.
    pub fn poll_latest(&self) -> Option<RenderResult> {
        let mut latest = None;
        while let Ok(res) = self.rx.try_recv() {
            latest = Some(res);
        }
        latest
    }
}
