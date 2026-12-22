# Upstream sources

The local `upstream/` folder contains independent shallow clones of the default branches published by the [Ancient Empires community GitHub organization](https://github.com/orgs/ancient-empires/repositories). The table records the checkout revisions for this inventory. Each checkout has its own `origin`.

| Repository | Branch | Checked-out commit | Upstream contents |
| --- | --- | --- | --- |
| [AE2RM](https://github.com/ancient-empires/AE2RM) | `main` | `a61ea3f782a28041ee11cf831979ef9a222261de` | Revolution Mod builds and source archive |
| [Android-web-backup](https://github.com/ancient-empires/Android-web-backup) | `main` | `c2babc9e682458e546a70dad4ac796898c7c88a6` | Android and web adaptation backup |
| [Java-emulators](https://github.com/ancient-empires/Java-emulators) | `main` | `84ef4757cadaed30145eb31e713a93790d308009` | KEmulator and MicroEmulator archive |
| [Java-tools](https://github.com/ancient-empires/Java-tools) | `main` | `7ce0215616c943b3702201c204f199ab076b584c` | Java-edition tooling |
| [ae3](https://github.com/ancient-empires/ae3) | `master` | `696b07efaac370a555cdedeaf8d8fbc607eda8f4` | Related Ancient Empires III fork |
| [game-images](https://github.com/ancient-empires/game-images) | `main` | `9feda9d8716eb9d6b00b1e4133daad1c16c7264d` | Art archive |
| [games-download](https://github.com/ancient-empires/games-download) | `main` | `5b03dda2ba3fbc6eef5c208690c9b6ae87d82c0b` | Java and Android releases, including the reference JAR |
| [jadx](https://github.com/ancient-empires/jadx) | `master` | `835f9fb5e0fa789f1095061b8d56e7432108b352` | Fork of the JADX utility |
| [webbestmaster-main-backup](https://github.com/ancient-empires/webbestmaster-main-backup) | `main` | `6bdb16114674049a1045a2e01107b61ecafa5f86` | Backup of the webbestmaster distribution |

## Reference MIDlet

The download archive lists the English Java release at `Java/AE2-en.jar` with a 240 × 320 screen. Its manifest identifies Ancient Empires II, MIDlet version `1.0.2`, MIDP `1.0`, and CLDC `1.0`. The SHA-256 of the local file is `98f6af1dd266dec081fe744f0f4298e0125e7ff3beb5b0970ff09f48350ba7f4`. The archive passed a ZIP integrity check. This fingerprint identifies the mirrored file used for compatibility work. [Java archive index](https://github.com/ancient-empires/games-download/blob/5b03dda2ba3fbc6eef5c208690c9b6ae87d82c0b/Java/README.md)

The source archive in `AE2RM/src/AEIIRM_src.zip` is documented as Revolution Mod. `Android-web-backup` describes a WebView adaptation. Each is a separate project in the organization inventory. [Revolution Mod source notes](https://github.com/ancient-empires/AE2RM/tree/a61ea3f782a28041ee11cf831979ef9a222261de/src) · [Android and web backup](https://github.com/ancient-empires/Android-web-backup)

## Distribution evidence

`games-download` carries a repository-level GPL-3.0 file. The reference MIDlet manifest names Macrospace as the game vendor. The fan package plan treats the original JAR and artwork as user-supplied and keeps them in local checkouts. Any proposal to include third-party material in the public package needs a component-level license and attribution record. [Repository license](https://github.com/ancient-empires/games-download/blob/5b03dda2ba3fbc6eef5c208690c9b6ae87d82c0b/LICENSE) · [GitHub licensing guide](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/licensing-a-repository)
