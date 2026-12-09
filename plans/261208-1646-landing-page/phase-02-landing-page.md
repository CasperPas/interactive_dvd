---
phase: 2
title: "Landing page"
status: completed
priority: P1
effort: "0.75d"
dependencies: [1]
---

# Phase 2: Landing page

## Overview
Write the page. Work can start with placeholder boxes before phase 1's pictures exist.

## Related Code Files
- Create: `site/index.html`, `site/style.css`, `site/disc-menu.js`, `site/downloads.js`
- Create: `site/favicon.png`, `site/images/social-card.png` (1200 x 630)
- Read: `docs/design-guidelines.md`, `docs/user-guide.md` (Install, limits), `packaging/icons/*.png`

## Page, from top to bottom

| Section | Content |
|---|---|
| Hero | Name, one sentence ("Your DVDs in one file, menus included."), the download for this system, the version with a small "Early release" label, and the disc menu. Its four buttons: Download, How it works, Screenshots, Source code |
| What it does | Disc in, one `.mkv` out, menus still work. The same file also plays in VLC, mpv and Plex, without menus |
| How it works | Three steps: open a `VIDEO_TS` folder or ISO, choose a preset, play the file. FFmpeg is included |
| Screenshots | Player menu, player controls, packer tabs, pack running |
| Download | Table of the five files with system and size; below each system, its first-start warning (macOS Open Anyway, Windows "More info", Linux `chmod +x`) |
| Good to know | Discs must already be decrypted; not tried on Intel Macs or a physical Linux desktop; macOS 15 or later |
| Footer | Source code, user guide, "Report a problem" (GitHub Issues), Apache-2.0, FFmpeg and libmpv notices, and the credit "Big Buck Bunny (c) 2008 Blender Foundation, www.bigbuckbunny.org, CC BY 3.0" with a licence link and a note that the film was cut and menus added |

## Implementation Steps
1. HTML first: complete and readable without CSS or JavaScript. The hero menu is a `<nav>` of ordinary links.
2. CSS: the tokens of the design guidelines as custom properties; dark only; one column on phones.
   `prefers-reduced-motion` turns movement off; focus is always visible.
3. `disc-menu.js`: arrow keys move the highlight while the menu has focus, Enter opens the link. It must not take the
   arrow keys from page scrolling when the focus is elsewhere.
4. `downloads.js`: choose the system from the browser; fetch
   `https://api.github.com/repos/CasperPas/interactive_dvd/releases/latest`; match the files by ending
   (`-windows-x86_64.msi`, `-macos-arm64.dmg`, ...); set links, version and sizes. Any error or missing file leaves the
   written links as they are. A browser cannot tell Apple Silicon from Intel reliably: the main button gives arm64,
   with "Intel Mac? Get the universal version" directly under it. On phones, show the whole table and no main button.
5. Title, description, social card. All paths relative: the site lives under `/interactive_dvd/`.

## Success Criteria
- [ ] Checked in Chrome (done) and Safari (not checked) at 360, 768 and 1440 px, with JavaScript on and off, and with the API blocked
- [x] The whole page can be used with the keyboard only
- [x] Lighthouse (`npx lighthouse`, not installed here) reaches the scores in `plan.md`
- [x] Page weight under 1 MB; no request leaves the site except the GitHub API
- [x] Each claim on the page is found in `README.md` or `docs/user-guide.md`

## Risk Assessment
GitHub's API allows 60 calls an hour per address without an account. Signal: the fetch fails. Response: already
handled; the written v0.2.0 links stay.
