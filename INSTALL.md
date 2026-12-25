# Install the Ancient Empires II fan adapter

The local ARMHF candidate targets Kindle Oasis 3 with Primitive Launcher and firmware 5.18.2. Physical gameplay validation is pending. The ZIP installs the Rust adapter, its Launcher entry, and its font configuration. The original game, FreeJ2ME, and Java runtime are separately supplied. [PrimitiveOS setup](https://github.com/PrimitiveOS/kindle-primitive-launcher/blob/main/docs/INSTALL.md#first-time-setup-over-usb)

The adapter uses the Noto Sans files installed by Primitive Launcher in `launcher/fonts/` on Kindle user storage. Its Fontconfig settings and cache are scoped to the app, with the cache under `ancient-empires-fan/state/fontconfig/`.

## Build the candidate package

Use the sibling `doannt-kindle-tools` checkout at `67db0b5cb7d9affc36b72734dbd977f301abb8a2` and `doannt-kindle-build` at `ac89b54e0f3248318babba26b3af838e0e918d2d`. Install the ARMHF Rust target, Zig, `cargo-zigbuild`, and Python with `jsonschema==4.26.0`. Run from this repository.

```sh
rustup target add armv7-unknown-linux-musleabihf
cargo test --workspace --locked
cargo zigbuild --release --locked -p ae2-kindle --target armv7-unknown-linux-musleabihf
mkdir -p build
stage=$(mktemp -d build/armhf-stage.XXXXXX)
sh scripts/stage.sh armhf "$stage"
python3 -I ../doannt-kindle-build/scripts/package.py \
  --id primitive-ancient-empires-fan --dir ancient-empires-fan --version 0.1.3 \
  --arch armhf --firmware-min 5.18.2 --stage "$stage" \
  --license LICENSE --install INSTALL.md --out dist
(cd dist && shasum -a 256 -c primitive-ancient-empires-fan-0.1.3-armhf.zip.sha256)
```

## Prepare the game and runtime

- Use the English 240 × 320 Java ME release at `upstream/games-download/Java/AE2-en.jar`. Check that its SHA-256 is `98f6af1dd266dec081fe744f0f4298e0125e7ff3beb5b0970ff09f48350ba7f4`. The adapter checks the same fingerprint at startup. [Java archive index](https://github.com/ancient-empires/games-download/blob/5b03dda2ba3fbc6eef5c208690c9b6ae87d82c0b/Java/README.md) · [Source inventory](docs/sources.md#reference-midlet)
- Run `sh scripts/build-freej2me.sh` with a host JDK 9 or newer. It builds `local/runtime/freej2me-lr.jar` for Java 8 from FreeJ2ME commit `eb4ac87e9a0b212ba701691eb67ee4892b2b1173` and saves the upstream license alongside it. Set `JAVA_HOME` if the host JDK is outside your normal tool path. [FreeJ2ME source](https://github.com/hex007/freej2me/tree/eb4ac87e9a0b212ba701691eb67ee4892b2b1173)
- Download the Azul Zulu 8u514 Linux ARMHF archive and verify its SHA-256 below. Extract the archive on your computer and locate its `jre/` directory. This Java runtime is an ARMHF candidate for the physical test. [Download archive](https://cdn.azul.com/zulu/bin/zulu8.98.0.201-ca-jdk8.0.514-linux_aarch32hf.tar.gz) · [Azul package metadata](https://api.azul.com/metadata/v1/zulu/packages/54df3c41-3b01-4def-8d53-f7827f094475)

```sh
printf '%s  %s\n' \
  3035c5b3f12cd942ccabc4ec8ab45e34f327a520ef81999254f9e74380e8a0ea \
  zulu8.98.0.201-ca-jdk8.0.514-linux_aarch32hf.tar.gz | shasum -a 256 -c
```

## Copy to Kindle over USB

1. Close the app if it is open. Connect the Kindle over USB. For an update, back up the `ancient-empires-fan/` directory and `documents/AncientEmpiresFan.sh` to your computer.
2. Extract the adapter ZIP. Copy `ancient-empires-fan/bin/ae2-kindle`, `ancient-empires-fan/fonts.conf`, and `documents/AncientEmpiresFan.sh` from the package folder to those same paths on the Kindle user storage volume.
3. Copy the game and runtime into the app directory in the following layout. Copy the contents of the complete `jre/` directory from the Azul archive. Use `cp -RL` for the JRE when copying over USB so the included `libjsig.so` link becomes a regular file on Kindle storage.

   ```text
   ancient-empires-fan/
     bin/ae2-kindle
     fonts.conf
     game/AE2-en.jar
     runtime/freej2me-lr.jar
     runtime/jre/bin/java
     runtime/jre/lib/...
   documents/AncientEmpiresFan.sh
   ```

4. Safely eject the Kindle and open **Ancient Empires II Fan** from Primitive Launcher. The app stores runtime configuration and saves in `ancient-empires-fan/state/`.

## Controls and validation

Use the directional pad and **OK** to navigate and confirm. The two soft-key controls invoke the actions shown on the original game screen. Toggle the full phone keypad to use number keys. The physical page buttons send the original Left and Right key actions. **Done** returns to Launcher.

For parity evidence, place an empty `capture-frames` file in `ancient-empires-fan/` before launch. Each tap on **Capture** writes a new numbered, unscaled RGB guest frame to `ancient-empires-fan/captures/`. Record checkpoint filenames while testing. Copy the folder after returning to Launcher and mounting Kindle storage. Record the package checksum, device model, firmware, and Launcher version when running the matrix. [Desktop and Kindle parity matrix](docs/parity.md)

## Remove or roll back

Close the app and mount Kindle user storage over USB. To remove the adapter while keeping the game, runtime, and saves, remove `documents/AncientEmpiresFan.sh`, `ancient-empires-fan/bin/ae2-kindle`, and `ancient-empires-fan/fonts.conf`. For rollback, restore the previous package's files from your backup. If you are restoring version 0.1.2 or older, remove `ancient-empires-fan/fonts.conf`, then test reopening the game in Launcher.

The [project license](LICENSE) covers the fan adapter. The original game, FreeJ2ME, and Azul runtime have their own terms. [Upstream provenance](docs/sources.md#distribution-evidence)
