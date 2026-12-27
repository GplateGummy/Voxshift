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
	File = Engine.VoiceShift(File, { Pitch = -4, Formant = -3 })
	File = Engine.Compressor(File, { Threshold = -24, Ratio = 5, Makeup = 6 })
	return Engine.Reverb(File, { Size = 0.55, Mix = 0.25 })
end

--[[
@name Robot
@description Flat and metallic
@icon robot
]]
TTS[3] = function(File)
	File = Engine.Robot(File, { Pitch = 95 })
	return Engine.Comb(File, { Frequency = 190, Feedback = 0.5, Mix = 0.35 })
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
	File = Engine.BandPass(File, { Frequency = 1400, Q = 0.6, Steepness = 2 })
	File = Engine.Overdrive(File, 0.35)
	return Engine.Crackle(File, { Amount = 0.6, Density = 0.5 })
end

--[[
@name Haunted
@description Whispers from another room
@icon ghost
]]
TTS[6] = function(File)
	local Whisper = Engine.Whisper(File, 1)
	local Low = Engine.VoiceShift(File, { Pitch = -7, Formant = -2 })
	local Both = Engine.Blend(Whisper, Low, 0.35)
	return Engine.Reverb(Both, { Size = 0.9, Mix = 0.55 })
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
	File = Engine.Speed(File, 0.72)
	File = Engine.Overdrive(File, 0.3)
	return Engine.Reverb(File, { Size = 0.4, Mix = 0.25 })
end

return TTS
