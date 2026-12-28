# Copperfold website

The [Pages workflow](../.github/workflows/pages.yml) builds a static website from this repository. Pull requests exercise the build and browser checks. Only main in the upstream repository can deploy. A push to main publishes the site when its download buttons point to the latest published release. During release preparation, the workflow builds and tests the candidate and leaves the current site online. After publishing the release, run `gh workflow run pages.yml --ref main` and verify the live downloads. No release tag or Discord announcement is created.

## Preview locally

Use Python 3.11 or newer, the repository Rust toolchain and Chrome or Chromium. Run these commands from the repository root on Linux or macOS.

```sh
python3 -m venv target/site-venv
target/site-venv/bin/pip install -r scripts/site/requirements.txt
target/site-venv/bin/python scripts/build_site.py
python3 scripts/verify_site.py
python3 scripts/verify_parity.py
python3 scripts/verify_array_wizard.py
mkdir -p target/site-preview
ln -sfn ../pages target/site-preview/copperfold
python3 -m http.server 8741 --bind 127.0.0.1 --directory target/site-preview
```

Open [the local website](http://127.0.0.1:8741/copperfold/). Rebuild after editing. Stop the server with Ctrl+C. The builder replaces `target/pages/` on each run. Keep source files outside that directory. The server needs only the generated public files. Avoid serving the repository root.

## Update content

| Destination | Source and checks |
| --- | --- |
| Home | [Template](../scripts/site/home.html), [styles](../scripts/site/site.css), [brand palette](images/README.md) and [desktop screenshots](images/desktop/README.md). |
| Downloads and releases | The [README](../README.md) developer preview link identifies the target preview. For [0.16.0](releases/0.16.0.md), verify the board revision link on Home, all three generated archive URLs and the [qualification](verification/016-m14.md) link on Progress locally. Generated links do not establish hosted availability. Stage it with the matching notes for release CI. Deployment waits until GitHub lists that version as latest. Check the file names against GitHub assets. Only numbered [notes](releases/) at or below that version are listed. The guides, roadmap and atlas distinguish this version from the Cargo workspace version. Keep historical milestones in the roadmap table and use minimum versions for features that require a newer build. Link to the current atlas from parts guides. The site check compares the archive names, release links, roadmap and guide labels. |
| Guides | The [builder](../scripts/build_site.py) renders README sections, [Logic Light](verification/logic-light/README.md), [MCP](specs/mcp.md), [transition guide](for-altium-users.md) and [roadmap](plans/road-to-1.0.md). Keep the one Altium documentation home link in the transition guide. Dated deep links remain in engineering records. |
| [Component atlas](https://jcalcote.github.io/copperfold/atlas/) | The [native geometry example](../crates/eda-engine/examples/catalog_geometry.rs) feeds the [same renderer](../scripts/generic_catalog.py) as the offline package. Change library geometry in Rust. The [wizard check](../scripts/verify_array_wizard.py) compares the interactive preview with native output. Use `atlas/#wizard` for a direct link. |
| [Progress](https://jcalcote.github.io/copperfold/progress/) | Maintain the [parity inventory and snapshots](parity/README.md). Source links use the build commit. |

Atlas, guide and progress pages follow development. Visitors can use the offline atlas bundled with a particular release for an exact match. Keep private fixtures and local test outputs out of the published tree. The renderer accepts trusted repository Markdown. Review changes to embedded HTML, scripts and links like other code.

## Local verification

On 2026-12-18, Linux Chrome rendered all 20 pages at 1360 and 390 pixels without page-level horizontal overflow. Verified the local project subpath, screenshot controls, atlas filter, direct wizard link, geometry checks, dashboard controls, issue drafts, navigation and single external Altium reference. Compared the three 0.5.0 archive names with GitHub release metadata. Remote deployment and other browser engines remain unverified.

## Search visibility

Use Copperfold EDA in public page titles. The executable and repository remain `copperfold`. Set a unique description for each new guide in `scripts/build_site.py`. Release pages derive their metadata from the release number. The homepage describes the downloadable application using the README preview version.

The build writes one canonical URL per page to `sitemap.xml`, including the atlas and progress dashboard. When changing domains, update the site root in the builder and the verifier together. After deployment, inspect the public homepage in Google Search Console and submit `https://jcalcote.github.io/copperfold/sitemap.xml` to the verified property. Check indexing separately from ranking. A successful site build establishes neither.
