# Ancient Empires II parity validation

Use the unmodified English 240 × 320 Ancient Empires II MIDlet, version 1.0.2, on desktop and on a physical ARMHF Kindle Oasis 3. The desktop run is the reference for game behavior. Validate the Rust integration against the same artifact, with presentation and lifecycle checks on the actual Kindle panel. [Reference artifact](sources.md#reference-midlet) · [Requirements](requirements.md) · [Oasis 3 results](#oasis-3-foreground-run-for-013)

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

Use `wait MILLISECONDS`, `tap KEY`, `capture PATH`, and `quit`. The keys accepted by `tap` are `up`, `down`, `left`, `right`, `confirm`, `left-soft`, `right-soft`, `0`–`9`, `*`, and `#`. The printed SHA-256 covers RGB bytes in row order. For the device, add an empty `capture-frames` file in the module folder to expose the manual **Capture** control. Each tap adds a numbered PPM in `captures/`. Record the filename with each checkpoint and copy the folder after closing the game.

```sh
python3 scripts/compare-guest-frames.py local/desktop/title local/kindle/title
```

Use one PPM file or a directory of up to 16 sampled PPM captures per side. Group only captures from the same game checkpoint. Exit status `0` identifies an exact sampled pair, `1` reports the closest pair and its differing-pixel bounds, and `2` reports invalid input. An exact sampled pair verifies those guest frames. Battle outcome, input, and panel checks need their own evidence.

1. Start in a clean runtime data directory. When starting from an existing save, copy the recorded test save into an isolated data directory for each run. Keep the original test save available for replay.
2. Capture the desktop sequence first. Record each key press and release and the resulting state at named checkpoints. Use the screens and choices displayed by the original game to fill in the scenario and action sequence.
3. On Kindle, replay the sequence using the physical and on-screen controls. Record the guest key events delivered by the adapter. Align checkpoints by the same completed action and settled screen. If a transition is time-sensitive, record the relevant timing and repeat it to distinguish behavior differences from capture timing.
4. At each visual checkpoint, compare the original 240 × 320 guest frames before Kindle scaling, grayscale conversion, overlays, and e-ink scheduling. Export both frames in the same lossless pixel format. Require pixel equality at stable checkpoints. For animated content, capture a repeatable phase or compare the frame sequence. Save the first differing checkpoint and its observed effect.
5. Observe the physical panel separately. At the same checkpoints, verify aspect ratio, text and marker readability, and access to both soft keys. Record refresh delay, idle refresh count, and ghosting during a repeated input sequence. Use the device measurements to establish presentation thresholds. [Integration design](design.md) · [E-ink guidance](../../.agents/skills/kindle-eink/SKILL.md)

## Headless runtime probe

Run the source-only Java probe with the same JRE, app-local Fontconfig file, and state directory the adapter uses. It checks the two logical fonts and the headless AWT APIs used by FreeJ2ME. The staged ARM JRE loads its fonts from Primitive Launcher through the adapter's Fontconfig file. [Azul font configuration](https://support.azul.com/hc/en-us/articles/360034030692-Using-Fonts-with-OpenJDK-Azul-Zulu-and-Azul-Zing)

Build the Java 8 class on the host and copy it to `ancient-empires-fan/probe/` in Kindle storage. Run the second block in a Kindle terminal or SSH session.

```sh
mkdir -p local/runtime-probe
javac --release 8 -d local/runtime-probe scripts/KindleRuntimeProbe.java
```

```sh
cd /mnt/us/ancient-empires-fan
mkdir -p state
export FONTCONFIG_FILE="$PWD/fonts.conf"
runtime/jre/bin/java -Djava.awt.headless=true -Duser.home="$PWD/state" \
  -Djava.io.tmpdir="$PWD/state" -cp probe KindleRuntimeProbe
```

Record the emitted platform, font metrics, and raster checksum. The host probe compiled as Java 8 and produced identical checksums across two macOS runs. Treat a different checksum on Kindle as a diagnostic and compare the actual MIDlet frames before drawing conclusions about game parity.

### Neutral MIDlet preflight

The source-only probe in `tests/runtime-probe/` runs through the same Rust transport and FreeJ2ME frontend. It checks a 240 × 320 guest frame, distinct left and right soft-key releases, a confirm-triggered RMS write, a clean exit, and the restored record after relaunch. The original game continues to use its own JAR and save directory.

Build the probe JAR and run the ignored integration test on the host. Use the pinned frontend built by `scripts/build-freej2me.sh`.

```sh
mkdir -p local/runtime-probe
sh tests/runtime-probe/build.sh local/runtime/freej2me-lr.jar local/runtime-probe/runtime-probe.jar
AE2_TEST_JAVA="${JAVA_HOME:+$JAVA_HOME/bin/}java" \
AE2_TEST_FREEJ2ME="$PWD/local/runtime/freej2me-lr.jar" \
AE2_TEST_PROBE_JAR="$PWD/local/runtime-probe/runtime-probe.jar" \
cargo test --locked -p ae2-runtime --test midlet_probe -- --ignored --nocapture
```

To exercise the same preflight on Kindle, cross-build `cargo zigbuild --release --locked -p ae2-runtime --test midlet_probe --target armv7-unknown-linux-musleabihf`. Copy the ARM executable from `target/armv7-unknown-linux-musleabihf/release/deps/midlet_probe-*` as `ancient-empires-fan/probe/ae2-midlet-probe`, and copy the probe JAR beside it. Run from Kindle storage with the app closed.

```sh
cd /mnt/us/ancient-empires-fan
mkdir -p state
export FONTCONFIG_FILE="$PWD/fonts.conf"
TMPDIR="$PWD/state" AE2_TEST_JAVA="$PWD/runtime/jre/bin/java" \
AE2_TEST_FREEJ2ME="$PWD/runtime/freej2me-lr.jar" \
AE2_TEST_PROBE_JAR="$PWD/probe/runtime-probe.jar" \
./probe/ae2-midlet-probe --ignored --nocapture
```

The neutral probe passed through pinned FreeJ2ME on macOS with OpenJDK 17.0.21.1 and Azul Zulu 8u514-b01. It also passed on the ARMHF Oasis 3 with the staged app-local font configuration. [Oasis 3 preflight](#oasis-3-package-and-runtime-preflight-for-013)

During the physical lifecycle check, record whether Primitive Launcher was resident. Its system screens freeze and resume the app group. Supervisor-managed wake can restart this entry, so check save and resume separately on that path. [Launcher redraw and wake contract](../../docs/contracts.md#11-under-primitive-launcher-the-system-layer)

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

## Desktop candidate verification for 0.1.2 on 2026-12-22

| Evidence | Result |
| --- | --- |
| Desktop original game | The Rust reference driver booted the exact original JAR, navigated the original menus, moved a unit in `Temple Raiders`, and ended the turn. The next player phase showed the expected board positions and 60 gold. |
| Save and reopen | Used the original **Save Game** action and slot 1, stopped the JVM, relaunched the Rust driver over the same workspace, and used **Load Game**. Slot 1 showed `Temple Raiders`, turn 3. The map reopened with the same visible positions and 60 gold. The RMS save SHA-256 stayed `065e74ed632144bd3a9febc953c80f7b66ff9c0cb9322c8b9d6e37e91e0fb16f`. |
| Desktop frame comparison | The independent FreeJ2ME smoke driver and the Rust driver showed the same title view and gameplay checkpoints. Independently timed RGB captures differed by 78 selected-icon pixels on the title screen, 209 pixels after the first move, and 1,275 pixels after ending the turn. Exact RGB comparison still needs aligned animation phases. Captures are in the local `local/desktop-evidence/` directory. |
| Build inputs | FreeJ2ME `eb4ac87e9a0b212ba701691eb67ee4892b2b1173`, built JAR SHA-256 `43e80ea5be578278508c44b5d2bf30ea3fe6d1682fbd343bfe427611afd9f886`. Primitive Tools `67db0b5cb7d9affc36b72734dbd977f301abb8a2`. Shared packager `ac89b54e0f3248318babba26b3af838e0e918d2d`. |
| Adapter ZIP | `primitive-ancient-empires-fan-0.1.2-armhf.zip`, SHA-256 `58b578511a99d340a09f2e61d80a64b13c679c721132fb80e360005dbb633bac`, verified manifest and static ARMv7 hard-float executable. |
| Store fixture | Installed `0.1.1`, rejected a corrupted `0.1.2`, installed the verified `0.1.2`, and removed it. User-supplied game, runtime, save and capture placeholders and a separate document remained present. A fresh `0.1.2` install and removal also passed. |
| Runtime interruption | A six-second stop of an isolated app and emulator process group expired the old frame deadline. The `0.1.2` runtime completed the pending frame after resume and accepted subsequent input. A separate running-but-stalled emulator still timed out. This host test covers the pipe behavior. Physical Launcher overlays, sleep, and wake remain pending. |
| Neutral probe | The live FreeJ2ME fixture passed with Java 8 and Java 17 on desktop. Its statically linked ARMHF test runner and Java ME JAR are staged separately under `local/kindle-inputs/ancient-empires-fan/probe/`. |
| JVM candidate | Checked the Azul Zulu 8u514 archive against the vendor hash. Its included `jre/bin/java` is hard-float ARM ELF32 with `/lib/ld-linux-armhf.so.3` as its interpreter. |
| Hardware | The physical Oasis 3 was unavailable during this 0.1.2 verification session. See the 0.1.3 preflight below for the subsequent device runtime results. |

Startup testing found that FreeJ2ME needs an app-local Java home and temp directory under an isolated host environment. The adapter supplies both. It enables the game keys after the guest begins producing color frames. The original JAR remains unchanged.

### Desktop campaign sequence

1. Open **Play** and **New Game**. Advance the intro and dialog until the campaign board accepts controls.
2. Select the starting unit with the left soft key. Advance the tutorial, move the selection one tile up, and use **OK** to move and finish the unit’s action.
3. Advance the next dialog, move the cursor down to an empty tile, and open the map menu with the left soft key. Choose **End Turn** and wait for the CPU turn to finish.
4. Open the map menu again, select **Save Game**, and confirm slot 1. Exit the reference driver, relaunch it over the same state directory, and select **Play**, **Load Game**, and slot 1.

The desktop check covers movement, turn progression, and save and resume. All physical-Kindle comparisons remain pending.

### Desktop combat replay

Both runs loaded `Temple Raiders`, slot 2, turn 5, with 120 gold. The local RMS fixture is `local/desktop-evidence/combat/pre-attack.rms` with SHA-256 `3ab450b341b92eebf8c65df28add60fdc085cdf1d17f0f9a9cb70cbad85ecc2f`. Both used the same original JAR, pinned FreeJ2ME JAR and host JVM recorded above. Run A used the `0.1.0` reference driver. Run B used the `0.1.1` driver with the same runtime transport code.

1. Load slot 2 and capture the map with the cursor one square below the blue king.
2. Tap **Up**, **Left soft**, then **Right**. Confirm the move one tile east beside the lower red skeleton. Capture the **Attack** command.
3. Confirm once to open targeting. Capture the guest HUD with blue attack range 55–65 and red attack range 40–50.
4. Confirm the attack. Capture the battle transition and wait for the map and completed-move tutorial to return. Sample the settled guest frame several times before dismissing the tutorial.

| Checkpoint | Observation |
| --- | --- |
| Targeting | Both runs reached the same attack command and weapon ranges. The lower red skeleton was the target. |
| Battle | Both opened with 100 HP on each side. In run B, the first damage readout showed blue at 100 HP and red at 45 HP before retaliation. |
| Settled map | Both combatants survived, the blue king stood on the same tile and displayed as spent, and the same tutorial appeared. The king's map health was 83 in run A and 91 in run B. |
| Raw RGB comparison | The 12 frames in run A matched each other, as did the 8 frames in run B. The closest cross-run pair differed at 933 of 76,800 pixels within `(37, 168)`–`(129, 259)`, including the visible health difference. |

The files under `local/desktop-evidence/combat/run-a/` and `run-b/` retain both outcomes. On Kindle, replay from the same save and compare the action, combatants, outcome state, and raw frames. Record any health variation against the observed desktop outcomes before interpreting a raster mismatch.

### Java 8 desktop comparison

Azul Zulu CA 8u514-b01 for macOS ARM64 ran the exact original MIDlet, loaded the same Temple Raiders slot, and reached the targeting HUD. Its archive SHA-256 was `1731820c55382fdf2cc49e99b90817b98035e3936f8a785670263820e0ea3fa3`. This JVM matches the update family of the staged ARMHF runtime. [Azul macOS package record](https://api.azul.com/metadata/v1/zulu/packages/2bd688b7-a66d-435c-ae37-5b4f117732c6)

The turn-5 save-slot PPM matched the JDK 17 capture byte for byte. The closest of eight map samples differed from the JDK 17 frame at 192 of 76,800 pixels. The closest targeting pair differed at 131 pixels around the selected unit, with the HUD and both attack ranges identical. This Java 8 run ended after targeting and preserved the saved-state SHA-256. Raw captures are in `local/desktop-evidence/zulu8/`.

## Oasis 3 package and runtime preflight for 0.1.3

| Evidence | Result |
| --- | --- |
| Device | Kindle Oasis 3 with i.MX7, `armv7l`, firmware 5.18.2, kernel `4.1.15-lab126`, and Primitive Launcher v0.8.9. |
| Java and text | The ARMHF JRE started. The stock Fontconfig configuration resolved logical monospace to KindleBlackbox, which failed the headless Java probe's ASCII glyph check. With app-local Fontconfig, both logical fonts used Primitive Launcher's Noto Sans. The installed 0.1.3 config passed the same headless Java probe with raster SHA-256 `14edfeb636b240d1b6896b1cc3ba1f5e99b34f5319fe9589f36dbf4a5d319e08`. The fix uses the adapter's packaged `fonts.conf` and an app-local cache. |
| Neutral MIDlet | The ARMHF probe passed in 9.06 s with the staged app-local font configuration. It exercised both soft keys, confirm, an RMS counter write, clean exit, and counter restoration across a fresh Java process. |
| Candidate package | `primitive-ancient-empires-fan-0.1.3-armhf.zip` SHA-256 `a21cc6205ce768fc55b9d0ff2a809f2cab9f11ea70325b4785198026c386f417`. Installed adapter binary SHA-256 `643956ec8ea80bddde422fdce8575725dec65f413c808079f395d2ffbe30bb03`. |
| Store checks | All 74 unit tests and the local package-set integration test passed. With 0.1.2 installed, the upgrade fixture rejected a corrupted 0.1.3 archive, installed the verified update, and removed the adapter and its owned font configuration. It preserved the user JAR, runtime, font cache, saves, captures, and a separate document. |
| Original MIDlet on ARMHF | The headless reference run booted the original JAR, advanced through the intro, and reached the main menu. |

### Oasis 3 foreground run for 0.1.3

Installed the three verified ZIP payload files and supplied the pinned runtime and original JAR separately over SSH. The already running Launcher kept its previous app grid. After exiting the foreground app and restarting the Launcher process under its supervisor, the Ancient Empires II Fan tile appeared. The adapter ran as a Launcher-supervised app.

Started a fresh Temple Raiders campaign. Used Left soft to select the king and the Up and OK controls to move north. Used the page-back input to move the cursor left and Right soft to cancel the map menu. Chose **End Turn** from the map menu and verified that the CPU moved its units and the next player phase showed 60 gold, as on desktop. The raw turn capture differed from the prior desktop sample at 2,133 of 76,800 pixels, including the king's position, cursor and terrain HUD. This compares turn progression across two routes through the map. A replay from the same saved position is needed to compare the resulting map state.

After one additional move, used the original **Save Game** command. The game showed **Game Saved** and slot 1 reported Temple Raiders, turn 3. The resulting local RMS save has SHA-256 `0eb145c34300dfe66a399677219601225419bf1f58a8c0e60eed72e2f18ecc2a`.

Opened Launcher Quick Settings over the save screen. Both the adapter and JVM entered the stopped state for over seven seconds and resumed with the same process IDs. Their before and after raw guest frames matched exactly (`capture-0005.ppm` and `capture-0006.ppm`).

The framebuffer has 1,264 × 1,680 visible pixels in portrait. The 240 × 320 guest canvas occupies a 720 × 960 viewport with the original aspect ratio. The Kindle owner reported that the map text and units were readable, with no distracting ghosting during the observed transitions. The raw guest captures and grayscale framebuffer samples are stored locally under `local/desktop-evidence/oasis3/`.

During the power-button test, the Kindle owner reported that part of the display kept flashing. Three successive framebuffer captures each show the turn-3 map with 60 gold. Between captures, 8,541 and 7,911 pixels changed inside the game viewport while the surrounding controls stayed stable. The still captures do not measure physical flashing. The sampled Launcher log contains no sleep and wake event pair for this game process, so this run does not establish a successful hardware suspend and resume. The RMS save checksum was unchanged. Physical wake and panel presentation remain unaccepted.

The app exited cleanly to Primitive Launcher after the captures, and the turn-3 save checksum still matched. A desktop run loaded a copy of that save. The foreground relaunch comparison and Kindle combat replay remain unverified.

The owner specified a fully native Rust port after this run. The results above apply to the Java ME integration, which stopped at this checkpoint.
