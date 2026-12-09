---
title: "Landing page on GitHub Pages"
description: "One-page English site for InterDVD with real screenshots of a Big Buck Bunny demo disc and downloads of the latest release"
status: completed
priority: P2
effort: "~2d"
tags: [website, github-pages, demo-disc]
blockedBy: []
blocks: []
created: 2026-12-08
---

# Landing page on GitHub Pages

## Contract

- **Outcome:** `https://casperpas.github.io/interactive_dvd/` shows in a few seconds what InterDVD does, and gives
  the visitor the right download for their system.
- **Constraints:**
  - Plain HTML, CSS and a little JavaScript in `site/`. No framework, no compile step, no package manager.
  - No requests to third parties except GitHub's API for the latest release. No analytics, cookies or web fonts.
  - Works with JavaScript off: every download link is a real link.
  - Only pictures we made or Big Buck Bunny (CC BY 3.0, credited on the page). No frames of commercial discs, and no
    DVD logo (a trademark).
  - Claims match `README.md`: no decryption; not notarised or code-signed; untested systems are named.
- **Non-goals:** Vietnamese version, custom domain, blog, docs site (the user guide stays on GitHub), video
  or animation of the app, changes to the app itself.

## User decisions (2026-12-08)

1. GitHub Pages. The repository is now public, so Pages is free and release files download without an account.
2. English only.
3. Screenshots come from our own demo disc. Changed 2026-12-09: its film is Big Buck Bunny, not drawn scenes. Its root button is "Audio", not "Languages"
   (the film has no dialogue).
4. The hero is a working disc menu.
5. The main button on a Mac gives the arm64 `.dmg`; the universal one is linked beside it for Intel.
6. The page carries an "Early release" label and names what is untested.
7. Feedback goes to GitHub Issues.

## Design choices made in this plan

| Choice | Why |
|---|---|
| `site/` deployed by a Pages workflow, not `docs/` | `docs/` holds the project documents; Pages would publish them too |
| The hero is a working disc menu (arrow keys, Enter, mouse) whose buttons lead to the page's sections | Shows the product's one idea, menus that still work, before any text is read |
| Links name v0.2.0 in the HTML; JavaScript replaces them with the latest release | File names hold the version, so `releases/latest/download/` links would break at each release |
| Colours from `docs/design-guidelines.md`, system fonts | Same look as the app; nothing to download or license |

## Phases

| # | Phase | Status | Effort | Depends on |
|---|-------|--------|--------|---|
| 1 | [Demo disc and screenshots](./phase-01-demo-disc-and-screenshots.md) | Completed | 1d | - |
| 2 | [Landing page](./phase-02-landing-page.md) | Completed | 0.75d | 1 (pictures only) |
| 3 | [Publish](./phase-03-publish.md) | Completed | 0.25d | 2 |

## Acceptance criteria

- [x] The public address answers 200 over HTTPS, and a push to `main` that changes `site/` updates it (run 48249451501 deployed on the push that added `site/`; the page HTML equals `site/index.html`)
- [x] All five downloads (`.msi`, `.zip`, arm64 and universal `.dmg`, `.AppImage`) download while signed out (HEAD with redirects followed: 200 for each of the five v0.2.0 files)
- [x] The visitor's system is offered first on Windows, macOS and Linux; with JavaScript off, all links still work (Chrome with each system's user agent; JavaScript off; API blocked, failing or incomplete)
- [x] The hero menu works with keyboard, mouse and touch (Chrome: arrows, Home/End, Enter, click, emulated touch; arrows scroll the page when the menu has no focus)
- [x] Readable at 360, 768 and 1440 px with no sideways scrolling; Lighthouse at least 95 for accessibility and 90 for performance on mobile (no overflow at all three widths; Lighthouse 12.8.2 mobile: performance 95, accessibility 100)
- [x] Every picture is our own or credited Big Buck Bunny material, and no screenshot shows a personal path or name (viewed by eye; code review checked picture metadata; paths shown are /private/tmp and /Applications only)

Criteria 3 to 6 were checked on a local copy; all 11 files of the live site compare equal to it. Not checked: Safari,
Firefox and real phones (phones only emulated in Chrome).

## Validation Log

### Session 1 (2026-12-09)

Four questions; all recommended options chosen (decisions 4 to 7 above). Phase 2 updated.

### Verification Results
- Tier: Standard. Claims checked: 12. Verified: 11 | Failed: 1 (fixed) | Unverified: 0
- Verified: repository public; the five release files download signed out; both apps' script steps; Pages action
  versions; dvdauthor available for this Mac; Pillow and `cwebp` installed; Issues on; design tokens; icons; the
  demo disc's `.mkv` and `VIDEO_TS` are git-ignored; Pages not yet on.
- Failed: a temporary `HOME` for screenshots. The apps have `IDVD_GUI_SETTINGS` and `IDVD_PLAYER_SETTINGS`; phase 1 now uses them.

### Whole-Plan Consistency Sweep
- Files reread: plan.md and the three phase files. Decision deltas checked: 5. Unresolved contradictions: 0

<!-- slug: landing-page -->
