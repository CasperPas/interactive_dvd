//! Golden images of every corpus menu button set. Skipped unless both
//! `IDVD_CORPUS` (directory of discs) and `IDVD_GOLDEN_DIR` (outside the
//! repository) are set. With `IDVD_GOLDEN_WRITE=1` the rendered images are
//! written as the new goldens (after checking them by eye against a
//! reference player); otherwise every image must match its golden byte for
//! byte, and a missing golden fails.

use std::path::{Path, PathBuf};

use dvd_parser::error::Result;
use dvd_parser::vob::{
    CollectedButtonSet, DomainPlan, ExtractSink, Progress, SegmentSummary, SpuPacket, disc_domains,
    plan_domain_with_probe, walk_domain,
};
use dvd_spu::{ButtonSetOverlay, RgbaImage};

/// Renders every button set of a domain into named PNGs.
struct GoldenSink<'a> {
    plan: &'a DomainPlan,
    overlay: ButtonSetOverlay,
    images: Vec<(String, Vec<u8>)>,
}

impl ExtractSink for GoldenSink<'_> {
    fn is_complete(&mut self, _: &DomainPlan, _: usize) -> bool {
        false
    }
    fn begin_segment(&mut self, _: &DomainPlan, _: usize) -> Result<()> {
        Ok(())
    }
    fn pack(&mut self, _: usize, _: usize, _: &[u8]) -> Result<()> {
        Ok(())
    }
    fn subpicture(&mut self, segment: usize, cell: usize, unit: SpuPacket) -> Result<()> {
        let c = &self.plan.segments[segment].cells[cell];
        self.overlay.subpicture(c.vob_id, c.cell_id, unit);
        Ok(())
    }
    fn button_set(&mut self, segment: usize, cell: usize, set: CollectedButtonSet) -> Result<()> {
        let planned = &self.plan.segments[segment].cells[cell];
        let v = &self.plan.input.video;
        let frame = (u32::from(v.width), u32::from(v.height));
        let presentation = planned.presentation.as_ref();
        let r = self
            .overlay
            .render(&set, presentation, frame)
            .unwrap_or_else(|_| ButtonSetOverlay::render_without_spu(&set, presentation, frame));
        let stem = format!(
            "{}-v{}c{}-{:.3}",
            self.plan.input.domain, set.vob_id, set.cell_id, set.from
        );
        let png = |img: &RgbaImage| img.to_png().expect("PNG encodes");
        self.images
            .push((format!("{stem}-base.png"), png(&r.images.base)));
        for (i, b) in r.images.buttons.iter().enumerate() {
            if let Some(b) = b {
                self.images
                    .push((format!("{stem}-b{:02}-select.png", i + 1), png(&b.select)));
                self.images
                    .push((format!("{stem}-b{:02}-action.png", i + 1), png(&b.action)));
            }
        }
        Ok(())
    }
    fn end_segment(&mut self, _: usize, _: SegmentSummary) -> Result<()> {
        Ok(())
    }
    fn progress(&mut self, _: &Progress<'_>) {}
}

fn corpus_discs(root: &Path) -> Vec<PathBuf> {
    let mut discs: Vec<PathBuf> = std::fs::read_dir(root)
        .expect("IDVD_CORPUS is readable")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| dvd_parser::open(p).is_ok())
        .collect();
    discs.sort();
    discs
}

#[test]
fn corpus_menus_match_golden_images() {
    let (Some(corpus), Some(golden)) = (
        std::env::var_os("IDVD_CORPUS"),
        std::env::var_os("IDVD_GOLDEN_DIR"),
    ) else {
        eprintln!("IDVD_CORPUS or IDVD_GOLDEN_DIR not set; skipping");
        return;
    };
    let write = std::env::var("IDVD_GOLDEN_WRITE").is_ok_and(|v| v == "1");
    let mut checked = 0;
    let mut mismatches = Vec::new();
    for disc_path in corpus_discs(Path::new(&corpus)) {
        let source = dvd_parser::open(&disc_path).unwrap();
        let disc = dvd_parser::parse_disc(source.as_ref()).unwrap();
        let label = disc_path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let out_dir = Path::new(&golden).join(&label);
        for input in disc_domains(&disc).into_iter().filter(|d| d.is_menu()) {
            let plan = plan_domain_with_probe(source.as_ref(), input).unwrap();
            let mut sink = GoldenSink {
                plan: &plan,
                overlay: ButtonSetOverlay::new(),
                images: Vec::new(),
            };
            walk_domain(source.as_ref(), &plan, &mut sink).unwrap();
            for (name, png) in sink.images {
                let path = out_dir.join(&name);
                if write {
                    std::fs::create_dir_all(&out_dir).unwrap();
                    std::fs::write(&path, &png).unwrap();
                } else if std::fs::read(&path).ok().as_deref() != Some(png.as_slice()) {
                    mismatches.push(format!("{label}/{name}"));
                }
                checked += 1;
            }
        }
    }
    eprintln!(
        "{checked} menu images {}",
        if write { "written" } else { "compared" }
    );
    assert!(mismatches.is_empty(), "differ from golden: {mismatches:?}");
}
