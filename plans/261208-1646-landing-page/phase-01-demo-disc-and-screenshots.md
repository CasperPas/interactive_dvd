---
phase: 1
title: "Demo disc and screenshots"
status: completed
priority: P1
effort: "1d"
dependencies: []
---

# Phase 1: Demo disc and screenshots

## Overview
Make a small DVD of our own, pack it, and take the page's pictures from the real apps.

## Requirements
- One script makes the disc, downloading the film (checked by SHA-256) if it is missing: NTSC 16:9, a root menu with four highlighted buttons (Play,
  Chapters, Audio, Extras), one title of about 60 s with four chapters, and two audio tracks.
- The title is about 60 s of Big Buck Bunny (four scenes, one per chapter; Blender Foundation, CC BY 3.0). The menu
  background is a frame of the film. The second audio track must differ audibly from the first.
- The disc, the `.mkv` and intermediate files stay out of git. Only the script and the finished screenshots go in.

## Related Code Files
- Create: `tools/demo-disc/make-demo-disc.py`, `tools/demo-disc/player-shots.txt`, `tools/demo-disc/packer-shots.txt`
- Create: `site/images/*.webp`
- Read: `crates/dvd-player/src/script/script_step.rs`, `crates/dvd-packer-gui/src/automation_script.rs` (script formats)

## Implementation Steps
1. `brew install dvdauthor` (a tool used here only; it is GPL and is never shipped). Pillow draws the menu text and highlights.
2. First prove the risky part: a one-menu, one-title disc with plain colours. `dvd-packer-cli inspect` shows the
   buttons with non-empty rectangles and real commands, `pack` succeeds, and Play starts the title in the player.
   - Encode with `-muxdelay 0 -muxpreload 0`: the packer refuses the disc otherwise (known from the Linux test disc).
   - Give `spumux` highlight and select pictures of at most four colours: the Linux test disc had empty buttons
     and could not reach its title because this step was missing.
3. Make the real menu and the title from the film, and make the final disc.
4. Take the pictures with the apps' own scripts (`--script`): player `capture` of the menu with a button selected, and
   of the title with the controls showing; packer `screenshot` of the Summary and Video tabs, and of a pack running.
   - Set `IDVD_GUI_SETTINGS` and `IDVD_PLAYER_SETTINGS` to temporary files: the apps save their settings on exit and
     would overwrite the user's.
   - Put the disc and output in a neutral folder such as `/private/tmp/interdvd-demo`, so no personal path is shown.
5. Save as WebP: at most 1600 px wide and 200 KB each.

## Success Criteria
- [x] One command makes the disc; two runs give a disc that inspects the same
- [x] In the player, each of the four menu buttons does what its label says
- [x] Five screenshots, checked by eye: sharp, no personal path, no third-party material but Big Buck Bunny
- [x] The user's packer and player settings are unchanged

## Risk Assessment
- dvdauthor may make a disc the packer refuses. Signal: step 2 does not work after two hours. Response: stop and
  ask the user; the fallback is packer pictures plus the player on a plain video.
- A fault found in the packer or player is reported to the user, not fixed inside this plan.
