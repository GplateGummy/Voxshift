--[[
	Every sound on the soundboard. The comment above each function holds its
	name, its description and which audio file it plays.

	A function runs once, right when its sound starts, and gets the whole file.
	That is why sounds can use Engine.Speed, Engine.Reverse and other functions
	that live voices can't.
]]

local Sounds = {}

--[[
@name Air horn
@description Three blasts for a big moment
@file audio/air-horn.wav
@icon megaphone
]]
Sounds[1] = function(File)
	return File
end

--[[
@name Ba dum tss
@description For bad jokes
@file audio/ba-dum-tss.wav
@icon confetti
]]
Sounds[2] = function(File)
	return File
end

--[[
@name Wrong
@description Game show buzzer
@file audio/buzzer.wav
@icon x-circle
]]
Sounds[3] = function(File)
	return File
end

--[[
@name Correct
@description A happy little ding
@file audio/ding.wav
@icon check-circle
]]
Sounds[4] = function(File)
	return File
end

--[[
@name Sad trombone
@description Womp womp
@file audio/sad-trombone.wav
@icon smiley-sad
]]
Sounds[5] = function(File)
	return File
end

--[[
@name Laser
@description A different pitch every time
@file audio/laser.wav
@icon lightning
]]
Sounds[6] = function(File)
	return Engine.Speed(File, math.random(80, 140) / 100)
end

--[[
@name Boing
@description A cartoon spring
@file audio/boing.wav
@icon spiral
]]
Sounds[7] = function(File)
	return File
end

--[[
@name Applause
@description A small, friendly crowd
@file audio/applause.wav
@icon hands-clapping
]]
Sounds[8] = function(File)
	return File
end

--[[
@name Suspense
@description Something is about to happen
@file audio/suspense.wav
@icon eye
]]
Sounds[9] = function(File)
	return Engine.Reverb(File, { Size = 0.5, Mix = 0.3 })
end

--[[
@name Suspense, backwards
@description The same file, played in reverse
@file audio/suspense.wav
@icon rewind
]]
Sounds[10] = function(File)
	return Engine.FadeOut(Engine.Reverse(File), 0.2)
end

return Sounds
