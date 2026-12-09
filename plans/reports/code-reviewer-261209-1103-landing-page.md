# Code review: InterDVD landing page (site/, tools/demo-disc/)

Date: 2026-12-09. Scope: all untracked files under `site/` and `tools/demo-disc/`. Read-only review.

## How it was checked

- Read all files, plan.md, phase 1 and phase 2, README.md, docs/user-guide.md, docs/design-guidelines.md.
- Served the site at `http://127.0.0.1:8765/interactive_dvd/` from a scratch folder (symlink), drove headless
  Chrome 158 through CDP. Tested 11 mocked API replies (fail, not JSON, `null`, missing asset, lookalike host,
  other repo, `..` path, HTML in `tag_name`, null asset, full new release) plus Mac, Windows, iPhone and
  unknown user agents, JS off, keyboard. Server and browser stopped afterwards.
- `scrollWidth == clientWidth` at 360, 768, 1440 px (no sideways scroll).
- Requests seen: only `127.0.0.1` (own files) and `api.github.com`. Loaded weight about 370 KB.
- Live API: asset names, sizes (decimal MB) and URL casing match the HTML exactly.
- Film SHA-256 pin verified by streaming the archive: `e320fef3...b362` matches.
- Script commands in both `.txt` files exist in the packer/player script parsers.
- Images: no EXIF/XMP with paths or names; screenshots show only `/private/tmp/interdvd-demo/...` and
  `/Applications/...` paths. Contrast ratios computed for every text/background pair.
- Cargo workspace lists members explicitly; release.yml does not glob `site/` or `tools/demo-disc/`; `.gitignore`
  does not hide any reviewed file.

## Findings

### Critical

None.

### Important

1. **Intel link never follows the latest release** - `site/index.html:45`, `site/downloads.js:65-84,107-118`.
   `#intel-link` has no `data-file`, and neither `applyRelease` nor `syncHero` touches it. Verified: with a
   mocked v0.3.0 reply, Mac visitors get the v0.3.0 arm64 `.dmg` on the main button but "Intel Mac? Get the
   universal version" still points at `InterDVD-0.2.0-macos-universal.dmg`. Breaks the module's own invariant
   ("the version and the links never disagree") at the first new release.
   Fix: in `syncHero`, `var uni = fileLink('macos-universal'); var il = byId('intel-link'); if (uni && il) il.href = uni.href;`

2. **Page over-states the Windows testing** - `site/index.html:204`. "The Windows files were made and run on
   Windows 11" - README Status says the `.msi` "was extracted, not installed", and "a clean Windows machine"
   is untested. Plan constraint: claims match README and untested systems are named.
   Fix: "The Windows .zip was made and run on Windows 11 (the .msi was unpacked, not installed)" and add "a
   clean Windows machine" to the "Not tried" line.

3. **No-JS highlight rule also fires with JS on (double highlight)** - `site/style.css:262-266`.
   `:not(.js) .disc-items a:hover` matches because `body`, `nav`, `ul`, `li` all lack `.js` (verified:
   `matches()` returns true with `html.js`). Result: hovered/focused item gets its own fill and border on top of
   the moving bar (doubled alpha), and with keyboard focus on one item and the mouse over another, two items
   look selected - the opposite of a DVD menu's single highlight.
   Fix: `html:not(.js) .disc-items a:hover, html:not(.js) .disc-items a:focus-visible { ... }`.

### Minor

4. **Download URL check bypassable with `..`** - `site/downloads.js:96-97`. A prefix test on the raw string
   accepts `https://github.com/CasperPas/interactive_dvd/releases/download/../../../../attacker/repo/raw/evil.msi`;
   the browser normalises it to `https://github.com/attacker/repo/raw/evil.msi` (verified in Chrome, link
   rewritten). Lookalike hosts and other repos are correctly rejected. Practical risk is low (value comes from
   GitHub's API over HTTPS for this repo), but the check does not do what it claims.
   Fix: `var u = new URL(candidate.browser_download_url); return u.href.indexOf(DOWNLOAD_PREFIX) === 0;`
   (resolved `href` removes `..` and `%2e%2e`); optionally also require `'/' + release.tag_name + '/'` right
   after the prefix.

5. **Stale hero button for unknown systems** - `site/downloads.js:72-83`, `site/index.html:42`. For a user
   agent matching no system (e.g. FreeBSD) the button keeps "Download v0.2.0" after the page updated every
   version label to v0.3.0 (verified). Fix: add an `else` branch setting `button.textContent = 'Download ' +
   version` (pass the tag), or write the HTML as "Download" without a version.

6. **Phone shows a main button, criterion says none** - `site/downloads.js:78-81`. Phase 2: "On phones, show
   the whole table and no main button." Code keeps the primary button, relabelled "See the downloads" (an
   in-page link). Reasonable, but a deviation from the written decision; either hide it
   (`button.hidden = true`) or have the user accept the change and update phase 2.

7. **Alt+Left (browser Back) and Cmd/Ctrl+arrows are swallowed in the menu** - `site/disc-menu.js:65-88`.
   Verified: Alt+ArrowLeft with focus in the menu is `preventDefault`ed and moves the highlight.
   Fix: `if (event.altKey || event.ctrlKey || event.metaKey) return;` at the top of the handler.

8. **Throws when `matchMedia` is missing** - `site/disc-menu.js:13`. Called before any feature check; on an engine
   without it the script dies with a TypeError (page stays usable because the `.js` class is not yet added, but
   the brief asked for no errors). Fix: `var reduceMotion = window.matchMedia ?
   window.matchMedia('(prefers-reduced-motion: reduce)') : { matches: true };`

9. **Keyboard hint shown with JS off** - `site/index.html:57`. "use the arrow keys and Enter" is false without
   JS (arrows scroll the page). Fix: `.disc-hint` hidden unless `.js`, or let the script append the key part.

10. **Primary button hover contrast 4.0:1** - `site/style.css:155-158`. White on `#3a7de6` at 17 px/600 is below
    AA 4.5:1 (resting `#2f6fd0` is 4.88:1, fine). `#3a7de6` is also not a design token. Fix: keep
    `var(--accent-pressed)` and show hover with a lighter border/outline, or darken.

11. **libmpv notice links the Unix note only** - `site/index.html:225`. Windows ships a different libmpv
    (`packaging/windows/LIBMPV-SOURCE.txt`). Fix: link both, or link `packaging/` / the user guide Licences
    section.

12. **"the links above still work"** - `site/index.html:147`. The links are below the sentence. Say "these links".

13. **`--out` makes the script delete `work/` and `disc/` in any folder** - `tools/demo-disc/make-demo-disc.py:427-430`.
    `--out .` from the repo root removes the repo's own (git-ignored) `work/`; `--out ~` removes `~/work`,
    `~/disc` without asking. Fix: use script-specific names (`demo-work`, `demo-disc`) or refuse an existing
    non-empty `--out` that lacks a marker file written by this script.

14. **Interrupted extraction is cached as good** - `make-demo-disc.py:173-175,185-186`. If `zf.extract` is cut off,
    the partial `.mp4` exists and is used forever. Fix: extract to `FILM_MEMBER + '.part'`, then rename. Also
    `archive.read_bytes()` holds 275 MB in memory; hash while downloading or in chunks.

15. **Wrong argparse description** - `make-demo-disc.py:419`. `__doc__.split("\n")[1]` is
    "landing-page pictures from it." (verified). Use `[0]`.

16. **Non-ASCII `--stamp-name` gives a traceback** - `make-demo-disc.py:402`. Use `parser.error` on
    `UnicodeEncodeError`.

17. **Docstring over-promises / not reproducible** - `make-demo-disc.py:2-3,41-45`. "take the landing-page
    pictures" - the script does not; the picture steps are manual and use an undefined `final/` folder and an
    inline PIL crop. Reword to "Steps to take the pictures" and name the folder. Nit: loop variable `x` at
    line 232 shadows the crop `x` from line 228 (harmless).

## Verdicts

- **(a) Acceptance criteria:** Phase 1 met (one command, pinned film, 4-button root menu with Audio, 60 s/4
  chapters, two audio tracks, settings env vars used, neutral paths, five WebP under 1600 px / 200 KB, outputs
  outside the repo). Phase 2 mostly met; gaps: findings 1, 2, 3, 6. Not verifiable here: Safari, Lighthouse
  scores, publish criteria (phase 3).
- **(b) downloads.js:** API data only via `textContent`/`href` (HTML in `tag_name` rendered as text, verified).
  Partial, failed, non-JSON, `null`, and wrong-host replies leave every v0.2.0 link intact (verified). Lookalike
  host and other repo rejected; `..` path not (finding 4). Mac: arm64 main button + universal link (but stale
  after a release, finding 1). Phones: whole list, but a button remains (finding 6). Concerns.
- **(c) disc-menu.js:** Arrows captured only with focus in the menu (verified: ArrowDown elsewhere not
  prevented). Mouse (hover), touch (pointerdown) and keyboard work; reduced motion stops the intro and CSS
  transitions. Issues: modifier keys (7), double highlight (3), `matchMedia` guard (8).
- **(d) No-JS / paths / privacy / a11y:** Works with JS off (all five real links, verified). All asset paths
  relative; only absolute URLs are canonical/OG (required). Only third-party request is api.github.com; no fonts,
  analytics or cookies. Landmarks (header, 2 nav with labels, main, footer), one h1, h2 per section with
  `aria-labelledby`, alt text accurate to the pictures, focus visible, contrast AA except button hover (10),
  hint text with JS off (9).
- **(e) Claims and credit:** All claims trace to README/user guide except the Windows testing line (2).
  Big Buck Bunny credit present and correct (Blender Foundation, 2008, bigbuckbunny.org, CC BY 3.0 link,
  changes noted); credit also burnt into the menu picture.
- **(f) make-demo-disc.py:** SHA-256 pin correct (verified). Subprocess calls use argument lists, no shell.
  Nothing written to the repo by default; `--out` deletion risk (13). Small robustness/style items (14-17).
  No plan/phase numbers in code or comments.
- **(g) Secrets/personal data:** None found in text, image metadata or visible pixels (paths are
  `/private/tmp/interdvd-demo` and `/Applications`; disc name "BIG BUCK BUNNY").

## Unresolved questions

- Finding 6: does the user accept a "See the downloads" button on phones, or hide it as phase 2 says?
- Lighthouse and Safari checks are still open in phase 2; not run in this review.
