---
phase: 3
title: "Publish"
status: completed
priority: P1
effort: "0.25d"
dependencies: [2]
---

# Phase 3: Publish

## Overview
Turn Pages on, deploy from `main`, and point the repository at the site.

## Related Code Files
- Create: `.github/workflows/pages.yml`
- Modify: `README.md` (link to the site), `docs/deployment-guide.md` (how the site is published)

## Implementation Steps
1. Show the user the page locally and get their approval: the next steps make it public.
2. `pages.yml`: on a push to `main` that changes `site/**` or the workflow, and by hand. Steps: checkout,
   `actions/configure-pages`, `actions/upload-pages-artifact` with `path: site`, `actions/deploy-pages`. Permissions:
   `contents: read`, `pages: write`, `id-token: write`; environment `github-pages`.
   Current major versions (2026-12-08): checkout v7, configure-pages v6, upload-pages-artifact v5, deploy-pages v5. It is separate from `release.yml`.
3. Turn Pages on with the workflow as its source:
   `gh api -X POST repos/CasperPas/interactive_dvd/pages -f build_type=workflow`.
4. Push to `main`, wait for the run, and test the public address signed out, on a phone too.
5. Set the repository's website and description: `gh repo edit --homepage ... --description ...`.

## Success Criteria
- [x] Every acceptance criterion in `plan.md` ticked with evidence
- [x] A text change in `site/` reaches the public page through a push alone (shown by the first deploy)
- [x] A push that changes no file in `site/` does not deploy

## Risk Assessment
A bad page goes live. Response: revert the commit and push, or turn Pages off
(`gh api -X DELETE repos/CasperPas/interactive_dvd/pages`).
