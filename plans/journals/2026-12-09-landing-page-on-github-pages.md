---
title: Landing page on GitHub Pages
date: 2026-12-09
summary: "One-page site with a Big Buck Bunny demo disc, published by a Pages workflow"
---

# Landing page on GitHub Pages

## What happened
- Built `site/` (plain HTML, CSS, two small scripts) and `tools/demo-disc/make-demo-disc.py`, which makes a demo DVD with dvdauthor for real screenshots of the apps. Published by `.github/workflows/pages.yml`, live at https://casperpas.github.io/interactive_dvd/. Commits 0dda969 to d2846f1.
- Demo pictures were rejected twice for looks. The first drawn landscapes became Big Buck Bunny (CC BY 3.0). The first Bunny menu (blurred frame, crude boxes, jagged highlight) was redone: a composed frame with the bunny, labels drawn into the menu video, and a translucent highlight that does not redraw the text. The disc's provider ID is stamped into the IFO and BUP so the packer shows "BIG BUCK BUNNY", not "DVDAuthor 0.7.2".
- dvdauthor will not jump to a chapter from the VMG menu. The chapter buttons set a register, and the title's pre-command jumps to the program.
- Code review: 3 important findings (Intel link not updated by the API, Windows testing overstated against README, double highlight from a `:not(.js)` selector on the wrong element) and 14 minor ones. All fixed. Lighthouse mobile: performance 95, accessibility 100.

## Decision
- The root button "Languages" became "Audio": the film has no dialogue, so the second track is a test tone.
- On phones there is no main download button; the whole list shows, as the plan says.
- Release links name v0.2.0 in the HTML. JavaScript replaces them only when the whole API reply is valid.

## Next steps
- Check in Safari and on real phones.
- Packer screenshots: text is small, with a lot of empty dark space. Cropping was proposed; the user has not decided.
- README says the .mkv plays as "plain, menu-first video" in VLC, mpv and Plex; the user guide says "without menus, in disc order". README is unchanged until the user decides.

> Historical work record — not durable authority. Prefer docs/specs/ADRs for current decisions.
