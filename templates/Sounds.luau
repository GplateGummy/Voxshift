--[[
	Every sound on the soundboard. The comment above each function holds its
	name, its settings and which audio file it plays.

	A function runs once, right when its sound starts, and gets the whole file.
	That is why sounds can use Engine.Stretch, Engine.Reverse and other functions
	that live voices can't.

	These recordings come from freesound.org. Their makers gave them away with
	the CC0 licence, so you can use them for anything. audio/CREDITS.md has a
	link to every one.
]]

local Sounds = {}

--[[
@name Laughing
@description Someone can't stop
@category People
@file audio/laughing.mp3
@icon smiley
@author sagetyrtle
@license CC0
@source https://freesound.org/people/sagetyrtle/sounds/33658/
]]
Sounds[1] = function(File)
	return File
end

--[[
@name Evil laugh
@description Your plan is working
@category People
@file audio/evil-laugh.mp3
@icon mask-sad
@author dlovere
@license CC0
@source https://freesound.org/people/dlovere/sounds/167571/
]]
Sounds[2] = function(File)
	return File
end

--[[
@name Applause
@description A crowd claps and cheers
@category People
@file audio/applause.mp3
@icon hands-clapping
@author AlaskaRobotics
@license CC0
@source https://freesound.org/people/AlaskaRobotics/sounds/221567/
]]
Sounds[3] = function(File)
	return File
end

--[[
@name Sneeze
@description Bless you
@category People
@file audio/sneeze.mp3
@icon drop
@author domrodrig
@license CC0
@source https://freesound.org/people/domrodrig/sounds/119102/
]]
Sounds[4] = function(File)
	return File
end

--[[
@name Crickets
@description For jokes that nobody laughs at
@category Animals
@file audio/crickets.mp3
@icon moon-stars
@author Sclolex
@license CC0
@source https://freesound.org/people/Sclolex/sounds/210540/
]]
Sounds[5] = function(File)
	return File
end

--[[
@name Cat
@description Meow
@category Animals
@file audio/cat.mp3
@icon cat
@author philsapphire
@license CC0
@source https://freesound.org/people/philsapphire/sounds/256452/
]]
Sounds[6] = function(File)
	return File
end

--[[
@name Dog
@description Woof
@category Animals
@file audio/dog.mp3
@icon dog
@author esperri
@license CC0
@source https://freesound.org/people/esperri/sounds/118964/
]]
Sounds[7] = function(File)
	return File
end

--[[
@name Rooster
@description Good morning
@category Animals
@file audio/rooster.mp3
@icon bird
@author cocoricosound
@license CC0
@source https://freesound.org/people/cocoricosound/sounds/208021/
]]
Sounds[8] = function(File)
	return File
end

--[[
@name Cow
@description Moo
@category Animals
@file audio/cow.mp3
@icon cow
@author felix.blume
@license CC0
@source https://freesound.org/people/felix.blume/sounds/163727/
]]
Sounds[9] = function(File)
	return File
end

--[[
@name Car horn
@description Get out of the way
@category Things
@file audio/car-horn.mp3
@icon car
@author guitarguy1985
@license CC0
@source https://freesound.org/people/guitarguy1985/sounds/54086/
]]
Sounds[10] = function(File)
	return File
end

--[[
@name Police siren
@description They found you
@category Things
@file audio/police.mp3
@icon siren
@author guitarguy1985
@license CC0
@source https://freesound.org/people/guitarguy1985/sounds/70938/
]]
Sounds[11] = function(File)
	return File
end

--[[
@name Breaking glass
@description That was expensive
@category Things
@file audio/glass.mp3
@icon wine
@author avrahamy
@license CC0
@source https://freesound.org/people/avrahamy/sounds/141563/
]]
Sounds[12] = function(File)
	return File
end

--[[
@name Knocking
@description Is somebody at the door?
@category Things
@file audio/knock.mp3
@icon door
@author Coonick
@license CC0
@source https://freesound.org/people/Coonick/sounds/235644/
]]
Sounds[13] = function(File)
	return File
end

--[[
@name Toilet flush
@description For bad ideas
@category Things
@file audio/flush.mp3
@icon toilet
@author Konamiuss
@license CC0
@source https://freesound.org/people/Konamiuss/sounds/28005/
]]
Sounds[14] = function(File)
	return File
end

--[[
@name Thunder
@description For dramatic moments
@category Things
@file audio/thunder.mp3
@icon cloud-lightning
@author chrscrwfrd18
@license CC0
@source https://freesound.org/people/chrscrwfrd18/sounds/156993/
]]
Sounds[15] = function(File)
	return File
end

return Sounds
