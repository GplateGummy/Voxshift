--[[
	Every voice in Voxshift. The comment above each function holds what the app
	shows: its name, its description, its group and its icon.

	A voice gets a small block of live audio, changes it and returns it. This
	happens about 100 times per second. Voices work on their own and can't
	reach Sounds or TTS; only Main can use all of them together.

	Icon names come from https://phosphoricons.com
]]

local Voices = {}

--[[
@name Deep Voice
@description A few steps lower, still natural
@category Pitch
@icon arrow-fat-line-down
]]
Voices[1] = function(Stream)
	Stream = Engine.VoiceShift(Stream, { Pitch = -5, Formant = -3 })
	return Engine.LowShelf(Stream, { Frequency = 160, Gain = 3 })
end

--[[
@name Giant
@description Huge chest, slow and heavy
@category Pitch
@icon mountains
]]
Voices[2] = function(Stream)
	Stream = Engine.VoiceShift(Stream, { Pitch = -8, Formant = -8 })
	Stream = Engine.LowShelf(Stream, { Frequency = 140, Gain = 6 })
	return Engine.Reverb(Stream, { Size = 0.45, Damping = 0.7, Mix = 0.2 })
end

--[[
@name Chipmunk
@description Small, fast and squeaky
@category Pitch
@icon acorn
]]
Voices[3] = function(Stream)
	return Engine.VoiceShift(Stream, { Pitch = 10, Formant = 7 })
end

--[[
@name Kid
@description Sounds about eight years old
@category Pitch
@icon balloon
]]
Voices[4] = function(Stream)
	Stream = Engine.VoiceShift(Stream, { Pitch = 6, Formant = 4 })
	return Engine.HighPass(Stream, 160)
end

--[[
@name Feminine
@description Higher and lighter. Works best from a low voice
@category Pitch
@icon flower
]]
Voices[5] = function(Stream)
	Stream = Engine.VoiceShift(Stream, { Pitch = 6, Formant = 2.6 })
	Stream = Engine.HighPass(Stream, 140)
	return Engine.HighShelf(Stream, { Frequency = 4500, Gain = 2.5 })
end

--[[
@name Masculine
@description Lower and fuller. Works best from a high voice
@category Pitch
@icon barbell
]]
Voices[6] = function(Stream)
	Stream = Engine.VoiceShift(Stream, { Pitch = -6, Formant = -2.6 })
	return Engine.Equalizer(Stream, { Low = 3, HighMid = -1.5 })
end

--[[
@name Helium
@description Your normal melody with a balloon full of helium
@category Pitch
@icon wind
]]
Voices[7] = function(Stream)
	return Engine.Formant(Stream, 9)
end

--[[
@name Robot
@description The classic flat robot
@category Robots
@icon robot
]]
Voices[8] = function(Stream)
	Stream = Engine.Robot(Stream, { Pitch = 105 })
	return Engine.Comb(Stream, { Frequency = 210, Feedback = 0.45, Mix = 0.3 })
end

--[[
@name Android
@description A synth chord that talks
@category Robots
@icon cpu
]]
Voices[9] = function(Stream)
	Stream = Engine.Vocoder(Stream, { Pitch = 98, Chord = "Minor", Wave = "Saw", Noise = 0.12 })
	return Engine.Chorus(Stream, { Rate = 0.4, Mix = 0.35 })
end

--[[
@name Broken Robot
@description Needs an update
@category Robots
@icon warning-octagon
]]
Voices[10] = function(Stream)
	Stream = Engine.Robot(Stream, { Pitch = 82 })
	Stream = Engine.Glitch(Stream, { Chance = 0.35, Length = 0.11 })
	return Engine.Bitcrush(Stream, { Bits = 6, Rate = 9000 })
end

--[[
@name Talking Synth
@description A keyboard that follows your melody
@category Robots
@icon piano-keys
]]
Voices[11] = function(Stream)
	return Engine.Vocoder(Stream, { Pitch = 140, Follow = true, Chord = "Octave", Wave = "Square", Noise = 0.08 })
end

--[[
@name Auto-Tune
@description Hard tuning, straight to the chorus
@category Robots
@icon microphone-stage
]]
Voices[12] = function(Stream)
	Stream = Engine.AutoTune(Stream, { Key = "C", Scale = "Minor", Speed = 1 })
	Stream = Engine.Compressor(Stream, { Threshold = -22, Ratio = 4, Makeup = 4 })
	return Engine.Reverb(Stream, { Size = 0.4, Mix = 0.18 })
end

--[[
@name Arcade
@description Trapped in an 8-bit machine
@category Robots
@icon game-controller
]]
Voices[13] = function(Stream)
	Stream = Engine.Compressor(Stream, { Threshold = -28, Ratio = 6, Makeup = 9 })
	return Engine.Bitcrush(Stream, { Bits = 4, Rate = 7000 })
end

--[[
@name Demon
@description Two low voices speaking as one
@category Creatures
@icon fire
]]
Voices[14] = function(Stream)
	local High = Engine.VoiceShift(Stream, { Pitch = -5, Formant = -4 })
	local Low = Engine.VoiceShift(Stream, { Pitch = -12, Formant = -6 })
	local Both = Engine.Mix(High, Low)
	Both = Engine.Gain(Engine.Overdrive(Both, 0.25), -5)
	return Engine.Reverb(Both, { Size = 0.6, Damping = 0.6, Mix = 0.25 })
end

--[[
@name Monster
@description A growl from under the bed
@category Creatures
@icon paw-print
]]
Voices[15] = function(Stream)
	Stream = Engine.VoiceShift(Stream, { Pitch = -9, Formant = -5 })
	Stream = Engine.RingMod(Stream, { Frequency = 32, Mix = 0.45 })
	Stream = Engine.Distortion(Stream, { Drive = 0.35, Tone = 0.35, Mix = 0.6 })
	return Engine.LowShelf(Stream, { Frequency = 180, Gain = 5 })
end

--[[
@name Alien
@description Friendly, probably
@category Creatures
@icon alien
]]
Voices[16] = function(Stream)
	Stream = Engine.VoiceShift(Stream, { Pitch = 4, Formant = 6 })
	Stream = Engine.RingMod(Stream, { Frequency = 85, Mix = 0.5 })
	Stream = Engine.Phaser(Stream, { Rate = 0.7, Feedback = 0.6 })
	return Engine.Gain(Stream, 5)
end

--[[
@name Ghost
@description Half here, half somewhere else
@category Creatures
@icon ghost
]]
Voices[17] = function(Stream)
	local Breath = Engine.Whisper(Stream, 1)
	local Mist = Engine.Smear(Engine.Pitch(Stream, 5), 0.6)
	local Both = Engine.Blend(Breath, Mist, 0.45)
	Both = Engine.Gain(Both, 6)
	return Engine.Reverb(Both, { Size = 0.92, Damping = 0.3, Mix = 0.6 })
end

--[[
@name Zombie
@description A rough throat. This one makes its own growl in Luau
@category Creatures
@icon skull
]]
Voices[18] = function(Stream)
	Stream = Engine.VoiceShift(Stream, { Pitch = -4, Formant = -3 })

	-- Engine.Extract gives you the real samples, so you can write any effect.
	-- Memory keeps values from one block to the next.
	local Memory = Engine.Memory(Stream)
	local Info = Engine.Extract(Stream)
	local Samples = Info.Samples
	local Level, Goal, Left = Memory.Level or 1, Memory.Goal or 1, Memory.Left or 0
	for i = 1, #Samples do
		if Left <= 0 then
			Goal = 0.15 + math.random() * 0.85
			Left = math.random(500, 1600)
		end
		Left -= 1
		Level += (Goal - Level) * 0.01
		Samples[i] *= Level
	end
	Memory.Level, Memory.Goal, Memory.Left = Level, Goal, Left
	Stream = Engine.Rebuild(Info)

	return Engine.Gain(Engine.Overdrive(Stream, 0.3), -4)
end

--[[
@name Swarm
@description A cloud of insects that learned to talk
@category Creatures
@icon bug
]]
Voices[19] = function(Stream)
	Stream = Engine.Pitch(Stream, 7)
	Stream = Engine.Tremolo(Stream, { Rate = 46, Depth = 0.85, Wave = "Triangle" })
	Stream = Engine.Chorus(Stream, { Rate = 2.2, Depth = 0.8, Mix = 0.7, Voices = 5 })
	Stream = Engine.HighPass(Stream, 300)
	return Engine.Gain(Stream, 7)
end

--[[
@name Low Quality Mic
@description The cheapest headset in the shop
@category Broken gear
@icon microphone-slash
]]
Voices[20] = function(Stream)
	Stream = Engine.HighPass(Stream, { Cutoff = 350, Steepness = 2 })
	Stream = Engine.LowPass(Stream, { Cutoff = 3000, Steepness = 2 })
	Stream = Engine.Gain(Stream, 14)
	Stream = Engine.HardClip(Stream, 0.35)
	Stream = Engine.Gain(Stream, -5)
	return Engine.Bitcrush(Stream, { Bits = 7, Rate = 8000 })
end

--[[
@name Walkie-Talkie
@description Over and out
@category Broken gear
@icon broadcast
]]
Voices[21] = function(Stream)
	Stream = Engine.BandPass(Stream, { Frequency = 1700, Q = 0.9, Steepness = 2 })
	Stream = Engine.Distortion(Stream, { Drive = 0.5, Tone = 0.5 })
	return Engine.AddNoise(Stream, { Amount = 0.06, Color = "White", Follow = true })
end

--[[
@name Old Radio
@description News from 1940
@category Broken gear
@icon radio
]]
Voices[22] = function(Stream)
	Stream = Engine.BandPass(Stream, { Frequency = 1300, Q = 0.6, Steepness = 2 })
	Stream = Engine.Warmth(Stream, 0.8)
	Stream = Engine.Tape(Stream, { Wow = 0.4, Flutter = 0.4 })
	return Engine.Crackle(Stream, { Amount = 0.35, Density = 0.4 })
end

--[[
@name Megaphone
@description Attention please
@category Broken gear
@icon megaphone
]]
Voices[23] = function(Stream)
	Stream = Engine.HighPass(Stream, { Cutoff = 500, Steepness = 2 })
	Stream = Engine.Peak(Stream, { Frequency = 1800, Gain = 9, Q = 1.2 })
	Stream = Engine.Distortion(Stream, { Drive = 0.4, Tone = 0.6 })
	Stream = Engine.Gain(Stream, -4)
	return Engine.Echo(Stream, { Time = 0.09, Feedback = 0.15, Mix = 0.25 })
end

--[[
@name Bad Connection
@description Can you hear me now?
@category Broken gear
@icon wifi-slash
]]
Voices[24] = function(Stream)
	Stream = Engine.Bitcrush(Stream, { Bits = 9, Rate = 6500 })
	Stream = Engine.Glitch(Stream, { Chance = 0.3, Length = 0.16 })
	return Engine.Dropouts(Stream, { Chance = 0.22, Length = 0.09 })
end

--[[
@name Cave
@description Hello, hello, hello
@category Places
@icon speaker-high
]]
Voices[25] = function(Stream)
	Stream = Engine.Echo(Stream, { Time = 0.34, Feedback = 0.45, Mix = 0.4, Tone = 0.35 })
	return Engine.Reverb(Stream, { Size = 0.75, Damping = 0.5, Mix = 0.35 })
end

--[[
@name Cathedral
@description Stone walls and a very high ceiling
@category Places
@icon church
]]
Voices[26] = function(Stream)
	return Engine.Reverb(Stream, { Size = 0.97, Damping = 0.25, Mix = 0.5, PreDelay = 35 })
end

--[[
@name Underwater
@description From the bottom of the pool
@category Places
@icon waves
]]
Voices[27] = function(Stream)
	Stream = Engine.Muffle(Stream, 0.72)
	Stream = Engine.Vibrato(Stream, { Rate = 3.2, Depth = 0.6 })
	Stream = Engine.Chorus(Stream, { Rate = 0.9, Depth = 0.9, Mix = 0.5 })
	return Engine.Gain(Stream, 6)
end

--[[
@name Whisper
@description Says everything as a secret
@category Strange
@icon ear
]]
Voices[28] = function(Stream)
	Stream = Engine.Whisper(Stream, 1)
	return Engine.HighShelf(Stream, { Frequency = 3000, Gain = 4 })
end

--[[
@name Choir
@description One person, five singers
@category Strange
@icon users-three
]]
Voices[29] = function(Stream)
	local Chord = Engine.Harmony(Stream, { Second = 4, Third = 7, Mix = 0.8 })
	local Bass = Engine.VoiceShift(Stream, { Pitch = -12, Formant = -2 })
	local All = Engine.Mix(Chord, Engine.Volume(Bass, 0.6))
	All = Engine.Chorus(All, { Mix = 0.5, Voices = 4 })
	return Engine.Reverb(All, { Size = 0.8, Mix = 0.35 })
end

--[[
@name Backwards
@description Everything comes out in reverse, piece by piece
@category Strange
@icon rewind
]]
Voices[30] = function(Stream)
	return Engine.Backwards(Stream, { Length = 0.35 })
end

return Voices
