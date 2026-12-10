# Publishing

How a release gets from a tag to the stores. The builds come from
`.github/workflows/release.yml`; this page is what a person does around it.

## Before the first release

- [ ] **Console workspaces on the desktop.** The NES, Game Boy and RISC-V
      workspaces are built into the web build only (`WEB_WORKSPACES` in
      `src/editor/workspace.rs`); the desktop packages do not include them.
      Decide whether the desktop release ships them (they are about 11 MB
      of manifests) and, if so, check the licence of every cartridge or ROM
      image inside them allows redistribution.
- [ ] Pick the bundle identifier for macOS (`CFBundleIdentifier` in
      `build-files/macos/Info.plist`, now `io.github.code-allergy.gatequest`);
      it cannot change once players have the game.
- [ ] Set the version in `Cargo.toml` to match the first tag (the tag
      wins in the build either way; see `GAME_VERSION` in `src/lib.rs`).
- [ ] Run the workflow once by hand (Actions, "release-flow", "Run
      workflow", with a version such as `v0.1.0-rc.1`) and try every
      package on a real machine: start, place parts, save, quit, start again
      (the save is there), fullscreen, sound.

## Making a release

1. Update `version` in `Cargo.toml` and commit.
2. Tag and push: `git tag v1.2.3 && git push origin v1.2.3`
   (pre-releases: `v1.2.3-beta.1`).
3. The workflow builds:

   | Package | File on the GitHub release | itch.io channel |
   |---|---|---|
   | Linux x86_64 | `gate_quest_v1.2.3_linux.tar.gz` (folder `GateQuest/`) | `linux` |
   | Windows x86_64 (MSVC) | `gate_quest_v1.2.3_windows.zip` (folder `GateQuest/`) | `windows` |
   | macOS universal (Apple silicon + Intel) | `gate_quest_v1.2.3_macos.dmg` (`GateQuest.app`) | `mac` |
   | Web | `gate_quest_v1.2.3_web.zip` (`index.html` at the top) | `html5` |

   Each desktop package holds the executable, `assets/audio` and
   `licenses/`; the macOS bundle keeps them in `Contents/Resources`.
4. If itch.io publishing is set up (below), the `publish-itch` job pushes
   all four channels with the version as `--userversion`.

## itch.io with butler

[butler](https://itch.io/docs/butler/) uploads builds to itch.io as
patches, so players' apps download only what changed.

### One-time setup

1. Create the game page on itch.io (Dashboard, "Create new project").
   Kind of project: "Downloadable" (the web build is added as an extra
   upload, below). Fill in the text and images from
   [descriptions.md](descriptions.md) and [images.md](images.md).
2. Get an API key: itch.io, Settings, "API keys", "Generate new API key".
   It can upload to every one of your games; keep it secret.
3. In the GitHub repository (Settings, "Secrets and variables",
   "Actions"):
   - secret `BUTLER_API_KEY`: the key;
   - variable `ITCH_GAME`: `<itch user>/<game>`, as in the page's address
     `https://<itch user>.itch.io/<game>`.

   Without both, the job logs a notice and skips; the GitHub release is
   made either way.
4. After the first push, in the game's "Edit game" page, Uploads: check
   that each channel has its platform ticked (butler sets it from the
   channel name), and on the `html5` upload tick "This file will be
   played in the browser". For the embed: 1280 x 720 viewport (or bigger),
   "Fullscreen button" on, "Mobile friendly" off. "SharedArrayBuffer
   support" is not needed (the web build uses message passing only,
   `docs/web-worker-plan.md`).

### By hand

```sh
# Install: https://itch.io/docs/butler/installing.html
butler login                      # once; or export BUTLER_API_KEY=...
butler push GateQuest   <user>/<game>:linux    --userversion 1.2.3
butler push GateQuest   <user>/<game>:windows  --userversion 1.2.3
butler push GateQuest.app-folder <user>/<game>:mac --userversion 1.2.3   # the folder holding GateQuest.app
butler push dist        <user>/<game>:html5    --userversion 1.2.3
butler status <user>/<game>       # processing state of each channel
```

`butler push` takes a folder (or a zip); push the unpacked package, not
the `.tar.gz` (the job does the same). Pushing the same channel again
replaces that platform's build. `--dry-run` shows what would be sent.

## macOS signing and notarization (optional, later)

The workflow signs the bundle ad hoc (`codesign --sign -`), which lets it
run on Apple silicon but makes macOS warn about an unidentified developer
on first open (right-click, Open). To remove the warning, the bundle
needs a Developer ID Application certificate (Apple Developer Program)
and notarization (`xcrun notarytool submit ... --wait`, then
`xcrun stapler staple GateQuest.app`), added to the `build-macos` job with
the certificate and an App Store Connect API key as secrets. Windows has
the same situation with SmartScreen until the executable is signed with
a code-signing certificate.

## Steam

Not integrated. What Steamworks needs, as a checklist:

- [ ] Steamworks partner account (Steam Direct fee, per app), tax and
      bank forms, and identity verification.
- [ ] An **App ID** for the game (and a separate App ID for a demo or
      playtest, if wanted).
- [ ] **Depots**: one per platform, e.g. Windows (x86_64), macOS
      (universal), Linux (x86_64). The packages from the release workflow
      are the depot contents as they are: the executable, `assets/` and
      `licenses/` (for macOS, the `GateQuest.app` bundle).
- [ ] **Launch options** per depot: `gate_quest.exe`, `GateQuest.app`,
      `gate_quest`; working directory the depot root (the game finds its
      assets beside the executable, or in the bundle).
- [ ] Upload with **SteamPipe** (`steamcmd` with an `app_build` VDF that
      lists the depots), to a beta branch first, then set live. A
      workflow job could do this with a builder account's credentials as
      secrets; not written.
- [ ] **Store page**: the capsules, screenshots and text from
      [images.md](images.md) and [descriptions.md](descriptions.md); the
      content survey; system requirements; supported languages (English).
- [ ] **Cloud saves (optional)**: Steam Auto-Cloud can sync the save
      folder with no code: root `%APPDATA%\GateQuest` (Windows),
      `~/Library/Application Support/GateQuest` (macOS),
      `~/.local/share/gatequest` (Linux), pattern `*`, recursive.
- [ ] **Steam Deck**: keyboard and mouse only, so expect "Unsupported" or
      "Playable" with a community layout; no gamepad input today (Bevy is
      built without gilrs).
- [ ] **SDK integration**: only needed for achievements, stats, overlay
      callbacks, or Steam Input. Not needed to sell the game. If
      achievements are wanted (e.g. one per level of the road, one per
      challenge), add the Steamworks SDK behind a cargo feature (a
      `steamworks` crate) built only for the Steam packages; the itch.io and
      web builds stay without it.
- [ ] Review: Valve reviews the store page and a build before release
      (allow a few days each).
