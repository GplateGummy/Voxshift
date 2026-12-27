--[[
	Effects for text to speech. They work exactly like Sounds: each function
	runs once and gets the spoken text as an AudioFile.
]]

local TTS = {}

--[[
@name Plain
@description The voice exactly as it is
@icon chat-circle
]]
TTS[1] = function(File)
	return File
end

--[[
@name Announcer
@description Big and deep, for important news
@icon megaphone-simple
]]
TTS[2] = function(File)
	File = Engine.VoiceShift(File, { Pitch = -3, Formant = -3 })
	-- A quiet octave below gives weight without making it unclear.
	local Low = Engine.LowPass(Engine.Pitch(File, -12), 320)
	File = Engine.Compressor(File + Low * 0.45, { Threshold = -26, Ratio = 5, Makeup = 7 })
	File = Engine.Exciter(File)
	return Engine.Reverb(File, { Size = 0.6, Mix = 0.2 })
end

--[[
@name Robot
@description Flat and metallic
@icon robot
]]
TTS[3] = function(File)
	local Flat = Engine.Robot(File, { Pitch = 95 })
	local Metal = Engine.Comb(Flat, { Frequency = 190, Feedback = 0.55, Mix = 1 })
	-- Some of the real voice keeps the words easy to understand.
	local Clear = Engine.HighPass(File, 2200)
	return Engine.Compressor(Flat + Metal * 0.3 + Clear * 0.5, { Threshold = -22, Ratio = 4 })
end

--[[
@name Tiny
@description Small, fast and squeaky
@icon mouse-simple
]]
TTS[4] = function(File)
	return Engine.Speed(File, 1.6)
end

--[[
@name Radio host
@description Coming from an old kitchen radio
@icon radio
]]
TTS[5] = function(File)
	File = Engine.HighPass(Engine.LowPass(File, 3400), 320)
	File = Engine.Compressor(File, { Threshold = -30, Ratio = 8, Makeup = 9 })
	File = Engine.Overdrive(File, 0.35)
	File = Engine.Peak(File, { Frequency = 1500, Gain = 5, Q = 1.1 })
	return Engine.Crackle(File, { Amount = 0.45, Density = 0.4 })
end

--[[
@name Haunted
@description Whispers from another room
@icon ghost
]]
TTS[6] = function(File)
	local Whisper = Engine.Whisper(File, 1)
	local Low = Engine.VoiceShift(File, { Pitch = -7, Formant = -2 })
	local Both = Engine.Blend(Whisper, Low, 0.4)
	-- The room is heard before the words, because it plays backwards.
	local Room = Engine.Reverse(Engine.Reverb(Engine.Reverse(Both), { Size = 0.9, Mix = 1 }))
	return Engine.Reverb(Both + Room * 0.35, { Size = 0.85, Mix = 0.35 })
end

--[[
@name Singing machine
@description Turns any sentence into a chord
@icon music-notes
]]
TTS[7] = function(File)
	File = Engine.Stretch(File, 1.35)
	File = Engine.Vocoder(File, { Pitch = 130, Chord = "Major", Wave = "Saw", Noise = 0.1 })
	return Engine.Chorus(File, { Mix = 0.4 })
end

--[[
@name Monster
@description Slow, low and hungry
@icon skull
]]
TTS[8] = function(File)
	File = Engine.Speed(File, 0.78)
	local Throat = Engine.Overdrive(Engine.VoiceShift(File, { Pitch = -5, Formant = -3 }), 0.4)
	local Growl = Engine.Tremolo(Throat, { Rate = 31, Depth = 0.6 })
	return Engine.Reverb(File * 0.5 + Growl, { Size = 0.4, Mix = 0.2 })
end

--[[
@name Train station
@description Now arriving on platform two
@icon train
]]
TTS[9] = function(File)
	local Horn = Engine.HighPass(Engine.LowPass(File, 4200), 380)
	Horn = Engine.Compressor(Engine.Overdrive(Horn, 0.2), { Threshold = -28, Ratio = 6, Makeup = 8 })
	-- Three loudspeakers, each a bit further away.
	local Hall = Engine.Overlay(Horn, Horn * 0.45, 0.11)
	Hall = Engine.Overlay(Hall, Horn * 0.25, 0.23)
	return Engine.Reverb(Hall, { Size = 0.8, Mix = 0.3 })
end

--[[
@name Choir
@description Everyone says it at once
@icon users-three
]]
TTS[10] = function(File)
	local All = File
	for i, Shift in { -5, 3, -2, 5 } do
		local One = Engine.VoiceShift(File, { Pitch = Shift, Formant = Shift / 2 })
		All = Engine.Overlay(All, One * 0.55, i * 0.017)
	end
	return Engine.Reverb(Engine.Normalize(All, -3), { Size = 0.7, Mix = 0.3 })
end

return TTS
