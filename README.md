# Voxshift

A voice changer and soundboard you program in Luau. Written in Rust. The voices are maths, not AI. Text to Speech can use Piper, a small AI that runs on your own PC. It also speaks with the old Microsoft SAPI4 voices Sam, Mike and Mary. The internet is only used for the sound catalog, for downloading voices and to look for updates.

## Install

Get the newest file from the [Releases page](https://github.com/GplateGummy/Voxshift/releases/latest).

| System | File | The first time you open it |
|---|---|---|
| Windows 10 and 11 | `Voxshift-Setup.exe` | If Windows says "Windows protected your PC", click **More info**, then **Run anyway** |
| macOS 11 or newer, Intel and Apple chips | `Voxshift-macOS.dmg` | Drag Voxshift into Applications and open it. If macOS blocks it, go to System Settings, Privacy & Security, and click **Open Anyway** |
| Linux with X11 or XWayland, 64-bit | `Voxshift-Linux.AppImage` | Right-click it, Properties, allow it to run. Or `chmod +x Voxshift-Linux.AppImage` |

The warnings come because Voxshift isn't signed with a paid certificate. The Windows installer needs no administrator, and you choose if you want a desktop shortcut.

To let others hear you, you also need a virtual cable. The Windows installer asks you to get VB-CABLE and links to it. On a Mac, Voxshift asks for BlackHole when you open it. Neither is installed by itself.

**Updates:** Voxshift looks for a new version when it starts, and asks before it installs one. Choose **Don't ask again** if you don't want that. You can always update by hand in Settings, Updates.

**Uninstall:** in Voxshift, open Settings, About, and press **Uninstall**. On Windows, it is also in the list of installed apps. This removes the app, its settings and the voices it downloaded. Your projects always stay.

## Start

1. Open Voxshift.
2. Click **Start now**. You get 40 voices and 15 sounds.
3. No microphone? Nothing to set up. Soundboard and Text to Speech work without one.

## Let other people hear it

Voxshift needs a virtual cable to act as a microphone in other apps. VB-CABLE for Windows is free.

1. Get it from https://vb-audio.com/Cable/ and extract the zip.
2. Right-click `VBCABLE_Setup_x64.exe` (not `VBCABLE_Setup.exe`), choose **Run as administrator**, then restart your PC.
3. In Discord, OBS or your game, choose **CABLE Output** as the microphone.

**On a Mac**, use [BlackHole 2ch](https://existential.audio/blackhole/) (free if you choose "I can't afford to donate" on its page) and choose **BlackHole 2ch** as the microphone. **On Linux** you need nothing: Voxshift makes a microphone called **Voxshift** while it is open.

Voxshift finds the cable by itself. In Discord, also turn off noise suppression (Krisp), or it will remove your sounds.

## The tabs

| Tab | What it does |
|---|---|
| Studio | Edit the Luau files. Ctrl+S makes changes live at once. |
| Voice Changer | Click a voice to use it. Click **+** on another to stack it. Drag to change the order. |
| Soundboard | Your sounds, in groups that open like folders. The round button plays a sound. Click the tile for its settings. Drop MP3 files on the window to add them. |
| Beats | Cut your sounds into pieces and make a beat with them. Record it as an MP3. |
| Catalog | Search sounds online and add them with one click. |
| Text to Speech | Type and press Enter. Click the voice name to get realistic Piper voices. About 90 sliders change how it sounds. Save any message as an MP3. |
| Guide | Everything explained, and every effect with a **Hear it** button. |
| Settings | Devices, hotkeys, themes, sidebar side and more. |

Right-click a voice or a sound for more actions.

## Coming from an older version

Just open your old project. All your sounds are in the group **Default**. Text to Speech no longer has a script: its sliders are built in. Your old one is kept as `TTS.backup.luau`, but Voxshift doesn't use it any more.

If you see **Update them** in the Soundboard or Voice Changer, press it to get the new sounds and voices. What you changed or added stays.

## The PowerShell command

Turn it on once in Settings, Project, then open a new PowerShell.

```powershell
voxshift init          # new project in this folder
voxshift open          # open it in the app
voxshift check         # look for mistakes
voxshift import a.mp3 a.luau robot.luau
voxshift help          # everything else
```

## More

- [BUILDING.md](BUILDING.md): build it yourself, and how GitHub builds it
- [docs/START.md](docs/START.md): how it all works
- [docs/SOUNDS.md](docs/SOUNDS.md): soundboard, catalog and all sound tags
- [docs/BEATS.md](docs/BEATS.md): make beats out of your sounds
- [docs/SPEECH.md](docs/SPEECH.md): Text to Speech, Piper and SAPI4 voices
- [docs/OWN-EFFECTS.md](docs/OWN-EFFECTS.md): make your own effects, step by step
- [docs/LUAU.md](docs/LUAU.md): how to write voices, sounds and Main
- [docs/EFFECTS.md](docs/EFFECTS.md): every Engine function
- [docs/COLOURS.md](docs/COLOURS.md): the colour plan

## Licences

- Fonts, icons and libraries are free to use. The list is in Settings, About.
- Piper needs to know how words are pronounced. That data comes from eSpeak NG, which uses the GPL 3 licence. It asks for the source code to be public, like it is in this repo.
- Each Piper voice has its own licence. It is on the voice's page.
- The SAPI4 engine in `src/sapi` is a Rust version of OpenSAPI4 by phyce, which uses the MIT licence. The text is in `src/sapi/LICENCE.txt`. The recorded voices belong to Microsoft and are not part of Voxshift.
- The 15 starter sounds are CC0 recordings from Freesound, taken from the ESC-50 collection. Names and links are in `assets/sounds/CREDITS.md`.
- MP3 files are written with shine-rs, which uses the LGPL 2 licence.
- Sounds from the catalog belong to whoever made them.
