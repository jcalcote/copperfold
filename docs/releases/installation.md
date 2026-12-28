# Copperfold installation and release operations

See the [user guide](../for-altium-users.md#install-update-and-recover) and [U1–U7](../specs/014-m13a.md). This runbook describes per-user installations and the offline release-owner procedure. Keep private designs and credentials outside the test profile.

## Platform paths and recovery

| Native archive | First run and menu | Stable executable for CLI and MCP |
|---|---|---|
| x86_64-unknown-linux-gnu.tar.gz | Extract with permissions intact. Open `copperfold`. Registration uses `$XDG_DATA_HOME/applications/Copperfold.desktop` and the hicolor icon theme. The default data home is `~/.local/share`. | `$XDG_DATA_HOME/copperfold/installation/copperfold` |
| x86_64-pc-windows-msvc.zip | Extract all and open `copperfold.exe`. Registration creates a Copperfold shortcut in the user's known Programs folder. | `%LOCALAPPDATA%\Copperfold\Copperfold\data\installation\copperfold.exe` |
| aarch64-apple-darwin.tar.gz | Drag just `Copperfold.app` into `~/Applications` and open it. Registration adds `Copperfold Managed.app` alongside it. | `~/Applications/Copperfold Managed.app/Contents/MacOS/copperfold` |

Use **Help → Install Copperfold…** from the extracted release. Alternatively **Update now** prepares a retained copy of this release before upgrading it. A changed or incomplete portable package needs fresh extraction into another folder. Existing shortcuts, edited examples and project files stay where they were. Start the managed copy for future upgrades. Keep the installation directory writable by its owner only. Leave OS application trust checks and quarantine intact. Stop and request an approved distribution if system policy prevents launch.

Use **Help → Installation & Recovery…** to inspect the stable path and retained executables. **Roll back…** returns to an earlier copy after review and restart. **Restore…** returns to the retained newer one. **Remove…** requires separate confirmation. All processes using the installation must finish first. Unknown files or changed contents prevent normal cleanup. Older versions may require older file formats. Back up the entire project before trying one.

The stable program reads `current.json` in the installation directory next to it. On macOS this directory is `~/Library/Application Support/org.Copperfold.Copperfold/installation`. The current and previous IDs name `version-<id>` directories. For direct recovery open `copperfold`, `copperfold.exe` or `Copperfold.app` there. Use the last healthy current ID after a failed or interrupted launch. Avoid any pending candidate or staging directory. If the current record or stable program is damaged, use a separately extracted portable archive. Preserve the damaged tree for inspection. No recovery action restores or reverts project files.

**Manual uninstall.** Quit all clients. Compare the shortcut destination with the stable path and remove only the matching desktop entry or shortcut, or the managed application on macOS. Remove only Copperfold icons you registered yourself. Inspect each version, including older retained copies and abandoned stages. Move edited examples, recovery files and other user material to a safe location before removing the verified program files. Keep a backup until the projects reopen. Leave user preferences in place. To reset them separately, quit Copperfold and move just `preferences.json` to a backup outside the profile. Look in `$XDG_CONFIG_HOME/copperfold` (default `~/.config/copperfold`), `%APPDATA%\Copperfold\Copperfold\config` or `~/Library/Application Support/org.Copperfold.Copperfold`. Do not delete settings directories, credential stores, project history or backups.

## 0.16.0 release checklist

The [qualification record](../verification/016-m14.md) covers an unpublished local candidate. The [notes](0.16.0.md), README and [website](../website.md) stage the target version. Keep the [earlier preview](0.15.0.md) available. The [Linux rehearsal](../verification/015-m12.md) used test packages. A rehearsal does not establish public update delivery.

- [ ] Reconcile the workspace version, lockfile, release notes, download names, progress page, guide and prior release links. Verify the [Pages gate](../../.github/workflows/pages.yml) holds deployment while the advertised tag differs from the latest stable release.
- [ ] After authorization to push, require green [CI](../../.github/workflows/ci.yml) and Pages checks on the exact main commit before tagging. Retain all three native archive and checksum pairs from that run. Compare BUILD.txt, executable digest, embedded public key, notices, offline documents, sample projects and solver on every target. Exclude private material and rehearsal builds.
- [ ] Rehearse installation and recovery on clean native profiles. Record blocked OS launches and outstanding tests separately. The update manifest provides no Windows or Apple trust approval.
- [ ] The owner signs final archive manifests offline using the procedure below. Never sign a local candidate. Check all three sets of four files before any authorized tag and publication.
- [ ] After authorized publication, verify each download, digest and signature, run Pages and check live links. Verify manual installation from 0.13.0. Check public upgrade from 0.15.0, **Done** on 0.16.0, rollback and restore. Confirm the original project and the separately edited copy survive.
- [ ] Announce the verified release in Copperfold **#announcements** as part of publication unless the owner opts out. Run the [Discord workflow](../../.github/workflows/announce.yml) on main with the published tag, highlights and upgrade instructions. Preview first, then send once. Record the returned Discord message ID and check the channel before retrying an uncertain delivery. Preparing a candidate alone does not authorize publication or an announcement.

## Provision and sign

Use OpenSSL 3 and a dedicated owner-controlled Ed25519 key. Generate and protect the private key on an offline signing system outside the checkout. Use encrypted storage and a protected backup. Never put private bytes or passphrases in commands, build settings, logs or CI. Only the exported PEM public key goes to the build maintainer. Confirm its fingerprint with the owner independently. The following command writes only the raw public key in hexadecimal.

```sh
python3 scripts/sign_update.py provision /outside/release-public.pem
```

Review and commit `apps/copperfold/update-key.hex` before the first update-capable release. An empty key disables verified installation of downloaded updates. Plan any trust replacement as a separately reviewed release and provide manual migration for older installations. GitHub access, SHA256 sidecars and OS code signing cannot replace this key.

1. Build and test the release commit on each native platform with the pinned toolchain, the native solver and normal release profile. Follow CI, including `python scripts/verify_preview.py --solver target/solver` and `python scripts/package_preview.py --smoke`. Confirm OS launch policy on a clean native machine. CI retains the tested archive and checksum. Never send signing credentials to CI.
2. On the signing system obtain the exact verified artifacts and the matching public trust file. Independently compare the release commit, version, target and executable digest in BUILD.txt against the approved builds. Check the archive digests from the tested CI run. Reject any rebuilt, altered, mismatched, candidate or fixture artifact. Preserve the original archives byte for byte.
3. For each final stable archive run the following owner-only command. The last two arguments are key file locations outside this tree. OpenSSL prompts locally when a passphrase is needed.

```sh
python3 scripts/sign_update.py sign /outside/copperfold-0.16.0-x86_64-unknown-linux-gnu.tar.gz /outside/private.pem /outside/release-public.pem
```

The script checks the sidecar, target, version and trust, signs the exact UTF-8 manifest bytes, then verifies the signature. Retain `ARCHIVE`, `ARCHIVE.sha256`, `ARCHIVE.json` and the 64-byte `ARCHIVE.json.sig` for each platform. The manifest binds project, version, target, filename, length and archive SHA256. Publication requires separate authorization. A stable GitHub release uses the exact `vMAJOR.MINOR.PATCH` tag with one copy of each asset. Never replace a signed manifest under the same version. Issue a newer version for corrections.

## Disposable rehearsal

Use a fresh VM account on Windows and macOS. On Linux a fresh isolated profile works under the [desktop acceptance setup](../verification/linux-desktop.md). Build from the checkout with Python 3.11+, OpenSSL 3, the pinned Rust toolchain, native solver and Linux strip if applicable. Choose an unused path with several GiB outside the checkout and keep it fixed during the run. The default synthetic pair is 0.15.0 and 0.16.0. The optional third version exercises subsequent upgrades.

```sh
feed=/var/tmp/copperfold-rehearsal
python3 scripts/update_fixture.py "$feed" --solver target/solver --versions 0.15.0 0.16.0 0.17.0
```

This builds distinct debug executables under `target/update-fixture`, embeds the feed path and throwaway public key, creates real complete archives and signs them with a temporary private key outside the repository. The key is discarded at the end. The two public keys and signing procedures stay separate. Normal packaging refuses a fixture binary. Production has no local feed, URL, key or failure switches. Do not reuse a profile with a different feed. For each Linux backend run the following in a fresh subshell with its own home, changing the backend label as needed.

```sh
export HOME="$feed/X11 Profile Ω"
export XDG_CONFIG_HOME="$HOME/config" XDG_DATA_HOME="$HOME/data"
export XDG_STATE_HOME="$HOME/state" XDG_CACHE_HOME="$HOME/cache"
mkdir -p "$HOME"
cp -R "$feed/Portable Ω 0.15.0/Power IO" "$HOME/"
"$feed/Portable Ω 0.15.0/copperfold" "$HOME/Power IO/power_io.cfproj"
```

1. At 900 × 600 or larger inspect the signed versions, platform, size, scrollable literal notes, path and retention notice. Cancel. Change a preference, choose **Help → Check for Updates…**, then **Update now**. Cancel in the progress strip. Repeat while making a project edit. Try cancelling restart and cancelling save review independently. No cancellation changes the stable version. Repeat with Save All and confirm the project, tabs, settings and edited design reopen.
2. Check the native icon and desktop route, including a Unicode installation path with spaces. Use the stable executable from a different working directory for `cli "Power IO/power_io.cfproj" drc` with a suitable relative path. Check JSON and status. Check nonzero exit on an invalid operation. From outside the checkout run `python /path/to/scripts/smoke_mcp.py --executable "/stable/path/to/copperfold"`. Expect clean JSON-RPC, unchanged check timestamp and no update dialog. Leave another packaged CLI owner or MCP client active and confirm restart is blocked. End it normally and retry.
3. Choose **Done** and confirm both installed versions remain available. Edit and save again, then roll back and verify the saved project on disk. Restore, or check manually to return to the same verified release. Put an extra file in the previous directory and confirm removal refuses. Repeat with a changed example, then on a pristine pair explicitly remove the previous version. Check all original portable bytes and settings. Use `python3 scripts/update_fixture.py "$feed" --latest 0.17.0` for a subsequent update. Open portable v1 with v2 available while v3 is active. The newer managed installation must survive untouched.
4. In separate runs rename `latest.json` temporarily, truncate a copied package, corrupt a signature or duplicate a metadata entry. Verify offline startup, manual Retry, no switch and direct recovery. Check a read-only destination. Run `cargo test --locked -p copperfold update::` for malformed paths, links, replay, exact identities, intervals and interlocks. Use fresh disposable homes for independent cases.
5. Create empty files at the test feed root for fault injection. `fail-start` rejects the candidate launch. `hold-start` pauses the candidate before its first GUI frame. `hold-commit` pauses the retiring process after acknowledgement. `hold-after-commit` pauses that process after publishing the new current record. Remove the flag to resume. Each hold lasts at most 60 seconds, exceeding the 45-second helper deadline. Interrupt only the selected disposable retiring process during a hold. Check a competing launch, the current record, a late acknowledgement and the next GUI. Before commit the previous version must still start. After commit the new one must start. Separately make the test project unavailable after exit. Application startup should succeed with a reopen diagnostic.

This rehearsal exercises application behavior with local signed assets. It does not certify hosted GitHub delivery, platform notarization, Authenticode or native behavior on another OS.
