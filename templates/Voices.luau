--[[
	Every voice in Voxshift. The comment above each function holds what the app
	shows: its name, its description, its group and its icon.

	A voice gets a small block of live audio, changes it and returns it. This
	happens about 100 times per second. Voices work on their own and can't
	reach Sounds or TTS; only Main can use all of them together.

	Icon names come from https://phosphoricons.com. An icon can also be the path
	to a picture in this project, like audio/me.png.

	The Guide tab in the app explains every effect used here.
]]

local Voices = {}

--[[
@name Deep Voice
@description Fuller and lower, but still a real person
@category Pitch
@icon arrow-fat-line-down
]]
Voices[1] = function(Stream)
	-- Move pitch and body size separately, so it doesn't sound slowed down.
	Stream = Engine.VoiceShift(Stream, { Pitch = -4.5, Formant = -2.6 })
	Stream = Engine.SubOctave(Stream, { Amount = 0.18, Tone = 140 })
	Stream = Engine.Equalizer(Stream, { Low = 2.5, LowMid = -1.5, HighMid = 1.5, High = 2 })
	return Engine.Multiband(Stream, 0.45)
end

--[[
@name Giant
@description A chest as big as a house
@category Pitch
@icon mountains
]]
Voices[2] = function(Stream)
	Stream = Engine.VoiceShift(Stream, { Pitch = -7, Formant = -5 })
	Stream = Engine.SubOctave(Stream, { Amount = 0.55, Tone = 120 })
	-- Big bodies are slow: soften the start of every word, let the ends ring.
	Stream = Engine.Transient(Stream, { Attack = -0.2, Sustain = 0.15 })
	Stream = Engine.Equalizer(Stream, { Low = 4, LowMid = 1, Mid = -2, HighMid = 3, High = 4 })
	Stream = Engine.Room(Stream, { Size = 16, Distance = 1.5, Hardness = 0.3 })
	return Engine.Gain(Stream, 2)
end

--[[
@name Chipmunk
@description Small, fast and squeaky
@category Pitch
@icon acorn
]]
Voices[3] = function(Stream)
	Stream = Engine.VoiceShift(Stream, { Pitch = 9.5, Formant = 6.5 })
	Stream = Engine.HighPass(Stream, { Cutoff = 220, Steepness = 2 })
	Stream = Engine.Transient(Stream, { Attack = 0.5 })
	Stream = Engine.Peak(Stream, { Frequency = 3800, Gain = 3, Q = 0.8 })
	return Engine.Multiband(Stream, 0.5)
end

--[[
@name Kid
@description About eight years old, whoever is talking
@category Pitch
@icon balloon
]]
Voices[4] = function(Stream)
	-- MatchPitch learns how high you speak and moves you to a child's range.
	Stream = Engine.MatchPitch(Stream, { Pitch = 285, Formant = 4.2 })
	Stream = Engine.HighPass(Stream, 170)
	Stream = Engine.Breath(Stream, { Amount = 0.12, Tone = 3500 })
	return Engine.Clarity(Stream, 0.5)
end

--[[
@name Feminine
@description A natural woman's range, matched to your voice
@category Pitch
@icon flower
]]
Voices[5] = function(Stream)
	Stream = Engine.MatchPitch(Stream, { Pitch = 208, Formant = 2.7 })
	-- Less chest, more air. This is what the ear uses to tell voices apart.
	Stream = Engine.LowShelf(Stream, { Frequency = 190, Gain = -7 })
	Stream = Engine.Peak(Stream, { Frequency = 2900, Gain = 2.5, Q = 0.9 })
	Stream = Engine.Breath(Stream, { Amount = 0.14, Tone = 4200 })
	return Engine.Clarity(Stream, 0.45)
end

--[[
@name Masculine
@description A natural man's range, matched to your voice
@category Pitch
@icon barbell
]]
Voices[6] = function(Stream)
	Stream = Engine.MatchPitch(Stream, { Pitch = 108, Formant = -2.9 })
	Stream = Engine.SubOctave(Stream, { Amount = 0.12, Tone = 160 })
	Stream = Engine.Equalizer(Stream, { Low = 3, LowMid = 1, HighMid = 1, High = 1.5 })
	return Engine.Clarity(Stream, 0.35)
end

--[[
@name Helium
@description Your normal melody with a balloon full of helium
@category Pitch
@icon wind
]]
Voices[7] = function(Stream)
	-- Helium speeds up sound in your throat but not your vocal cords, so only
	-- the formants move. The pitch stays where it was.
	Stream = Engine.Formant(Stream, 8.5)
	Stream = Engine.HighPass(Stream, 240)
	Stream = Engine.Comb(Stream, { Frequency = 1150, Feedback = 0.25, Mix = 0.18 })
	return Engine.Multiband(Stream, 0.5)
end

--[[
@name Robot
@description The classic flat robot, with a metal body
@category Robots
@icon robot
]]
Voices[8] = function(Stream)
	local Words = Engine.HighPass(Stream, 2600)
	Stream = Engine.Robot(Stream, { Pitch = 104 })
	-- Three tuned pipes make the body. A little of the original treble keeps it clear.
	local Body = Engine.Comb(Stream, { Frequency = 208, Feedback = 0.6, Mix = 1 })
	Body = Engine.Comb(Body, { Frequency = 467, Feedback = 0.35, Mix = 0.5 })
	Stream = Engine.Mix(Stream, Engine.Volume(Body, 0.55), Engine.Volume(Words, 0.35))
	return Engine.Multiband(Engine.Gain(Stream, -3), 0.4)
end

--[[
@name Android
@description A polite machine from the near future
@category Robots
@icon cpu
]]
Voices[9] = function(Stream)
	local Synth = Engine.Vocoder(Stream, { Pitch = 98, Chord = "Power", Wave = "Saw", Noise = 0.14 })
	local Flat = Engine.Monotone(Stream, { Pitch = 196, Strength = 0.85 })
	Stream = Engine.Blend(Synth, Flat, 0.45)
	Stream = Engine.Doubler(Stream, { Detune = 9, Delay = 14 })
	Stream = Engine.Exciter(Stream, { Amount = 0.35, Frequency = 4200 })
	return Engine.Gain(Stream, 2)
end

--[[
@name Broken Robot
@description Needs an update
@category Robots
@icon warning-octagon
]]
Voices[10] = function(Stream)
	Stream = Engine.Robot(Stream, { Pitch = 82 })
	Stream = Engine.Comb(Stream, { Frequency = 164, Feedback = 0.5, Mix = 0.4 })
	Stream = Engine.Glitch(Stream, { Chance = 0.28, Length = 0.12 })
	Stream = Engine.Corrupt(Stream, { Chance = 0.18, Strength = 0.5 })
	Stream = Engine.Tape(Stream, { Wow = 0.7, Flutter = 0.2 })
	Stream = Engine.Bitcrush(Stream, { Bits = 8, Rate = 13000 })
	return Engine.Gain(Stream, -2)
end

--[[
@name Talking Synth
@description A keyboard that follows your melody
@category Robots
@icon piano-keys
]]
Voices[11] = function(Stream)
	local Lead = Engine.Vocoder(Stream, { Pitch = 140, Follow = true, Chord = "Octave", Wave = "Square", Noise = 0.1 })
	local Pad = Engine.Vocoder(Stream, { Pitch = 280, Follow = true, Chord = "Power", Wave = "Saw", Noise = 0.02 })
	Stream = Engine.Mix(Lead, Engine.Volume(Pad, 0.45))
	Stream = Engine.Chorus(Stream, { Rate = 0.5, Depth = 0.4, Mix = 0.35 })
	return Engine.PingPong(Stream, { Time = 0.21, Feedback = 0.2, Mix = 0.14 })
end

--[[
@name Auto-Tune
@description Hard tuning, straight to the chorus
@category Robots
@icon microphone-stage
]]
Voices[12] = function(Stream)
	Stream = Engine.Gate(Stream, -50)
	Stream = Engine.AutoTune(Stream, { Key = "A", Scale = "Minor", Speed = 1 })
	Stream = Engine.Clarity(Stream, 0.8)
	Stream = Engine.Compressor(Stream, { Threshold = -24, Ratio = 5, Attack = 3, Release = 70, Makeup = 5 })
	local Double = Engine.Doubler(Stream, { Detune = 10, Delay = 22 })
	Stream = Engine.Echo(Double, { Time = 0.27, Feedback = 0.15, Mix = 0.07, Tone = 0.4 })
	return Engine.Reverb(Stream, { Size = 0.4, Damping = 0.4, Mix = 0.11, PreDelay = 28 })
end

--[[
@name Arcade
@description Trapped in an 8-bit machine
@category Robots
@icon game-controller
]]
Voices[13] = function(Stream)
	Stream = Engine.HighPass(Stream, 180)
	Stream = Engine.Compressor(Stream, { Threshold = -30, Ratio = 8, Attack = 1, Release = 50, Makeup = 11 })
	-- Old consoles had 4-bit volume steps and a slow clock.
	Stream = Engine.Bitcrush(Stream, { Bits = 5, Rate = 10500 })
	Stream = Engine.LowPass(Stream, { Cutoff = 5200, Steepness = 2 })
	Stream = Engine.Speaker(Stream, { Type = "Toy", Drive = 0.2, Mix = 0.45 })
	return Engine.Gain(Stream, -1)
end

--[[
@name Demon
@description Two throats, one body
@category Creatures
@icon fire
]]
Voices[14] = function(Stream)
	local Main = Engine.VoiceShift(Stream, { Pitch = -6, Formant = -4 })
	Main = Engine.Growl(Main, { Amount = 0.45, Roughness = 0.5 })
	local Under = Engine.VoiceShift(Stream, { Pitch = -13, Formant = -6 })
	Under = Engine.Overdrive(Under, 0.35)
	local Air = Engine.Whisper(Stream, 1)
	-- Each layer sits in its own place, so words stay clear.
	Under = Engine.LowPass(Under, 900)
	Air = Engine.HighPass(Air, 2200)
	Stream = Engine.Mix(Main, Engine.Volume(Under, 0.6), Engine.Volume(Air, 0.35))
	Stream = Engine.Gain(Stream, -5)
	return Engine.Reverb(Stream, { Size = 0.72, Damping = 0.65, Mix = 0.24, PreDelay = 18 })
end

--[[
@name Monster
@description A growl from under the bed
@category Creatures
@icon paw-print
]]
Voices[15] = function(Stream)
	Stream = Engine.VoiceShift(Stream, { Pitch = -7.5, Formant = -4.5 })
	Stream = Engine.Growl(Stream, { Amount = 0.75, Roughness = 0.7 })
	Stream = Engine.SubOctave(Stream, { Amount = 0.45, Tone = 150 })
	Stream = Engine.Distortion(Stream, { Drive = 0.22, Tone = 0.45, Mix = 0.4 })
	Stream = Engine.Equalizer(Stream, { Low = 3, Mid = -2, HighMid = 4, High = 3 })
	return Engine.Gain(Engine.Room(Stream, { Size = 7, Distance = 1.5, Hardness = 0.4 }), -4)
end

--[[
@name Alien
@description Friendly, probably
@category Creatures
@icon alien
]]
Voices[16] = function(Stream)
	local Voice = Engine.VoiceShift(Stream, { Pitch = 2.5, Formant = 4 })
	-- A slow frequency shift bends all overtones out of tune. No human can do that.
	local Bent = Engine.FreqShift(Voice, { Hz = 45 })
	Bent = Engine.Vibrato(Bent, { Rate = 6.5, Depth = 0.6 })
	local Ring = Engine.RingMod(Voice, { Frequency = 410, Mix = 1 })
	Stream = Engine.Mix(Engine.Volume(Voice, 0.6), Engine.Volume(Bent, 0.65), Engine.Volume(Ring, 0.22))
	Stream = Engine.Barber(Stream, { Rate = 0.7, Mix = 0.4 })
	return Engine.PingPong(Stream, { Time = 0.13, Feedback = 0.3, Mix = 0.16 })
end

--[[
@name Ghost
@description Half here, half somewhere else
@category Creatures
@icon ghost
]]
Voices[17] = function(Stream)
	local Breath = Engine.Whisper(Stream, 1)
	local Far = Engine.Pitch(Stream, { Semitones = 3, KeepVoice = true })
	Far = Engine.Smear(Far, 0.45)
	Far = Engine.Vibrato(Far, { Rate = 0.8, Depth = 0.5 })
	Stream = Engine.Mix(Breath, Engine.Volume(Far, 0.8))
	Stream = Engine.HighPass(Stream, 260)
	Stream = Engine.Shimmer(Stream, { Size = 0.88, Shift = 7, Amount = 0.35, Mix = 0.38 })
	return Engine.Gain(Stream, 4)
end

--[[
@name Zombie
@description A rotten throat. Shows how to write your own effect
@category Creatures
@icon skull
]]
Voices[18] = function(Stream)
	Stream = Engine.VoiceShift(Stream, { Pitch = -3.5, Formant = -2.5 })

	-- Engine.Extract gives you the real samples, so you can write any effect.
	-- Memory keeps values from one block to the next.
	local Memory = Engine.Memory(Stream)
	local Info = Engine.Extract(Stream)
	local Samples = Info.Samples
	local Level, Goal, Left = Memory.Level or 1, Memory.Goal or 1, Memory.Left or 0
	for i = 1, #Samples do
		if Left <= 0 then
			-- The vocal cords stick and slip at random.
			Goal = 0.55 + math.random() * 0.5
			Left = math.random(500, 1900)
		end
		Left -= 1
		Level += (Goal - Level) * 0.008
		Samples[i] *= Level
	end
	Memory.Level, Memory.Goal, Memory.Left = Level, Goal, Left
	Stream = Engine.Rebuild(Info)

	Stream = Engine.Growl(Stream, { Amount = 0.35, Roughness = 0.7 })
	Stream = Engine.Fry(Stream, { Amount = 0.18, Rate = 34 })
	Stream = Engine.Breath(Stream, { Amount = 0.35, Tone = 1500 })
	return Engine.Gain(Engine.Warmth(Stream, 0.5), -2)
end

--[[
@name Swarm
@description A cloud of insects that learned to talk
@category Creatures
@icon bug
]]
Voices[19] = function(Stream)
	Stream = Engine.Ensemble(Stream, { People = 4, Spread = 4, Width = 1 })
	Stream = Engine.Pitch(Stream, { Semitones = 5 })
	-- Wings: fast flutter at three speeds that never line up.
	local A = Engine.Tremolo(Stream, { Rate = 61, Depth = 0.7, Wave = "Triangle" })
	local B = Engine.Tremolo(Stream, { Rate = 47, Depth = 0.8, Wave = "Saw" })
	Stream = Engine.Mix(Engine.Volume(A, 0.6), Engine.Volume(B, 0.6))
	Stream = Engine.HighPass(Stream, 320)
	return Engine.Gain(Stream, 5)
end

--[[
@name Low Quality Mic
@description The cheapest headset in the shop
@category Broken gear
@icon microphone-slash
]]
Voices[20] = function(Stream)
	-- Tiny capsule, bad amplifier, bad converter, bad call.
	Stream = Engine.Speaker(Stream, { Type = "Intercom", Drive = 0.35 })
	Stream = Engine.Gain(Stream, 9)
	Stream = Engine.HardClip(Stream, 0.42)
	Stream = Engine.Hum(Stream, { Frequency = 50, Amount = 0.012 })
	Stream = Engine.Bitcrush(Stream, { Bits = 8, Rate = 11025 })
	Stream = Engine.LowBitrate(Stream, { Quality = 0.3, Mix = 0.8 })
	return Engine.Gain(Stream, -5)
end

--[[
@name Walkie-Talkie
@description Over and out
@category Broken gear
@icon broadcast
]]
Voices[21] = function(Stream)
	Stream = Engine.Compressor(Stream, { Threshold = -34, Ratio = 12, Attack = 1, Release = 60, Makeup = 14 })
	Stream = Engine.BandPass(Stream, { Frequency = 1500, Q = 0.75, Steepness = 2 })
	Stream = Engine.SoftClip(Stream, 0.4)
	Stream = Engine.AddNoise(Stream, { Amount = 0.045, Color = "White", Follow = true })
	Stream = Engine.Speaker(Stream, { Type = "Intercom", Drive = 0.4 })
	-- The radio cuts off hard when you stop talking.
	Stream = Engine.Gate(Stream, { Threshold = -38, Attack = 0.5, Hold = 160, Release = 8 })
	return Engine.Gain(Stream, 2)
end

--[[
@name Old Radio
@description News from 1940
@category Broken gear
@icon radio
]]
Voices[22] = function(Stream)
	Stream = Engine.Compressor(Stream, { Threshold = -28, Ratio = 5, Makeup = 8 })
	Stream = Engine.Warmth(Stream, 0.9)
	Stream = Engine.Speaker(Stream, { Type = "Radio", Drive = 0.6 })
	Stream = Engine.Tape(Stream, { Wow = 0.25, Flutter = 0.25 })
	Stream = Engine.Tremolo(Stream, { Rate = 0.23, Depth = 0.18 })
	Stream = Engine.Crackle(Stream, { Amount = 0.28, Density = 0.35 })
	Stream = Engine.Hum(Stream, { Frequency = 100, Amount = 0.006 })
	Stream = Engine.Room(Stream, { Size = 4, Distance = 0.8, Hardness = 0.4 })
	return Engine.Gain(Stream, -6)
end

--[[
@name Megaphone
@description Attention please
@category Broken gear
@icon megaphone
]]
Voices[23] = function(Stream)
	Stream = Engine.Compressor(Stream, { Threshold = -30, Ratio = 10, Attack = 1, Makeup = 10 })
	Stream = Engine.Speaker(Stream, { Type = "Megaphone", Drive = 0.55 })
	-- The sound bounces off a building across the street.
	Stream = Engine.Echo(Stream, { Time = 0.145, Feedback = 0.18, Mix = 0.2, Tone = 0.35 })
	return Engine.Gain(Stream, -5)
end

--[[
@name Bad Connection
@description Can you hear me now?
@category Broken gear
@icon wifi-slash
]]
Voices[24] = function(Stream)
	Stream = Engine.PhoneLine(Stream, { Line = "Mobile", Noise = 0.2 })
	Stream = Engine.LowBitrate(Stream, { Quality = 0.3 })
	Stream = Engine.Glitch(Stream, { Chance = 0.12, Length = 0.18 })
	return Engine.Dropouts(Stream, { Chance = 0.1, Length = 0.09 })
end

--[[
@name Cave
@description Wet rock and a long way back
@category Places
@icon speaker-high
]]
Voices[25] = function(Stream)
	Stream = Engine.Room(Stream, { Size = 34, Distance = 1.6, Hardness = 0.7 })
	Stream = Engine.Echo(Stream, { Time = 0.41, Feedback = 0.34, Mix = 0.2, Tone = 0.25 })
	Stream = Engine.Reverb(Stream, { Size = 0.82, Damping = 0.45, Mix = 0.2, PreDelay = 60 })
	return Engine.Gain(Stream, 3)
end

--[[
@name Cathedral
@description Stone walls and a very high ceiling
@category Places
@icon church
]]
Voices[26] = function(Stream)
	Stream = Engine.LowShelf(Stream, { Frequency = 200, Gain = -2 })
	Stream = Engine.Room(Stream, { Size = 48, Distance = 2.5, Hardness = 0.6 })
	Stream = Engine.Reverb(Stream, { Size = 0.97, Damping = 0.3, Mix = 0.33, PreDelay = 70 })
	return Engine.Gain(Stream, 6)
end

--[[
@name Underwater
@description From the bottom of the pool
@category Places
@icon waves
]]
Voices[27] = function(Stream)
	local Dull = Engine.Muffle(Stream, 0.66)
	Dull = Engine.Vibrato(Dull, { Rate = 2.1, Depth = 0.35 })
	Dull = Engine.Phaser(Dull, { Rate = 0.35, Depth = 0.6, Feedback = 0.4, Mix = 0.4 })
	-- A thin bit of the original keeps words readable, as bone conduction would.
	local Clear = Engine.BandPass(Stream, { Frequency = 1500, Q = 0.8 })
	Stream = Engine.Mix(Dull, Engine.Volume(Clear, 0.3))
	Stream = Engine.Bubbles(Stream, { Amount = 0.8, Size = 0.5 })
	return Engine.Gain(Stream, 2)
end

--[[
@name Whisper
@description Says everything as a secret
@category Strange
@icon ear
]]
Voices[28] = function(Stream)
	Stream = Engine.Whisper(Stream, 1)
	-- Real whispers have almost no bass and a lot of mouth sound.
	Stream = Engine.HighPass(Stream, { Cutoff = 380, Steepness = 2 })
	Stream = Engine.Peak(Stream, { Frequency = 2600, Gain = 4, Q = 0.8 })
	Stream = Engine.Multiband(Stream, { Amount = 0.7, High = 2 })
	return Engine.Place(Stream, { Angle = 65, Distance = 0.5 })
end

--[[
@name Choir
@description One person, eight singers, always in key
@category Strange
@icon users-three
]]
Voices[29] = function(Stream)
	local Singers = Engine.ScaleHarmony(Stream, { Key = "C", Scale = "Major", Second = 2, Third = 4, Mix = 0.85 })
	local Low = Engine.VoiceShift(Stream, { Pitch = -12, Formant = -2.5 })
	local All = Engine.Mix(Singers, Engine.Volume(Low, 0.45))
	All = Engine.Chorus(All, { Rate = 0.35, Depth = 0.6, Mix = 0.5, Voices = 4 })
	All = Engine.Reverb(All, { Size = 0.85, Damping = 0.4, Mix = 0.26, PreDelay = 45 })
	return Engine.Gain(All, 4)
end

--[[
@name Backwards
@description Everything comes out in reverse, piece by piece
@category Strange
@icon rewind
]]
Voices[30] = function(Stream)
	Stream = Engine.Backwards(Stream, { Length = 0.35 })
	return Engine.Reverb(Stream, { Size = 0.6, Mix = 0.2 })
end

--[[
@name Radio Host
@description Close, warm and expensive
@category Studio
@icon microphone
]]
Voices[31] = function(Stream)
	Stream = Engine.Denoise(Stream, 0.25)
	Stream = Engine.VoiceShift(Stream, { Pitch = -1.2, Formant = -0.8 })
	Stream = Engine.Clarity(Stream, 0.9)
	Stream = Engine.Compressor(Stream, { Threshold = -24, Ratio = 4, Attack = 8, Release = 120, Makeup = 2 })
	Stream = Engine.Warmth(Stream, 0.25)
	return Engine.Limiter(Stream, -2)
end

--[[
@name Phone Call
@description Exactly what a landline does
@category Broken gear
@icon phone
]]
Voices[32] = function(Stream)
	Stream = Engine.Compressor(Stream, { Threshold = -26, Ratio = 3, Makeup = 5 })
	return Engine.PhoneLine(Stream, { Line = "Landline", Noise = 0.35 })
end

--[[
@name Dragon
@description Old, huge and full of smoke
@category Creatures
@icon flame
]]
Voices[33] = function(Stream)
	Stream = Engine.VoiceShift(Stream, { Pitch = -7.5, Formant = -4 })
	Stream = Engine.Growl(Stream, { Amount = 0.4, Roughness = 0.35 })
	Stream = Engine.SubOctave(Stream, { Amount = 0.7, Tone = 110 })
	Stream = Engine.Breath(Stream, { Amount = 0.5, Tone = 1100 })
	Stream = Engine.Equalizer(Stream, { Low = 4, HighMid = 5, High = 5 })
	return Engine.Gain(Engine.Room(Stream, { Size = 30, Distance = 2, Hardness = 0.5 }), -1)
end

--[[
@name Fairy
@description Tiny, sparkling and far too cheerful
@category Creatures
@icon sparkle
]]
Voices[34] = function(Stream)
	local Voice = Engine.VoiceShift(Stream, { Pitch = 8, Formant = 5 })
	Voice = Engine.HighPass(Voice, 260)
	local Dust = Engine.Cloud(Voice, { Size = 0.07, Density = 0.3, Pitch = 12, Mix = 1 })
	Stream = Engine.Mix(Voice, Engine.Volume(Dust, 0.22))
	Stream = Engine.Shimmer(Stream, { Size = 0.7, Shift = 12, Amount = 0.45, Mix = 0.26 })
	return Engine.Gain(Stream, 3)
end

--[[
@name Crowd
@description You, but there are six of you
@category Strange
@icon users-four
]]
Voices[35] = function(Stream)
	Stream = Engine.Ensemble(Stream, { People = 6, Spread = 3.2, Width = 1 })
	Stream = Engine.Room(Stream, { Size = 14, Distance = 3, Hardness = 0.5 })
	return Engine.Gain(Stream, 8)
end

--[[
@name Around Your Head
@description Put on headphones for this one
@category Strange
@icon headphones
]]
Voices[36] = function(Stream)
	Stream = Engine.Orbit(Stream, { Rate = 0.16, Distance = 0.8 })
	return Engine.Reverb(Stream, { Size = 0.4, Mix = 0.12 })
end

--[[
@name Stadium
@description Ladies and gentlemen
@category Places
@icon trophy
]]
Voices[37] = function(Stream)
	Stream = Engine.Compressor(Stream, { Threshold = -26, Ratio = 6, Makeup = 8 })
	Stream = Engine.Speaker(Stream, { Type = "Guitar amp", Drive = 0.15, Mix = 0.6 })
	Stream = Engine.Echo(Stream, { Time = 0.33, Feedback = 0.3, Mix = 0.3, Tone = 0.3 })
	Stream = Engine.Echo(Stream, { Time = 0.21, Feedback = 0.15, Mix = 0.2, Tone = 0.25 })
	return Engine.Reverb(Stream, { Size = 0.9, Damping = 0.6, Mix = 0.22, PreDelay = 60 })
end

--[[
@name Next Room
@description Someone is talking behind the wall
@category Places
@icon door
]]
Voices[38] = function(Stream)
	Stream = Engine.Muffle(Stream, 0.5)
	Stream = Engine.Room(Stream, { Size = 5, Distance = 4, Hardness = 0.3 })
	Stream = Engine.LowShelf(Stream, { Frequency = 160, Gain = 5 })
	return Engine.Gain(Stream, 9)
end

--[[
@name Storm
@description Reporting live from the hurricane
@category Places
@icon cloud-lightning
]]
Voices[39] = function(Stream)
	Stream = Engine.Wind(Stream, { Amount = 0.14, Gusts = 0.8 })
	Stream = Engine.HighPass(Stream, 110)
	Stream = Engine.PhoneLine(Stream, { Line = "Satellite", Noise = 0.3 })
	return Engine.Gain(Stream, -4)
end

--[[
@name Spy
@description Your identity is safe with us
@category Strange
@icon detective
]]
Voices[40] = function(Stream)
	-- The low, blurred voice from documentaries. MatchPitch hides how high you
	-- normally speak, so different people sound the same.
	Stream = Engine.MatchPitch(Stream, { Pitch = 88, Formant = -3.8 })
	Stream = Engine.Monotone(Stream, { Pitch = 84, Strength = 0.5 })
	Stream = Engine.Doubler(Stream, { Detune = 14, Delay = 11, Width = 0 })
	return Engine.Equalizer(Stream, { Low = 2, HighMid = 3, High = 2 })
end

return Voices
