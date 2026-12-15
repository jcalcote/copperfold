Source is the crates.io egui-winit 0.37.0 distribution (MIT OR Apache-2.0).
License files come from the corresponding egui 0.37.0 tag.

Copperfold changes only the keyboard event translation in src/lib.rs. Upstream
maps Digit0 and Numpad0 to the same logical and physical key. For keypad
digits, omit the misleading physical row key while preserving the logical
key, modifier state and text input. PCB 3D mode uses this distinction for
orientation shortcuts with Num Lock on. Revisit when egui exposes key location.
