--[[
	The sliders of Text to Speech. Every entry is one slider in the app.

	@min and @max    how far the slider goes
	@default         where it starts
	@step            how big one step is
	@unit            what is shown behind the number, such as % or x

	The function runs once for each message. It gets the spoken text as an
	AudioFile and the slider's value. The sliders work from top to bottom, and
	each one changes the result of the one before it.

	Leave out @min and @max to get an on/off switch instead of a slider.
]]

local TTS = {}

--[[
@name Speed
@description Slower or faster, at the same pitch
@icon gauge
@min 0.5
@max 2
@default 1
@step 0.05
@unit x
]]
TTS[1] = function(File, Value)
	if Value == 1 then return File end
	return Engine.Stretch(File, 1 / Value)
end

--[[
@name Pitch
@description Lower or higher
@icon arrows-vertical
@min -12
@max 12
@default 0
@step 0.5
@unit st
]]
TTS[2] = function(File, Value)
	if Value == 0 then return File end
	-- The mouth changes a little too, so it still sounds like a person.
	return Engine.VoiceShift(File, { Pitch = Value, Formant = Value * 0.35 })
end

--[[
@name Echo
@description Every word comes back
@icon repeat
@min 0
@max 100
@default 0
@step 1
@unit %
]]
TTS[3] = function(File, Value)
	if Value == 0 then return File end
	local Amount = Value / 100
	return Engine.Echo(File, { Time = 0.28, Feedback = 0.15 + Amount * 0.5, Mix = Amount * 0.7 })
end

--[[
@name Room
@description From a small room to a cathedral
@icon buildings
@min 0
@max 100
@default 0
@step 1
@unit %
]]
TTS[4] = function(File, Value)
	if Value == 0 then return File end
	local Amount = Value / 100
	return Engine.Reverb(File, { Size = 0.25 + Amount * 0.7, Mix = Amount * 0.6 })
end

return TTS
