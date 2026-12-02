# Gate 6 recovery, scale and portability

**2026-12-01.** Linux passed the fault-injection, mixed-object save and desktop checks. Windows x64 has a transfer-ready executable. Apple Silicon passed cross-target compilation checks through the Rust metadata stage. Native runtime results on both platforms are pending.

## Interrupted saves

Each test started a separate writer process on a copy of the routed Power IO project and changed both schematic and PCB. An injected process exit skipped Rust cleanup at each boundary. A new reader classified both working files by their hashes, decoded their native revisions and opened a separate reconstruction of the prior project.

| Exit point | Schematic working bytes | PCB working bytes | Prior schematic in history |
| --- | --- | --- | --- |
| Before replacement-file flush | Prior | Prior | No |
| After replacement-file flush | Prior | Prior | No |
| After publishing the history backup | Prior | Prior | Yes |
| Before replacing the working file | Prior | Prior | Yes |
| After replacing the schematic | Target | Prior | Yes |
| Before removing the completed intent | Target | Target | Yes |

The mixed set blocked normal opening. Removing the only matching schematic backup made recovery report the missing version. A completed intent allowed the next edit and single-document save to proceed. A separate twelve-revision test confirmed the names and contents of the ten retained Output Job versions. Run `cargo test --locked -p eda-format --lib`. [Crash test](../../../crates/eda-format/src/save_crash_tests.rs)

A Linux system-call trace of an ECO save on Btrfs recorded successful file flushes for the intent, backup and replacement, directory flushes after publication, and a flush of the intent directory after deletion. Process exit exercises the files left by the operating system. Sudden storage power loss and per-platform hardware cache behavior require separate evidence. A process exit can leave unpublished temporary files. The history picker for individual revisions remains future work.

## Desktop walkthrough

On a private software-rendered Linux X11 display at 150% scaling, the app showed the interrupted schematic and PCB states. Accepting the recovery dialog opened the separate prior project in a 1920 × 1200 pixel window. Its schematic and PCB files matched the source fixture hashes. The Projects splitter resized, a schematic drag committed, Ctrl+Z restored its position, and Ctrl+W in the focused designator field stayed in the text editor. In the PCB canvas Ctrl+W started routing. The test selected J1, observed a snapped yellow VIN12 preview, and cancelled it with Escape. File → Open Project opened the native file picker and cancellation returned to the editor. [Recovery dialog](interrupted-save.png) · [Scaled route preview](scaled-route.png)

## Measurement and platform coverage

| Target | Observed here | Remaining |
| --- | --- | --- |
| Linux x86-64 | Locked build, workspace tests, Clippy, visible and background session smoke, independent CAM regression, 50k/500k durable saves and the scaled desktop walkthrough | Physical power-loss testing |
| Windows x64 GNU | Locked release `eda.exe` linked on Fedora with MinGW-w64. PE headers identify x86-64. The static import table contains Windows system DLLs. The ZIP includes the executable, six native Power IO files and a double-click launcher. | Native launch, GPU/driver behavior, named-pipe attachment, desktop interactions and storage flush measurements on Windows |
| Apple Silicon | Workspace and all targets passed cross-target Clippy with warnings denied. The application build reached linking. Rust reported missing Xcode/macOS SDK discovery on this Linux host. | Linked macOS build, native socket and filesystem behavior, windowing and input on a Mac |

On the Windows laptop, extract the entire local `dist/copperfold-windows-x64.zip` into a writable folder and double-click **Open Power IO.cmd**. Choose the PCB tab to see the routed board. The launcher keeps the console open on failure so its diagnostic can be read. The package is intended for local testing.

To rebuild the Windows archive from Linux with the pinned Rust toolchain and a MinGW-w64 linker on PATH:

```sh
rustup target add x86_64-pc-windows-gnu
cargo build --locked --release -p copperfold --target x86_64-pc-windows-gnu
python3 scripts/package_windows.py target/x86_64-pc-windows-gnu/release/copperfold.exe dist/copperfold-windows-x64.zip
```

The local CI definition now includes native stdio save/reopen and visible-owner attach/DRC checks on all three runners. The visible-owner smoke verifies IPC and application liveness. The Linux walkthrough above exercises input and drawing. No hosted workflow was dispatched. [CI definition](../../../.github/workflows/ci.yml) · [Benchmark results](../../benchmarks/reference-machine.md#gate-6-mixed-object-save-all-2026-12-01) · [Rust macOS linking requirements](https://doc.rust-lang.org/rustc/platform-support/apple-darwin.html)
