# Kindle integration design

Run the existing 240 × 320 Java ME release as a MIDlet. Rust handles the Kindle-specific launcher, input, and display integration. The runtime executes the original game jar, whose screens, menus, rules, assets, and saves provide the reference behavior. The [source inventory](sources.md) records the precise game file and revision.

## Runtime evaluation

Evaluate an existing runtime with a reusable offscreen frame and input interface. FreeJ2ME is one candidate. Its desktop AWT front end can provide a host baseline and its Libretro front end can provide a protocol for frame and input exchange. Both need a Java runtime. The ARMHF Kindle needs compatibility evidence for the JVM, native libraries, and frame transport on the actual firmware. A successful Java build or desktop launch alone leaves Kindle support unverified. [FreeJ2ME build and usage](https://github.com/hex007/freej2me#readme) · [Kindle device notes](../../.agents/skills/kindle-device/SKILL.md)

| Layer | Proposed responsibility |
| --- | --- |
| User-supplied MIDlet | Original interface, game logic, resources and game-driven save behavior. Validate the approved file identity before compatibility tests. |
| Java ME runtime | MIDP and CLDC APIs, guest screen pixels, keypad events, and record-store persistence. Use a pinned upstream revision once the compatibility test passes. |
| Rust integration | Prepare app-local paths, start and supervise the runtime, adapt guest frames for the display, and translate Kindle events to the runtime’s input interface. |
| PrimitiveOS | Launch the app, manage system preferences and input, and coordinate sleep, wake, USB storage and e-ink updates. |

## Screen and controls

Render the guest canvas at its original dimensions and preserve its aspect ratio when scaling to the Kindle screen. Present the original screen as a single raster layer. Convert it to panel-compatible grayscale and check that terrain, unit markers and selection remain distinguishable on the reference device. Use an integer nearest-neighbor scale when it fits and keep input chrome outside the guest canvas.

Map navigation, confirm, and both soft keys to the guest keypad interface. Keep the original soft-key labels on screen and send the corresponding key when the user taps the Kindle control. Validate touch coordinates, paired key down and key up events, and any page-button bindings against the same game flow on desktop. Treat direct touch on the game canvas as a separate compatibility decision because the original release presents keypad-driven interactions.

Compare guest frames before requesting panel updates to avoid refreshing stable pixels. Keep panel scheduling in the PrimitiveOS display stack. Record response times and readability on the physical Oasis 3 before choosing refresh thresholds. [Primitive UI](../../.agents/skills/primitive-ui/SKILL.md) · [E-ink guidance](../../.agents/skills/kindle-eink/SKILL.md)

## Startup and persistence

Use an app-local directory, provisionally `/mnt/us/ancient-empires-fan/`, for user inputs, runtime configuration, and Java ME record stores. Treat the selected MIDlet as read-only and keep saves in a separate runtime-owned directory under the module folder. Check missing files and unsupported runtime binaries before starting the child. Show an actionable failure through the launcher and preserve the prior save when launch fails.

Use the existing Launcher entry and app kit where its lifecycle can supervise the runtime. Verify that closing the entry stops the child and that the child stops writing while USB owns user storage. Include `# Wake: redraw` after the app-level redraw path has been verified. Exercise sleep and wake both on the title screen and in a saved game session. [Launcher and package contracts](../../docs/contracts.md)

## Packaging

The first distributable candidate contains the fan integration and setup instructions for the MIDlet. The runtime can be included once its license and notices have been verified or treated as a separately installed dependency. Keep the user’s MIDlet and record stores out of the package-owned file list so updates preserve them. Use the ARMHF package workflow after the guest program has been exercised on the reference Kindle. [Release pipeline](../../.agents/skills/kindle-release-pipeline/SKILL.md) · [Store submission](../../docs/store-submit-app.md)
