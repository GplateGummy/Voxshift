# How Voxshift works

Voxshift takes three kinds of sound, changes them, and sends the result to two places.

```
your microphone ──► voices ─────────┐
soundboard ───────► sound effects ──┼──► headphones (you)
text to speech ───► speech sliders ─┘──► virtual mic (other people)
```

Voices and sound effects are small Luau scripts that you can change. A project is just a folder with those scripts and your sound files in it.

## The tabs

| Tab | What it is for |
|---|---|
| Studio | Edit the scripts. Ctrl+S makes changes live at once. |
| Voice Changer | Pick voices for your microphone. Several voices can work together. |
| Soundboard | Play sounds and give each one its own settings. |
| Beats | Make beats out of your sounds. |
| Catalog | Find sounds online and add them with one click. |
| Text to Speech | Type something and let a voice say it. |
| Guide | You are reading it. |
| Settings | Devices, hotkeys, themes and more. |

## Voices

Click a voice to use it. Click **+** on another one to add it on top. Your mix is on the right. The voice at the top works first, and the next one changes its result. Drag them to change the order, because the order matters: an echo followed by a robot is not the same as a robot followed by an echo.

## No microphone

Nothing to set up. The soundboard and Text to Speech work without one. You can even use the voices, because they can also be put on sounds and speech.

## Let other people hear it

Voxshift needs a virtual cable to act as a microphone in other apps. VB-CABLE is free.

1. Get it from https://vb-audio.com/Cable/ and extract the zip.
2. Right-click `VBCABLE_Setup_x64.exe` (not `VBCABLE_Setup.exe`), choose **Run as administrator**, then restart your PC.
3. In Discord, OBS or your game, choose **CABLE Output** as the microphone.

On a Mac, get [BlackHole 2ch](https://existential.audio/blackhole/) instead and choose **BlackHole 2ch** as the microphone. On Linux you need nothing: choose **Voxshift**.

In Discord, also turn off noise suppression (Krisp). It thinks your sounds are noise and removes them.

## The bar at the bottom

From left to right: microphone on or off, voice changer on or off, hear yourself, and stop everything. On the right you see what you hear and what others hear. Drag to change the volume, or click the number and type it. The button on the side of each one mutes it. Press it again and the old volume is back.

## Sliders

Every slider has a box with its number. Click it, type, and press Enter. Double-click a slider to put it back to normal. After you click a slider, the arrow keys move it.

## What happens to a sound, step by step

1. You press a tile or a hotkey.
2. The file is read and its settings are used: start and end, reverse, speed and pitch.
3. The sound's own Luau function runs once and gives back new audio.
4. While it plays, volume, left and right, fades and voices are added live.
5. It is mixed with your voice and sent to your headphones and the virtual mic.

## How your voice is kept fast

Live audio comes in small blocks, about 100 per second. Each block goes through your scripts before the next one arrives. Luau only says what should happen. The heavy maths is done in Rust. Settings, **Devices**, shows how late your voice arrives. Choose **Fast** for less delay, or **Safe** if it crackles.

## What uses the internet

Only three things, and only when you ask for them: the Catalog, the list of Piper voices, and the download of the SAPI4 voices. Your voice, your scripts and what you type never leave your PC.
