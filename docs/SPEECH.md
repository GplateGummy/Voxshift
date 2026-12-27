# Text to Speech

Type, press Enter, and everyone hears it. Shift+Enter makes a new line.

## Which voices there are

| Kind | Sound | Where it comes from |
|---|---|---|
| Piper | Like a real person | Downloaded once, then runs on your PC |
| Microsoft SAPI4 | The classic Sam, Mike and Mary | Downloaded once (8 MB), then runs on your PC |
| Windows | Fine | Already on your PC |
| Vox | Like an old robot | Built into Voxshift |

Piper is a small speech AI. It is the only AI in Voxshift, and it never sends anything away. Voxshift has its own Piper player written in Rust, so you don't install Python or anything else.

## Getting a Piper voice

**From the list.** Click the voice name, then **Get more voices**. Press the play button to hear a sample. Press **Download**, then **Use**. The list comes from https://huggingface.co/rhasspy/piper-voices.

**From your PC.** Click **Add from this PC** and choose one or more `.onnx` files. Hold Ctrl or Shift to pick several. Voxshift copies them into its own Piper voices, so you can delete or move the originals. Each voice's settings file must be next to it and have the same name, for example `my-voice.onnx` and `my-voice.onnx.json`. Voices from the Piper website are recognised by their file name: `en_GB-semaine-medium.onnx` shows up as Semaine, and the online list knows that you have it.

All your projects share the same voices. They are in `%APPDATA%\Voxshift\piper`.

## Microsoft SAPI4: Sam, Mike and Mary

These are the voices of old Windows versions. There are 19: Sam, Mike and Mary, and their variants such as RoboSoft One, Mary in Space and Male Whisper.

Click the voice name and press **Download** under **Microsoft SAPI4**. If you already have the file `opensapi4-voices-v0.1.0.zip`, use **Add from this PC** instead. Voxshift checks every file before it uses it. To remove the voices, right-click one of them.

The speech engine is rewritten in Rust and is part of Voxshift. The recorded voices belong to Microsoft, so they come from https://github.com/phyce/OpenSAPI4 when you ask for them.

### Tags

You can change the voice in the middle of a text. A tag starts and ends with `\`.

| Tag | What it does |
|---|---|
| `\Pau=500\` | Waits 500 milliseconds |
| `\Spd=250\` | Talks at 250 words a minute from here |
| `\Pit=150\` | Changes the pitch to 150 Hz |
| `\Vol=30000\` | Changes the volume, from 0 to 65535 |
| `\Emp\` | Stresses the next word |
| `\Chr="Whisper"\` | Whispers |
| `\Chr="Monotone"\` | Talks on one note |
| `\Chr="Normal"\` | Back to the normal voice |
| `\Rst\` | Puts speed, pitch and volume back |

Example: `I have a secret. \Chr="Whisper"\ I like \Pau=600\ \Chr="Normal"\ \Emp\pizza!`

Speed and pitch must be in the range of the voice's sliders. Other values are ignored. If you want to say a `\`, type it twice.

## Quality of Piper voices

| Quality | Size | Good to know |
|---|---|---|
| x_low, low | about 20 to 60 MB | Fast, a bit dull |
| medium | about 60 MB | The best choice for most people |
| high | about 110 MB | Clearest, but takes longer to start |

## Settings of the voice

The sliders in the box with your text belong to the voice itself, so every kind of voice has different ones. They are remembered for each voice.

| Kind | Settings |
|---|---|
| Piper | Talking speed, Lively, Rhythm, Pause, Take. Some voices hold several people, then there is also Person |
| Microsoft SAPI4 | Talking speed, Voice pitch, Voice volume, Style, Speak carefully, As an address, Use tags |
| Windows | Talking speed, Voice pitch, Voice volume, Short ending, Short pauses |
| Vox | Talking speed, Voice pitch, Mouth size, Melody, Pauses, Air, Rough, Sharp S |

Rest the mouse on a setting to read what it does.

## How it sounds

These sliders are added by Voxshift after the voice has spoken, so they work with every voice.

| Part | Sliders |
|---|---|
| Voice | Speed, Slowed or sped up, Pitch, Body size, Deep layer, High layer, Chord, Growl, Creaky, Whisper, Breath, Crowd |
| Robots and machines | Robot, Talking synth, Auto-Tune, Alien, Talking guitar, 8-bit, Glitches |
| Bass and loudness | Bass boost, Car rattle, Louder, Blown speaker, Punch, Short and dry, Pumping |
| Tone | Bass, Middle, Treble, Sparkle, Warmth, Remove bass, Remove treble, Behind a wall, Underwater, In a pipe, Auto-wah, Filter sweep, Remove the singer |
| Dirt | Distortion, Tube amp, Fuzz, Broken glass, Broken file, Bad MP3, Bad connection |
| Old machines | Phone call, Far-away radio, Megaphone, Cheap toy, Intercom, Lo-fi, Old record, Worn tape, Hiss, Electric hum |
| Movement | Pitch wobble, Volume wobble, Chopped, Chorus, Jet plane, Phaser, Endless rise, Spinning speaker, DJ scratch, Power cut, Broken pitch |
| Space | Echo, Left and right echo, Bouncing ball, Canyon, Room, Spring, Heaven, Cloud, Ghost, Ringing strings, Wider, Doubled, Around your head, Side to side, Far away, Wind, Left or right |
| Level and cut | Clear speech, Even loudness, Stutter, Reversed pieces, Backwards, Volume |

Move one, press **Listen** to hear it alone, or **Say it** so everyone hears it. You can also click the number and type. Double-click a slider to put it back. They work one after the other, in the order you see.

## Voices on top

This adds voices from the Voice Changer to the speech. Choose **My mix** to use what is switched on there, or **Choose** to pick voices only for speech.

## Messages you said before

Every message stays in the list until you close Voxshift. For each one you can:

- press play to say it again, the way it was
- **Download** it as an MP3
- **Add to Soundboard**, so it becomes a tile that you can give a key

The finished MP3 of your last 3 messages is kept for 3 minutes. For older ones Voxshift keeps the settings instead: text, voice, sliders and voices on top, all copied at the moment you said it. When you download it, the message is made again from those. So it doesn't matter if you moved the sliders in the meantime. Piper and Vox voices come out exactly the same. Windows voices are made by Windows, so tiny differences are possible.

This stops working if you delete the Piper voice that said it.
