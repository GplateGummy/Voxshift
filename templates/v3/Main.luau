--[[
	Main decides what happens to all audio in Voxshift.

	Service.Input    your microphone (silent if you don't have one)
	Service.Sounds   everything playing on the soundboard
	Service.TTS      text to speech
	Service.Output   goes to both your headphones and the virtual mic
		.Headphones  only you hear this
		.VirtualMic  only other people hear this

	All three modules must be required exactly once. The paths must match
	default.project.json.
]]

local Voices = require("./Voices", "Voices")
local Sounds = require("./Sounds", "Sounds")
local TTS = require("./TTS", "TTS")

local Main = {}

-- Runs about 100 times per second, each time with the next small block of audio.
function Main.Process()
	local Voice = Service.Input:Read()

	-- Voices picked in the app, first to last. Each one works on the result of
	-- the one before it, so they stack like filters.
	for _, Index in Engine.SelectedVoices do
		local Effect = Voices[Index]
		if Effect then
			Voice = Effect(Voice)
		end
	end

	local Board = Service.Sounds:Read()
	local Speech = Service.TTS:Read()

	-- This is the only place where voices and sounds meet. For example, this
	-- would make your voice quieter while a sound plays:
	-- Voice = Engine.Duck(Voice, Board, 0.7)

	Service.Output.VirtualMic:Write(Engine.Mix(Voice, Board, Speech))

	local Heard = if Engine.Settings.HearMyself then Voice else nil
	Service.Output.Headphones:Write(Engine.Mix(Heard, Board, Speech))
end

-- Runs once each time a sound starts. Return the audio that should play.
function Main.OnSound(Index, File)
	local Effect = Sounds[Index]
	return if Effect then Effect(File) else File
end

-- Runs for each spoken text, once for every slider in Text to Speech, from top
-- to bottom. Value is where the slider stands.
function Main.OnSpeak(Index, File, Value)
	local Effect = TTS[Index]
	return if Effect then Effect(File, Value) else File
end

return Main
