# Ancient Empires fan project roadmap

Start with the public source inventory and establish a desktop reference for the original Ancient Empires II MIDlet. Use that baseline to verify the Rust launcher and the same Java ME runtime on Kindle. Kindle Oasis 3 on ARMHF is the first device candidate. [Requirements](requirements.md)

The original MIDlet runs on desktop through the Rust adapter, and the local package has passed its Store fixture. Device execution and the 1:1 comparison remain pending. [Upstream inventory](sources.md) · [Test evidence](parity.md)

| Milestone | Work to complete | Pass condition |
| --- | --- | --- |
| M0 · Upstream checkouts | Clone the organization’s public projects into the local upstream area. Record remotes, default branches, revisions, purpose, and known provenance gaps. | The checkout list matches the public organization inventory and each repository has its own shallow checkout with the original remote. `UP-01` |
| M1 · Desktop baseline | Identify the original MIDlet and its provenance. Choose a candidate Java ME runtime and run a general-purpose test MIDlet. If a verified original artifact is available, then exercise its real interface, gameplay and saves on desktop. | Record the artifact checksum, runtime version, dependencies, invocation, and results for launch, navigation, a turn, save and reopen. Record an acquisition or runtime blocker when baseline evidence is missing. `UP-02`, `RT-01`, `RT-02` |
| M2 · Oasis 3 runtime feasibility | Build or obtain the ARMHF runtime. Confirm required libraries or Java dependencies and display and input support. Exercise a general-purpose test MIDlet on the physical Kindle. | A real Oasis 3 starts the runtime through Launcher, displays usable output, translates input, persists test data and exits reliably. Record firmware, Launcher, runtime revision and ABI. `RT-03` |
| M3 · Original experience on Kindle | Connect the Rust adapter to the tested runtime. Add launch prerequisites, input mapping, app-local storage and actionable error reporting. Run the same original artifact and sequence used on desktop. | Match the desktop reference for visible navigation, key behavior, a complete turn and save and resume. Record grayscale, idle refresh, orientation, sleep and wake, repeated input, and any gaps that prevent ordinary play. `RT-04`–`RT-05`, `KI-01`–`KI-02` |
| M4 · Candidate package | Review the license and provenance inventory, document the user-supplied prerequisites, choose package contents, and build an ARMHF ZIP with the shared packager. Verify update and removal behavior, then repeat device checks using the staged candidate. | Record approved package contents, matching manifest and checksum, temporary Store fixture results, manual USB steps, device run evidence, and rollback results. `UP-03`, `KI-03` |
| M5 · Community release | Publish through the selected distribution channel after the candidate and release scope are reviewed. Provide a short install guide, runtime and artifact compatibility information, upstream attribution and applicable notices, and issue reporting instructions. | A fresh install follows the published instructions successfully. Public compatibility claims match the test record and distribution respects the verified component terms. `KI-04` |

## Evidence for compatibility decisions

- **Original edition.** An upstream repository title can describe a later remake or related effort. Use the artifact provenance and version record to select the MIDlet. Needs that depend on a specific game edition remain pending until that edition is identified.
- **Runtime feasibility.** Check the runtime’s required ARM mode, C library, Java dependencies, graphics backend, and input method. If the candidate cannot achieve a physical-device baseline, record the failure and evaluate a different general-purpose runtime.
- **Control fidelity.** Exercise navigation, both soft-key actions, confirmation, cancellation, and exit. Document how physical buttons or touch controls translate into Java ME inputs and how the adapter keeps Kindle system gestures available.
- **Persistence and lifecycle.** Record the save location and retention behavior. Confirm continuity across sleep, wake, exit, and package update. Include removal behavior in install instructions.
- **Public release.** Keep the package manifest aligned with the verified distribution rights for each component. Use an acquisition guide when a prerequisite stays external. Record `tested_on` only after exercising that exact release on the hardware.

[PrimitiveOS device platform plan](../../docs/kindle-platform-plan.md) · [Local verification](../../docs/local-verification.md) · [Release pipeline](../../.agents/skills/kindle-release-pipeline/SKILL.md)
