# Design Guidelines: InterDVD

Both windows (InterDVD Player and InterDVD Packer) share one dark look. The values live in one place,
the `dvd-ui-theme` crate (`crates/dvd-ui-theme/src/lib.rs`); `dvd_ui_theme::apply(ctx)` installs them as
the egui style at start-up. Use the named constants; do not write colours or sizes inline.

## Principles

- **The picture comes first.** In the player the video fills the window; controls float over it and get
  out of the way after 2.5 s without input. Nothing reserves space around the video.
- **Dark and quiet.** Surfaces step up in lightness from the window floor; one accent colour marks
  progress, selection and focus. Warnings and errors use their own two colours and nothing else.
- **Plain words.** Labels name the action ("Root Menu", "Start pack"); errors say what happened and what to
  do, in that order.
- **Native where it matters.** Window dragging, resizing and snapping are handed to the system; macOS
  keeps its traffic lights. When a platform misbehaves, fall back to the system frame
  (`--native-frame`) rather than ship a broken window.

## Colour (`colour::`)

| Token | sRGB | Use |
|---|---|---|
| `BACKGROUND` | `#0b0c0e` | Window floor, work areas (packer central panel) |
| `SURFACE` | `#16171a` | Panels, popups, menus |
| `SURFACE_RAISED` | `#1f2125` | Resting buttons and fields |
| `SURFACE_HOVER` | `#2b2e34` | Widgets under the pointer, open menus |
| `BORDER` | `#2f3238` | Hairlines and separators |
| `TEXT` | `#e8e9eb` | Text and icons |
| `TEXT_MUTED` | `#9a9ea6` | Secondary text: times, hints, unselected tabs |
| `ACCENT` / `ACCENT_PRESSED` | `#3d8bff` / `#2f6fd0` | Progress, selection, focus; selected tab and pressed state |
| `WARNING` / `DANGER` | `#e8b04b` / `#f0605a` | Warnings / errors (text colour) |
| `CLOSE_HOVER` | `#c42b1c` | Hover fill of the window close button only |
| `GLASS_TINT` | black-ish, alpha 140 | Tint over the blurred video behind floating controls |
| `GLASS_FLAT` | `#131416`, alpha 220 | Floating controls without blur |
| `GLASS_STROKE` | white, alpha ~20 | Edge of floating controls |

On the player's floating controls (dark glass over video) widgets use translucent white fills instead of
the solid surfaces (`osc_pill::glass_visuals`), and the volume slider fills with the accent up to its value.

## Spacing, radii, type, motion

- **Spacing (`spacing::`):** 4, 8, 12, 16, 24 points (`XS` .. `XL`). Gaps between related items use `S`,
  panel padding `M`/`L`, sections `XL`.
- **Corner radii (`radius::`):** 4 small, 8 medium (menus, popups), 12 large (windows), 16 for the
  floating controller. Buttons use 6.
- **Type (`type_scale::`):** 11 caption, 13 body and buttons, 15 title, 18 heading; monospace 12 for times,
  paths and codes. egui's bundled fonts (Ubuntu-Light, Hack) are used on every OS.
- **Motion (`motion::`):** 0.2 s for fades of floating controls, 0.08 s for hover and press.

## Player

- **Title bar:** 32 pt over the top of the video with a soft dark gradient so the title reads on bright
  video. Caption buttons are 46 pt wide, icons drawn as 10 pt line art; close turns `CLOSE_HOVER`.
- **Floating controller:** centred near the bottom, at most 680 pt wide, 16 pt from the edges, radius 16.
  Rows from top: DVD group (interactive files only: Root Menu and Title Menu left; Audio, Subtitles, Angle
  right), transport (mute and volume left; previous chapter, play/pause, next chapter centred; fullscreen
  right; for plain files Audio and Subtitles sit left of fullscreen), seek row (elapsed, bar, length).
- **Seek bar:** 4 pt track (6 pt under the pointer), accent fill up to the position, small gaps at chapter starts, a time bubble
  (with chapter number) over the pointer. Disabled (muted) when a seek would be refused.
- **Menus:** open above their button so they do not cover the controls; the current choice is
  highlighted; "Off" first for subtitles. Entries name the track ("VTS 2 titles audio 0 (AC3 2ch, en)").
- **Backdrop:** blurred video under a dark tint; if blurring is too slow (median GPU time above 1.5 ms), a
  flat translucent fill. The two must look alike in weight; text contrast is checked on the flat fill.
- **Icons:** drawn with the painter (`ui/icons.rs`), 14 pt (play/pause 18 pt), in `TEXT`.

## Packer

- Top panel (`SURFACE`, border below): source and output rows, ffmpeg status, then the tab strip as a
  segmented row (selected tab filled with `ACCENT_PRESSED`, others `SURFACE_RAISED` with muted text).
- Central panel on `BACKGROUND` holds the selected tab; the footer (`SURFACE`, border above) holds the
  progress bars, Start/Cancel/Resume and the log.
- Warnings and errors appear inline next to what they are about, in `WARNING` / `DANGER`.
- **Video > Advanced:** a collapsible section, closed by default, titled "Advanced (N changed)" so the count
  shows while it is closed. Its rows are the encoder's own options in the order the option table gives, with
  "Reset to defaults" first and "Test settings" last; the title keeps its id when the count changes, so the
  section stays open while options are edited. Encoders without options say so in one muted line.
