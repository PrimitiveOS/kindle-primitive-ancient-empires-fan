# Ancient Empires II for Kindle

A noncommercial fan project for playing the existing Java ME release on PrimitiveOS. The project centers on a Rust Kindle launcher and device integration for a compatible Java ME runtime. The original MIDlet supplies the game screens, menus, and gameplay.

[Upstream checkouts](docs/sources.md) · [Requirements](docs/requirements.md) · [Technical design](docs/design.md) · [Roadmap](docs/roadmap.md)

## Current status

The nine public upstream repositories are local checkouts under `upstream/`. The reference build is the English 240 × 320 Java ME release, `games-download/Java/AE2-en.jar`. Runtime validation starts with desktop and then targets Kindle Oasis 3 with Primitive Launcher and ARMHF.

## Local checkouts

Each checkout retains its upstream Git remote. Run a fast-forward pull inside the repository you want to update.

```sh
git -C upstream/games-download pull --ff-only
```

The fan repository tracks the design and source inventory. The `upstream/` checkouts and local game files are outside its Git index, so a fan-project release can ship the integration and ask users to supply the game file separately. The [upstream inventory](docs/sources.md) records the observed release metadata and the source of each checkout.
