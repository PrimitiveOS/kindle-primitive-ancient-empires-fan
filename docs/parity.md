# Ancient Empires II parity validation

Use the unmodified English 240 × 320 Ancient Empires II MIDlet, version 1.0.2, on desktop and on a physical ARMHF Kindle Oasis 3. The desktop run is the reference for game behavior. Validate the Rust integration against the same artifact, with presentation and lifecycle checks on the actual Kindle panel. All cases below are pending execution. [Reference artifact](sources.md#reference-midlet) · [Requirements](requirements.md)

## First desktop runtime check

FreeJ2ME revision `eb4ac87e9a0b212ba701691eb67ee4892b2b1173` launched the original MIDlet and returned 240 × 320 RGB frames through its Libretro Java frontend. The host was macOS 27.2.1 on ARM64 running OpenJDK 17.0.21.1. The game JAR matched the fingerprint in the source inventory. The emulator was built from the pinned source using `javac --release 8` and `jar` with `org.recompile.freej2me.Libretro` as the main class. The launch used `-Djava.awt.headless=true` and frontend arguments `240 320 0 0 30 0`. The original JAR ran from an isolated local directory with network access disabled. The opening animation rendered and its pixels changed between captures without input, so visual comparison needs an aligned animation phase or a stable checkpoint. The matrix below tracks the separate parity checks. [Pinned runtime](https://github.com/hex007/freej2me/tree/eb4ac87e9a0b212ba701691eb67ee4892b2b1173)

## Run record

Record these values with each desktop reference and Kindle candidate run.

| Field | Record |
| --- | --- |
| Game artifact | MIDlet version and JAR SHA-256 checked against the source inventory |
| Runtime configuration | Runtime revision or release, frontend, Java version, emulated screen dimensions, keypad profile, locale, and compatibility settings |
| Desktop environment | Host OS and architecture, launch command, and reference run ID |
| Kindle environment | Device model, firmware, ARM ABI, Primitive Launcher version, adapter commit, and package SHA-256 |
| Test inputs | Run date, scenario as displayed by the game, starting save ID or fresh profile, and numbered guest key events |
| Evidence | Checkpoint names, frame capture paths or hashes, outcome observations, and any differences or skipped checks |

## Capture and compare

The desktop reference driver accepts plain-text commands through standard input and writes unscaled RGB PPM captures. Run it with the pinned Java frontend and the reference JAR. Use a separate state directory for each clean run or reuse a recorded state directory to check reopen behavior.

```sh
cargo run --locked -p ae2-reference -- \
  /path/to/java /path/to/freej2me-lr.jar \
  upstream/games-download/Java/AE2-en.jar local/reference-state
```

Use `wait MILLISECONDS`, `tap KEY`, `capture PATH`, and `quit`. The keys accepted by `tap` are `up`, `down`, `left`, `right`, `confirm`, `left-soft`, `right-soft`, `0`–`9`, `*`, and `#`. The printed SHA-256 covers RGB bytes in row order. For the device, add an empty `capture-frames` file in the module folder to expose the manual **Capture** control. Copy each `capture.ppm` away before taking another capture. Compare matching PPMs with `cmp`; use an image difference tool at the first differing checkpoint.

1. Start in a clean runtime data directory. When starting from an existing save, copy the recorded test save into an isolated data directory for each run. Keep the original test save available for replay.
2. Capture the desktop sequence first. Record each key press and release and the resulting state at named checkpoints. Use the screens and choices displayed by the original game to fill in the scenario and action sequence.
3. On Kindle, replay the sequence using the physical and on-screen controls. Record the guest key events delivered by the adapter. Align checkpoints by the same completed action and settled screen. If a transition is time-sensitive, record the relevant timing and repeat it to distinguish behavior differences from capture timing.
4. At each visual checkpoint, compare the original 240 × 320 guest frames before Kindle scaling, grayscale conversion, overlays, and e-ink scheduling. Export both frames in the same lossless pixel format. Require pixel equality at stable checkpoints. For animated content, capture a repeatable phase or compare the frame sequence. Save the first differing checkpoint and its observed effect.
5. Observe the physical panel separately. At the same checkpoints, verify aspect ratio, text and marker readability, and access to both soft keys. Record refresh delay, idle refresh count, and ghosting during a repeated input sequence. Use the device measurements to establish presentation thresholds. [Integration design](design.md) · [E-ink guidance](../../.agents/skills/kindle-eink/SKILL.md)

## Validation matrix

| Case | Repeatable exercise | Pass condition and evidence |
| --- | --- | --- |
| P01 · Startup and layout | Launch from a fresh profile. Capture the first stable title screen and the first navigable screen. | Kindle guest frames match the desktop checkpoints, including visible text and soft-key labels. Save paired captures. |
| P02 · Navigation and soft keys | Record a route through menus using directional input, confirm, both soft keys, and cancel where available. Replay the route and one repeated or held input. | Visible selection, actions, and destination screens match. Compare key-down and key-up events and each checkpoint. |
| P03 · Turn sequence | Choose a scenario available on desktop. Record its displayed name, initial state, and exact actions for a complete turn. Replay from the same starting state. | Match visible state before and after each action, the turn transition, and the resulting state when both runs reproduce the same conditions. Record the action log and checkpoint frames. |
| P04 · Representative battle outcomes | Capture representative battle interactions from the same recorded starting state. Repeat a case if identical desktop inputs yield different outcomes. | For reproducible cases, the result and subsequent visible state match. For timing-dependent or variable cases, document the observed desktop variation and compare the Kindle outcomes under the same conditions. Record any unresolved discrepancy. |
| P05 · Save and resume | Save at a recorded point using the original game flow. Exit, relaunch, load, and replay the next recorded action. Perform the sequence on desktop and Kindle. | The loaded selection and visible state match their pre-exit checkpoints, and subsequent behavior matches the desktop reference. Keep the save and action logs in local test storage. |
| P06 · Device lifecycle | From the title screen and a saved game session, exercise Launcher return, lid or power sleep and wake, and USB storage handoff where supported. | The app redraws to the expected screen, controls resume, and game data remains readable. Verify clean process exit and that writes stop while USB owns user storage. Record the firmware and observed events. |
| P07 · Physical presentation | Observe stable screens and repeat the recorded navigation sequence on the Kindle panel. | The original canvas fits in its viewport with distinct readable game elements. Record presentation measurements and check against the agreed thresholds. |
| P08 · Packaged build | Install the ARMHF candidate from its documented setup and repeat startup, a turn, and save and resume. Update and remove it in the Store fixture. | The checked package reproduces the device run, and the fixture preserves user-supplied JAR and save files through update and removal. Record checksums, compatibility notes, and fixture results. |

Mark each case as passed, failed, or pending. A parity claim requires passing the desktop and physical Kindle comparisons with reproducible evidence for the exact game, runtime, and package revisions tested. Record unresolved differences with the input sequence and the first checkpoint where they appear. [Roadmap](roadmap.md)

## Candidate verification on 2026-12-22

| Evidence | Result |
| --- | --- |
| Desktop original game | The Rust reference driver booted the exact original JAR, navigated the original menus, moved a unit in `Temple Raiders`, and ended the turn. The next player phase showed the expected board positions and 60 gold. |
| Save and reopen | Used the original **Save Game** action and slot 1, stopped the JVM, relaunched the Rust driver over the same workspace, and used **Load Game**. Slot 1 showed `Temple Raiders`, turn 3. The map reopened with the same visible positions and 60 gold. The RMS save SHA-256 stayed `065e74ed632144bd3a9febc953c80f7b66ff9c0cb9322c8b9d6e37e91e0fb16f`. |
| Desktop frame comparison | The independent FreeJ2ME smoke driver and the Rust driver showed the same title view and gameplay checkpoints. Independently timed RGB captures differed by 78 selected-icon pixels on the title screen, 209 pixels after the first move, and 1,275 pixels after ending the turn. Exact RGB comparison still needs aligned animation phases. Captures are in the local `local/desktop-evidence/` directory. |
| Build inputs | FreeJ2ME `eb4ac87e9a0b212ba701691eb67ee4892b2b1173`, built JAR SHA-256 `43e80ea5be578278508c44b5d2bf30ea3fe6d1682fbd343bfe427611afd9f886`. Primitive Tools `67db0b5cb7d9affc36b72734dbd977f301abb8a2`. Shared packager `ac89b54e0f3248318babba26b3af838e0e918d2d`. |
| Adapter ZIP | `primitive-ancient-empires-fan-0.1.0-armhf.zip`, SHA-256 `f4691387353b83463a4a5df9d49689e589de39d4139faf7ed816b597a0ac3f92`, verified manifest and static ARMv7 hard-float executable. |
| Store fixture | Installed the real candidate, rejected a corrupted synthetic update, installed the valid fixture update, and removed it. User-supplied game, runtime and save placeholders and a separate document remained present. |
| JVM candidate | Checked the Azul Zulu 8u514 archive against the vendor hash. Its included `jre/bin/java` is hard-float ARM ELF32 with `/lib/ld-linux-armhf.so.3` as its interpreter. |
| Hardware | Physical Oasis 3 was unavailable for the test session. Device behavior and paired frame checks are pending. |

Startup testing found that FreeJ2ME needs an app-local Java home and temp directory under an isolated host environment. The adapter supplies both. It enables the game keys after the guest begins producing color frames. The original JAR remains unchanged.

### Desktop campaign sequence

1. Open **Play** and **New Game**. Advance the intro and dialog until the campaign board accepts controls.
2. Select the starting unit with the left soft key. Advance the tutorial, move the selection one tile up, and use **OK** to move and finish the unit’s action.
3. Advance the next dialog, move the cursor down to an empty tile, and open the map menu with the left soft key. Choose **End Turn** and wait for the CPU turn to finish.
4. Open the map menu again, select **Save Game**, and confirm slot 1. Exit the reference driver, relaunch it over the same state directory, and select **Play**, **Load Game**, and slot 1.

The desktop check covers movement, turn progression, and save and resume. A representative attack sequence and all physical-Kindle comparisons remain pending.
