# Ancient Empires fan project requirements

This noncommercial community project plans to run an existing, unmodified Ancient Empires II Java ME MIDlet on Kindle through a general-purpose runtime. The MIDlet supplies the game, including its interface, rules, content, and saves. New Rust code handles PrimitiveOS launch and platform integration. Initial compatibility work targets a Kindle Oasis 3 on ARMHF.

## Upstream and reference build

| ID | Requirement | Acceptance evidence |
| --- | --- | --- |
| UP-01 | Keep each public repository from the Ancient Empires organization as an independent upstream checkout. Record its source URL, default branch, and checked-out commit. | Compare the checkout inventory to the organization’s public repository list. Verify each checkout’s `origin`, revision, and clean worktree. |
| UP-02 | Establish the reference edition and artifact before testing compatibility. Record where the original MIDlet came from, its version, JAR fingerprint, and any required JAD descriptor. | A reviewer can identify the same reference artifact from recorded provenance and fingerprints. Distinguish the original artifact from any later adaptation or remake in the source inventory. |
| UP-03 | Record exact versions and distribution terms separately for every component intended for public delivery, including the adapter, runtime dependencies, content, and artwork. | The release inventory has a source, applicable notices, evidence for every planned bundled component, and a documented acquisition route for any external prerequisite. Resolve ambiguous provenance before accepting a release that depends on it. |

## Runtime and compatibility

| ID | Requirement | Acceptance evidence |
| --- | --- | --- |
| RT-01 | Establish a general-purpose Java ME runtime baseline on desktop with a compatible profile and a documented invocation. | An independent test MIDlet demonstrates launch, display, input, persistent storage, exit, and reopen. Record the host platform, runtime revision, Java or native dependencies, and commands. |
| RT-02 | Run the verified original MIDlet through the desktop runtime. Preserve the upstream menus, screen layout, input sequences, gameplay flow, and saved progress. | With a fixed artifact fingerprint, observe the opening screen, menu navigation, a complete turn, save, and resume. Record incompatibilities against the desktop reference for comparison with Kindle. |
| RT-03 | Verify the selected runtime on the Oasis 3 ARMHF target before claiming device compatibility. | Record the runtime revision, firmware, Launcher version, ARM ABI and dependencies. The test MIDlet launches, accepts input, draws, persists data, and exits back to Launcher on the physical device. |
| RT-04 | Preserve the MIDlet’s interface and controls while adapting output and input to Kindle. Keep aspect ratio and original menu and gameplay semantics. Use viewport scaling, grayscale presentation, and external key mapping as platform adaptations. | Run the original artifact on Kindle and repeat the desktop reference sequence. Verify navigation, soft keys, confirmation, cancellation, a complete turn, and save and resume. Record presentation differences and blocked interactions. |
| RT-05 | Make e-ink behavior measurable under ordinary use. Avoid unnecessary refreshes while the game is idle and keep input usable during consecutive actions. | Observe a representative session, including repeated input, idle screen behavior, text readability, ghosting, update delay, and runtime memory. Use measured results to set the acceptance thresholds. |

## PrimitiveOS adapter and installation

| ID | Requirement | Acceptance evidence |
| --- | --- | --- |
| KI-01 | The Rust adapter checks prerequisites, uses an explicit runtime invocation, isolates game-local files, and reports missing or unsupported inputs. The runtime owns Java ME behavior and game execution. | Test valid configuration, a missing runtime, a missing or unreadable artifact, spaces in user paths, and runtime startup failure. Each failure identifies the actionable cause. |
| KI-02 | Integrate with Primitive Launcher for opening, closing, and system lifecycle. Match the entry’s wake behavior to the runtime’s signal support. Preserve user saves across normal exits, suspend and resume, and updates. | On the device, exercise Launcher entry, Quick Settings, sleep and wake, exit, reopen, and storage handoff when supported. Confirm a saved session resumes. Use `# Wake: redraw` only after verifying signal handling. |
| KI-03 | Produce a reproducible local ARMHF candidate after runtime and compatibility checks pass. Follow the PrimitiveOS package contract and document USB setup, external prerequisites, and rollback. | Inspect the executable ABI, archive layout, manifest, modes, licenses, and checksum. Install, update, and remove in the temporary Store fixture. Check that the game’s saved progress and unrelated documents remain available. |
| KI-04 | Validate the intended distribution path and record the support evidence for the candidate. Distribution remains free and community-run. | Confirm what the package may contain, where users obtain each prerequisite, what device and firmware were tested, and whether hosted, upstream-hosted, or link-only availability meets the Store contract. |

[Roadmap](roadmap.md) · [PrimitiveOS app and package contracts](../../docs/contracts.md) · [Store submission process](../../docs/store-submit-app.md) · [Kindle device skill](../../.agents/skills/kindle-device/SKILL.md)
