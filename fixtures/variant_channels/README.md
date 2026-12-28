# Repeated assembly control

These synthetic KiCad source files belong to Copperfold. They exercise import, physical identity and assembly outputs. The geometry and manufacturer choices have no production purpose.

Run `cargo run --locked -p eda-engine --example variant_channels -- NEW_DIRECTORY` from the repository root. The example creates a native `Dual.cfproj`, adds a component class and descriptive Finish parameter, and records two reviewed LED choices with separate supplier codes. The source contains one load U1 and a common two-part sheet instantiated at Left and Right. D1 and D2 share VCC, R1 and R2 share GND, and each R/D pair has a separate local signal. All five devices are fitted before any edits.

Use disposable copies. In **Project → Variants**, create Lite and omit D2. Clone Lite and refit D2. The unchanged LED demand has LED-Red and LED-Amber choices. Editing Comment creates a different demand requiring a fresh ActiveBOM review. For the shared-option exercise choose the Channel document to include all four repeated devices or the Right sheet symbol to include only D2 and R2. See [M5](../../docs/specs/016-m05.md).
