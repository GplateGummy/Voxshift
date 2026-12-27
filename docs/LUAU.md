# Writing Luau for Voxshift

This is real Luau, the official engine by Roblox. Your script never touches raw audio unless you want to. It passes around small handles, and Rust does the heavy work. That is why it can run live.

## Files

`voxshift init` creates this:

```
default.project.json    where the files are
src/Main.luau           decides what happens to all audio
src/Voices.luau         voices for your microphone
src/Sounds.luau         the soundboard
audio/                  sound files
types/                  autocomplete for VS Code (luau-lsp)
```

You can edit them in Studio or in any editor. Voxshift reloads when you save. If there is a mistake, the last working version keeps running.

## Main

Main must require both modules, each exactly once:

```luau
local Voices = require("./Voices", "Voices")
local Sounds = require("./Sounds", "Sounds")
```

The first argument is the path and the second is the type. The path must lead to the same file as in `default.project.json`. A missing, extra or repeated module is an error. Voices and Sounds can't require anything, so they can't reach each other. Only Main sees both.

| Function | When it runs |
|---|---|
| `Main.Process()` | About 100 times per second, for live audio. Required. |
| `Main.OnSound(Index, File)` | Once, when a sound starts. Return the audio to play. |

Inside `Process` you use `Service`:

```luau
Service.Input:Read()                 -- your microphone, silent if you have none
Service.Sounds:Read()                -- the soundboard
Service.TTS:Read()                   -- speech
Service.Output:Write(Stream)         -- to headphones and the virtual mic
Service.Output.Headphones:Write(S)   -- only you
Service.Output.VirtualMic:Write(S)   -- only others
```

`Service:ApplyVoices(Audio, { 8, 12 })` runs voices on any audio, for example on the soundboard.

`Engine.SelectedVoices` is a list of the voices picked in the app, first to last. The app only gives you the list. Main decides what to do with it.

`OnSound` runs on its own thread, so a long effect never makes your voice stutter. Because of that it doesn't share variables with `Process`.

## Voices

```luau
--[[
@name Low Quality Mic
@description Sounds like a broken headset
@category Broken gear
@icon microphone-slash
]]
Voices[41] = function(Stream)
	Stream = Engine.HighPass(Stream, 400)
	return Engine.Bitcrush(Stream, { Bits = 6, Rate = 8000 })
end
```

- The number is the key. The name is only a label, so two voices may share a name.
- Don't use the same number twice. Luau would keep only the last one, and Voxshift warns you.
- `@name = X`, `@name : "X"` and `--@name X` all work.
- Tags: `@name`, `@description`, `@category`, `@icon` (a name from phosphoricons.com, or the path of a picture such as `audio/icons/cat.png`), `@hotkey` (like `Ctrl+1`), `@author`.

These all do the same thing:

```luau
Engine.Pitch(Stream, { Semitones = 5 })
Engine.Pitch(Stream, 5)
Stream:Pitch(5)
```

You can also write `A + B` to mix and `A * 0.5` to change the volume.

## Sounds

Same idea, but the function runs **once** and gets the whole file. That allows `Engine.Speed`, `Engine.Stretch`, `Engine.Reverse` and the other functions under "Sounds only".

```luau
--[[
@name Slow cat
@file audio/cat.mp3
@volume 80%
]]
Sounds[11] = function(File)
	return Engine.Speed(File, 0.5)
end
```

Files can be mp3, wav, ogg, flac, m4a or aac. Loop, speed, fades and the other settings are tags too. [SOUNDS.md](SOUNDS.md) has the list.

## Libraries

You can use these everywhere, without `require`.

From Luau: `math`, `table`, `string`, `bit32`, `buffer`, `utf8`, `coroutine`, `vector` and the time functions of `os`. There is no `io`, so a script that you import can't read your files.

From Voxshift:

| Library | What it does |
|---|---|
| `Signal` | Maths for single samples: `Db`, `ToDb`, `Lerp`, `Map`, `Smoothstep`, `Clip`, `SoftClip`, `Fold`, `Seconds`, `Ms` |
| `Osc` | A wave: `Osc.new("Saw"):Next(Hz)` |
| `Filter` | `Filter.new("LowPass", 800):Next(Sample)`. Also HighPass, BandPass, Notch and Peak |
| `Envelope` | Follows loudness: `Envelope.new(5, 80):Next(Sample)` |
| `Smooth` | Glides to a value: `Smooth.new(20):Next(Target)` |
| `Ring` | A delay line: `Push(Sample)` and `Read(Delay)` |
| `Random` | Random numbers that repeat with the same seed |
| `Music` | Notes, scales and chords: `Hz("A4")`, `Note(440)`, `Chord("C4", "Minor")`, `Snap(Hz, "D", "Minor")`, `Beats(120)` |
| `Tables` | `Copy`, `DeepCopy`, `Map`, `Filter`, `Reduce`, `Keys`, `Values`, `Count`, `Merge`, `Reverse`, `Slice`, `Shuffle`, `Pick`, `Contains`, `Range`, `Sum`, `Average` |
| `Strings` | `Trim`, `StartsWith`, `EndsWith`, `Contains`, `Title` |
| `Timer` | `Timer.new(2):Ready()` is true once every 2 seconds |
| `Json` | `Encode` and `Decode` |

## Your own effects

`Engine.Extract` gives you the real numbers and `Engine.Rebuild` turns them back into audio. `Engine.Memory` is a table that is kept between blocks. [OWN-EFFECTS.md](OWN-EFFECTS.md) explains it step by step.

```luau
Voices[45] = function(Stream)
	local Memory = Engine.Memory(Stream)
	Memory.Soft = Memory.Soft or Filter.new("LowPass", 900)
	local Info = Engine.Extract(Stream)
	for i, Sample in Info.Samples do
		Info.Samples[i] = Memory.Soft:Next(Sample)
	end
	return Engine.Rebuild(Info)
end
```

`Info.Right` exists when the audio is stereo.

## Importing

**A voice** is a file that returns one function, or a table of functions:

```luau
--[[
@name Robot
@description Beep
]]
return function(Stream)
	return Engine.Robot(Stream)
end
```

Voxshift gives it the next free number and adds it to Voices.luau. Helper code above the `return` comes along.

**A sound** is an audio file, with or without a script. The script must return exactly one function. Files with the same name (`shrek.mp3` and `shrek.luau`) are matched for you. Others you match by hand in the window that opens.

## When something breaks

- Studio marks the line in red and explains it in Output. Click the message to jump there.
- If a voice crashes while you talk, your voice is muted, so nobody hears your real voice by accident. Sounds keep working.
- A script stuck in an endless loop is stopped.
- `voxshift check` runs everything once with test audio.
