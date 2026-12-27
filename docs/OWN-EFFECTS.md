# Make your own

You learn this fastest by changing something that works. Open Studio, change a number, press Ctrl+S and listen.

## 1. A first voice

Open `Voices.luau`, go to the end, and add this above `return Voices`:

```luau
--[[
@name Tiny robot
@description My first voice
@category Mine
@icon robot
]]
Voices[41] = function(Stream)
	Stream = Engine.Pitch(Stream, { Semitones = 7 })
	Stream = Engine.Robot(Stream, { Pitch = 180, Mix = 0.6 })
	return Stream
end
```

`Stream` is the sound of your voice. Each line takes it, changes it, and puts the result back. The last line must `return` it. The number in `Voices[41]` must be free.

## 2. Let Studio write it for you

Select a word such as `Stream` and click an effect in the list on the right. `Stream` becomes `Engine.Echo(Stream, { ... })` with all settings filled in. The new text stays selected, so the next click wraps it again.

If nothing is selected, the effect is added on a new line.

## 3. Mix several versions

Many good voices are made of layers. This one is a deep voice with a whisper on top:

```luau
Voices[42] = function(Stream)
	local Deep = Engine.VoiceShift(Stream, { Pitch = -7, Formant = -4 })
	local Air = Engine.Whisper(Stream, { Amount = 1 })
	return Engine.Reverb(Deep + Air * 0.4, { Size = 0.6, Mix = 0.2 })
end
```

`A + B` mixes two sounds. `A * 0.4` makes a sound quieter.

## 4. The order that usually works

1. Clean: `HighPass`, `Gate`
2. Change the voice: `VoiceShift`, `Robot`, `Whisper`
3. Make it dirty: `Overdrive`, `Bitcrush`
4. Shape the tone: `Equalizer`, `LowPass`
5. Even out the volume: `Compressor`, `Limiter`
6. Add a room: `Echo`, `Reverb`

Reverb before distortion sounds messy. Pitch after reverb also shifts the room.

## 5. React to what happens

```luau
Voices[43] = function(Stream)
	-- Shouting turns you into a monster.
	if Engine.Loudness(Stream) > -14 then
		return Engine.VoiceShift(Stream, { Pitch = -9, Formant = -5 })
	end
	return Stream
end
```

`Engine.PitchOf`, `Engine.IsSpeaking`, `Engine.Spectrum` and `Engine.Time` are also useful here.

## 6. Write an effect from zero

`Engine.Extract` gives you the numbers behind the sound: 48000 per second, each between -1 and 1. `Engine.Rebuild` turns them back into sound.

Your function runs again for every block. Anything it should remember goes into `Engine.Memory`. If you forget that, you hear a click at every block.

```luau
Voices[44] = function(Stream)
	local Memory = Engine.Memory(Stream)
	Memory.Wave = Memory.Wave or Osc.new("Sine")
	Memory.Echo = Memory.Echo or Ring.new(48000)

	local Info = Engine.Extract(Stream)
	for i, Sample in Info.Samples do
		-- The delay time swings, so the echo bends up and down.
		local Delay = 9000 + 400 * Memory.Wave:Next(0.7)
		local Echo = Memory.Echo:Read(Delay)
		Memory.Echo:Push(Sample + Echo * 0.5)
		Info.Samples[i] = Signal.SoftClip(Sample + Echo * 0.6)
	end
	return Engine.Rebuild(Info)
end
```

Things to keep in mind:

- Keep the loop short. It runs 48000 times per second.
- Make tables and objects once and keep them in `Memory`, not inside the loop.
- Use `Smooth` when a setting changes. A sudden jump is a click.
- Keep feedback below 1, or the sound grows until the limiter stops it.

## 7. Sounds

A sound has five sliders: volume, speed, pitch, left and right, and backwards. Every other effect goes into its function. Right-click the sound, choose **Open in Studio** and click an effect in the list:

```luau
Sounds[20] = function(File)
	return Engine.BassBoost(File, { Amount = 0.8 })
end
```

Some to try: `BassBoost`, `Rattle`, `Maximizer`, `Pump`, `Scratch`, `PowerCut`, `Bounce`, `Canyon`, `Strings` and `VocalCut`. The Guide has a button to hear each one.

Functions in `Sounds.luau` run once and get the whole file. That allows things live voices can't do:

```luau
Sounds[21] = function(File)
	local Slow = Engine.Stretch(File, 1.6)
	local Back = Engine.Reverse(Slow)
	return Engine.Join(Slow, Back)
end
```

## 8. Share it

Put a voice in its own file and send it to a friend. They drop it on the Voice Changer.

```luau
--[[
@name Tiny robot
@author You
]]
return function(Stream)
	return Engine.Robot(Engine.Pitch(Stream, 7))
end
```

## 9. Change how everything is mixed

`Main.luau` is the only place that sees voices, sounds and speech together. For example, put a voice on the whole soundboard:

```luau
local Board = Service:ApplyVoices(Service.Sounds:Read(), { 8 })
```

Or make sounds quieter while you talk:

```luau
Board = Engine.Duck(Board, Voice, 0.7)
```
