//! Where the video lands in the window, and conversions between window
//! coordinates and the video's storage pixels.
//!
//! mpv scales the picture to the display aspect ratio and centres it with
//! black bars (letterbox or pillarbox); overlays and pointer hit tests use
//! the same rectangle.

/// The video's on-screen rectangle (window units, origin top left) and the
/// storage size of the frame drawn into it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VideoRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub storage_width: f32,
    pub storage_height: f32,
}

impl VideoRect {
    /// Fits a frame of `storage` pixels shown at `display_aspect` (width /
    /// height) into the window area `area` = `[x, y, width, height]`.
    pub fn fit(area: [f32; 4], display_aspect: f32, storage: [u32; 2]) -> Option<Self> {
        let [ax, ay, aw, ah] = area;
        if aw <= 0.0 || ah <= 0.0 || display_aspect <= 0.0 || storage[0] == 0 || storage[1] == 0 {
            return None;
        }
        let (width, height) = if aw / ah > display_aspect {
            (ah * display_aspect, ah)
        } else {
            (aw, aw / display_aspect)
        };
        Some(Self {
            x: ax + (aw - width) / 2.0,
            y: ay + (ah - height) / 2.0,
            width,
            height,
            storage_width: storage[0] as f32,
            storage_height: storage[1] as f32,
        })
    }

    fn scale(&self) -> (f32, f32) {
        (
            self.width / self.storage_width,
            self.height / self.storage_height,
        )
    }

    /// Storage pixel position to window position.
    pub fn to_window(&self, sx: f32, sy: f32) -> (f32, f32) {
        let (kx, ky) = self.scale();
        (self.x + sx * kx, self.y + sy * ky)
    }

    /// Window position to storage pixel position; `None` outside the video.
    pub fn to_storage(&self, wx: f32, wy: f32) -> Option<(f32, f32)> {
        let inside =
            wx >= self.x && wy >= self.y && wx < self.x + self.width && wy < self.y + self.height;
        if !inside {
            return None;
        }
        let (kx, ky) = self.scale();
        Some(((wx - self.x) / kx, (wy - self.y) / ky))
    }

    /// Storage rectangle `[x0, y0, x1, y1)` (end exclusive) in window units.
    pub fn rect_to_window(&self, r: [f32; 4]) -> [f32; 4] {
        let (x0, y0) = self.to_window(r[0], r[1]);
        let (x1, y1) = self.to_window(r[2], r[3]);
        [x0, y0, x1, y1]
    }
}

/// Display aspect from mpv's `dwidth`/`dheight`, else from the manifest's
/// `"16:9"`/`"4:3"` string, else the storage aspect.
pub fn display_aspect(
    display_size: Option<(i64, i64)>,
    dar: Option<&str>,
    storage: [u32; 2],
) -> f32 {
    if let Some((w, h)) = display_size.filter(|&(w, h)| w > 0 && h > 0) {
        return w as f32 / h as f32;
    }
    let parsed = dar.and_then(|d| {
        let (w, h) = d.split_once(':')?;
        Some(w.trim().parse::<f32>().ok()? / h.trim().parse::<f32>().ok()?)
    });
    parsed.unwrap_or(storage[0] as f32 / storage[1].max(1) as f32)
}
