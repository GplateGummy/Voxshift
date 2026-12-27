# Build Voxshift

GitHub builds Voxshift for you, so you don't need Rust. To just use it, install it from the [Releases page](https://github.com/GplateGummy/Voxshift/releases/latest). Changing voices and sounds in Luau never needs a build.

## How GitHub does it

Every push to `main` starts `.github/workflows/build.yml`. You can watch it in the **Actions** tab.

1. It runs all tests.
2. It builds the Windows installer, the Mac app and the Linux AppImage.
3. It installs Voxshift on a real Windows and starts it. If it crashes, nothing is released.
4. It puts the files on the Releases page as a new version.

It always uses the same Rust version. The number is at the top of `build.yml`, and the reason is next to it.

Voxshift sees the new release and asks its users if they want it. The question shows your commit messages, so write them for people who use the app.

The version is made of the first two numbers in `Cargo.toml` and the number of the build: `0.6.0` and build 12 make `0.6.12`. For a big change, raise `0.6.0` to `0.7.0`.

If a test fails, nothing is released. Pull requests are tested and built, but not released.

| File | What it makes |
|---|---|
| `packaging/windows.nsi` | The Windows installer |
| `packaging/macos.sh` | The Mac app and its disk image |
| `packaging/linux.sh` | The AppImage |
| `packaging/voxshift.metainfo.xml` | Tells Linux app stores what Voxshift is |
| `src/update.rs` | Looks for updates and installs them |

# Build it on your own PC

You only need this to try out changes in the Rust code. These steps are for Windows. On a Mac, run `xcode-select --install`, on Linux install `libasound2-dev` and `pkg-config`. Then get Rust from https://rustup.rs and go on with step 4.

You need about 8 GB of free disk space and Windows 10 or 11 (64-bit).

## 1. Open PowerShell

Press the Windows key, type `powershell` and press Enter.

## 2. Install the C++ build tools

Rust needs Microsoft's linker, and the Luau engine inside Voxshift is C++. Paste this and press Enter:

```powershell
winget install --id Microsoft.VisualStudio.2022.BuildTools --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
```

Windows asks for permission. Click Yes. It downloads several GB, so this is the slow step.

**Already have Visual Studio?** Open "Visual Studio Installer", click Modify, tick **Desktop development with C++**, and install. Then skip the command above.

**No winget?** Download "Build Tools for Visual Studio" from https://visualstudio.microsoft.com/visual-cpp-build-tools/, run it, and tick **Desktop development with C++**.

## 3. Install Rust

```powershell
winget install --id Rustlang.Rustup
```

**No winget?** Download `rustup-init.exe` from https://rustup.rs, run it and press Enter to accept the defaults.

Now **close PowerShell and open a new one**. The old window doesn't know about Rust yet. Check that it works:

```powershell
rustc --version
cargo --version
```

Both should print a version number. Voxshift needs Rust 1.85 or newer. If yours is older, run `rustup update`.

## 4. Build

```powershell
cd "C:\path\to\Voxshift"
cargo build --release
```

The first build downloads all libraries and compiles them, which takes several minutes. Later builds only redo what changed. When it says `Finished`, you have:

```
target\release\voxshift-app.exe    the app window
target\release\voxshift.exe        the PowerShell command
```

Easier: double-click **build.bat**. It does the same and copies both files into a new `app` folder.

## 5. Run it

```powershell
.\target\release\voxshift-app.exe
```

While working on the code, this builds and starts it in one go:

```powershell
cargo run --release
```

## 6. Turn on the `voxshift` command

```powershell
.\target\release\voxshift.exe setup
```

Open a new PowerShell. Now `voxshift init` works in any folder. To undo it, run `voxshift setup --undo`.

## Tests

```powershell
cargo test
```

This checks every effect, all 40 voices, every example in the guide, the `require` rules, importing, pictures in audio files, and playing sounds without a microphone.

## If something goes wrong

| Message | What to do |
|---|---|
| `cargo` is not recognized | Open a new PowerShell window. If it still fails, repeat step 3. |
| `linker link.exe not found` | The C++ tools are missing. Repeat step 2 and make sure **Desktop development with C++** is ticked, then restart the PC. |
| `cl.exe` failed, or missing `windows.h` | The Windows SDK is missing. In Visual Studio Installer, click Modify and tick a Windows 11 SDK. |
| Access is denied, for `voxshift-app.exe` | Voxshift is still open. Close it and build again. |
| The app icon was not added | Only the icon is missing. Everything else works. Installing the Windows SDK fixes it. |
| Strange errors after an update | Run `cargo clean`, then build again. |

## Where the code is

```
src/dsp/        every audio effect. registry.rs is the list of them
src/script/     Luau: running it, reading the @name comments, default.project.json
src/engine/     live audio: microphone, headphones, virtual cable, sounds
src/tts/        speech: Piper (piper.rs), Windows voices and the built-in synth
src/piper_store.rs  finding, downloading and storing Piper voices
src/catalog.rs  the sites in the Catalog tab
src/art.rs      pictures inside audio files
src/sound_opts.rs   the settings of one sound, such as @loop
src/speech_fx.rs    the speech sliders
src/beats.rs    the Beats tab: tracks, cuts and saving
src/mp3.rs      writes MP3 files
src/hotkeys.rs  hotkeys. keys_os.rs is the part for macOS and Linux
assets/sounds/  the sounds of a new project
src/ui/         the window. theme.rs holds all colours
docs/           the guide. The app shows these same files
src/bin/        the two programs
templates/      the Luau files that `voxshift init` creates
tests/          automatic checks
```

**Adding an effect:** write a struct with a `run` function in one of the files in `src/dsp`, then add one line to `src/dsp/registry.rs`. It then shows up in `Engine`, in Studio's effect list, in the Guide and in autocomplete by itself.

**Adding a site to the catalog:** add a name to `Source` in `src/catalog.rs`, then turn the site's answer into `Item`s, like `myinstants` does.

**Adding a theme:** add a palette in `src/ui/theme.rs`, a name in `ThemeName` in `src/config.rs`, and an entry in `THEMES`.
