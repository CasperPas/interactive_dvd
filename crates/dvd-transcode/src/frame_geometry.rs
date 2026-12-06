//! Output frame size and aspect, and how each domain's frames are fitted
//! into it.
//!
//! One video track needs one frame size and one sample aspect ratio. By
//! default the output keeps the largest source storage size and the disc's
//! display aspect; smaller domains are scaled up to it. When the disc mixes
//! 4:3 and 16:9 domains the output is 16:9 and the 4:3 domains are
//! pillarboxed (scaled to 3/4 of the width and padded). The upscale option
//! scales to 1080 lines with square pixels. Each domain gets a filter graph
//! and an [`OverlayPlacement`] that maps its button rectangles and overlay
//! images to the output frame.

use std::collections::BTreeMap;

use dvd_core::manifest::OverlayPlacement;

use crate::encode_settings::Deinterlace;

/// A domain's source picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceFrame {
    pub width: u32,
    pub height: u32,
    /// Displayed at 16:9 (else 4:3).
    pub wide: bool,
}

/// Lines of the upscaled output.
const UPSCALE_HEIGHT: u32 = 1080;

/// The output frame and the per-domain fitting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameGeometry {
    /// Output storage size `[width, height]`.
    pub output: [u32; 2],
    /// Output display aspect is 16:9 (else 4:3).
    pub wide: bool,
    pub placements: BTreeMap<String, OverlayPlacement>,
}

impl FrameGeometry {
    /// Plans the output for `domains` (domain id -> source frame).
    pub fn plan(domains: &BTreeMap<String, SourceFrame>, upscale: bool) -> Self {
        let wide = domains.values().any(|d| d.wide);
        let output = if upscale {
            let width = if wide { 1920 } else { 1440 };
            [width, UPSCALE_HEIGHT]
        } else {
            [
                domains.values().map(|d| d.width).max().unwrap_or(720),
                domains.values().map(|d| d.height).max().unwrap_or(480),
            ]
        };
        let placements = domains
            .iter()
            .map(|(id, d)| {
                // A 4:3 picture in a 16:9 frame covers 3/4 of the width.
                let width = if wide && !d.wide {
                    even(output[0] * 3 / 4)
                } else {
                    output[0]
                };
                let x0 = (output[0] - width) / 2;
                let placement = OverlayPlacement {
                    source: [d.width, d.height],
                    rect: [x0, 0, x0 + width, output[1]],
                };
                (id.clone(), placement)
            })
            .collect();
        Self {
            output,
            wide,
            placements,
        }
    }

    /// Display aspect ratio as written into the manifest.
    pub fn dar(&self) -> &'static str {
        if self.wide { "16:9" } else { "4:3" }
    }

    /// ffmpeg filter graph that turns `domain`'s frames into output frames.
    pub fn filter(&self, domain: &str, deinterlace: Deinterlace) -> String {
        let mut steps = Vec::new();
        match deinterlace {
            Deinterlace::Off => {}
            Deinterlace::Yadif => steps.push("yadif=mode=send_frame:deint=interlaced".to_owned()),
            Deinterlace::Bwdif => steps.push("bwdif=mode=send_frame:deint=interlaced".to_owned()),
        }
        if let Some(p) = self.placements.get(domain) {
            let [x0, y0, x1, y1] = p.rect;
            let (w, h) = (x1 - x0, y1 - y0);
            if [w, h] != p.source {
                steps.push(format!("scale={w}:{h}:flags=lanczos"));
            }
            if [w, h] != self.output {
                let [ow, oh] = self.output;
                steps.push(format!("pad={ow}:{oh}:{x0}:{y0}:black"));
            }
        }
        steps.push(format!("setdar={}", if self.wide { "16/9" } else { "4/3" }));
        steps.join(",")
    }
}

fn even(v: u32) -> u32 {
    v & !1
}
