# Reference sources and comparison boundary

**Status:** Project research boundary, 2026-11-28

This Altium Designer clone currently derives reference behavior from publicly accessible Altium documentation, independently licensed/open sources, and project-owned test artifacts. Record the URL or local source, access date, and whether each statement is documented, inferred, or verified in our own application. A public description supports a provisional workflow target; it does not prove exact interaction timing, appearance, or parity.

The project has no approved live-Altium comparison procedure. The [Altium Master Services Agreement dated October 2, 2025](https://www.altium.com/eula/pdfs/altium_master_services_agreement_en.pdf), sections 2.5.6 and 2.5.8, raises restrictions on reverse engineering and using Altium products or their output to develop a competing product. The terms applicable to any particular license depend on its ordering document, date, and jurisdiction. This note flags a risk; it is not a conclusion about enforceability or the lawful scope of interoperability work.

Before anyone uses an Altium installation, generated output, or automated probe as a development reference, obtain project-specific legal review of the applicable agreement and proposed activity, or Altium's written permission. Until then, keep the implementation and verification based on public documentation and independently sourced or project-created data. A publicly posted Altium project file is not automatically cleared for this project's use; record its provenance and permission before adding it as a fixture.

The checked-in power and I/O native fixture and generated fabrication outputs are project-owned, not Altium-generated. Manufacturer datasheets support part identification and pin maps; the exact PCB geometry is a software test fixture. Internal desktop walkthroughs can establish whether our own documented workflow works, but cannot establish experiential parity with Altium. The [workflow matrix](workflow-matrix.md) keeps those evidence types separate.
