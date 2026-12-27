--!strict
-- Helper libraries that every Voxshift script can use without require.

local SampleRate = 48000
local Std = {}

-- Signal: small maths for single samples ------------------------------------

local Signal = {}
Signal.SampleRate = SampleRate
function Signal.Db(Db: number): number return 10 ^ (Db / 20) end
function Signal.ToDb(Gain: number): number return 20 * math.log10(math.max(math.abs(Gain), 1e-7)) end
function Signal.Lerp(A: number, B: number, T: number): number return A + (B - A) * T end
function Signal.Map(X: number, InLow: number, InHigh: number, OutLow: number, OutHigh: number): number
	return OutLow + (X - InLow) / (InHigh - InLow) * (OutHigh - OutLow)
end
function Signal.Smoothstep(T: number): number
	T = math.clamp(T, 0, 1)
	return T * T * (3 - 2 * T)
end
function Signal.Clip(X: number, Level: number?): number
	local L = Level or 1
	return math.clamp(X, -L, L)
end
function Signal.SoftClip(X: number): number return math.tanh(X) end
function Signal.Fold(X: number, Level: number?): number
	local L = Level or 1
	local V = (X / L + 1) % 4
	return (if V < 2 then V - 1 else 3 - V) * L
end
function Signal.Seconds(Seconds: number): number return math.floor(Seconds * SampleRate + 0.5) end
function Signal.Ms(Ms: number): number return math.floor(Ms * SampleRate / 1000 + 0.5) end
Std.Signal = Signal

-- Osc: a wave that remembers where it was -----------------------------------

local Osc = {}
Osc.__index = Osc
local Shapes: { [string]: (number) -> number } = {
	Sine = function(P) return math.sin(P * 2 * math.pi) end,
	Triangle = function(P) return 1 - 4 * math.abs(P - 0.5) end,
	Saw = function(P) return 2 * P - 1 end,
	Square = function(P) return if P < 0.5 then 1 else -1 end,
}
function Osc.new(Shape: string?)
	local Make = Shapes[Shape or "Sine"]
	if not Make then error("Osc.new: the shape must be Sine, Triangle, Saw or Square", 2) end
	return setmetatable({ Phase = 0, Make = Make }, Osc)
end
function Osc.Next(self: any, Hz: number): number
	local P = self.Phase
	self.Phase = (P + Hz / SampleRate) % 1
	return self.Make(P)
end
Std.Osc = Osc

-- Filter: low, high, band, notch and peak filters ---------------------------

local Filter = {}
Filter.__index = Filter
function Filter.new(Type: string, Hz: number, Q: number?, GainDb: number?)
	local self = setmetatable({ Z1 = 0, Z2 = 0 }, Filter) :: any
	self:Set(Type, Hz, Q, GainDb)
	return self
end
function Filter.Set(self: any, Type: string, Hz: number, Q: number?, GainDb: number?)
	local W = 2 * math.pi * math.clamp(Hz, 10, SampleRate * 0.49) / SampleRate
	local C, Alpha = math.cos(W), math.sin(W) / (2 * math.max(Q or 0.7, 0.05))
	local B0, B1, B2, A0, A1, A2 = 1, 0, 0, 1 + Alpha, -2 * C, 1 - Alpha
	if Type == "LowPass" then
		B0, B1, B2 = (1 - C) / 2, 1 - C, (1 - C) / 2
	elseif Type == "HighPass" then
		B0, B1, B2 = (1 + C) / 2, -(1 + C), (1 + C) / 2
	elseif Type == "BandPass" then
		B0, B1, B2 = Alpha, 0, -Alpha
	elseif Type == "Notch" then
		B0, B1, B2 = 1, -2 * C, 1
	elseif Type == "Peak" then
		local A = 10 ^ ((GainDb or 6) / 40)
		B0, B1, B2, A0, A2 = 1 + Alpha * A, -2 * C, 1 - Alpha * A, 1 + Alpha / A, 1 - Alpha / A
	else
		error("Filter: the type must be LowPass, HighPass, BandPass, Notch or Peak", 2)
	end
	self.B0, self.B1, self.B2, self.A1, self.A2 = B0 / A0, B1 / A0, B2 / A0, A1 / A0, A2 / A0
end
function Filter.Next(self: any, X: number): number
	local Y = self.B0 * X + self.Z1
	self.Z1 = self.B1 * X - self.A1 * Y + self.Z2
	self.Z2 = self.B2 * X - self.A2 * Y
	return Y
end
Std.Filter = Filter

-- Envelope: follows how loud something is -----------------------------------

local Envelope = {}
Envelope.__index = Envelope
local function Coef(Ms: number): number return math.exp(-1 / (math.max(Ms, 0.01) / 1000 * SampleRate)) end
function Envelope.new(AttackMs: number?, ReleaseMs: number?)
	return setmetatable({ Value = 0, Up = Coef(AttackMs or 5), Down = Coef(ReleaseMs or 80) }, Envelope)
end
function Envelope.Next(self: any, X: number): number
	local A = math.abs(X)
	self.Value = A + (self.Value - A) * (if A > self.Value then self.Up else self.Down)
	return self.Value
end
Std.Envelope = Envelope

-- Smooth: glides towards a value instead of jumping -------------------------

local Smooth = {}
Smooth.__index = Smooth
function Smooth.new(Ms: number?, Start: number?)
	return setmetatable({ Value = Start or 0, K = Coef(Ms or 20) }, Smooth)
end
function Smooth.Next(self: any, Target: number): number
	self.Value = Target + (self.Value - Target) * self.K
	return self.Value
end
Std.Smooth = Smooth

-- Ring: a delay line you can read anywhere ----------------------------------

local Ring = {}
Ring.__index = Ring
function Ring.new(Samples: number)
	local Size = math.max(math.floor(Samples), 2)
	return setmetatable({ Data = table.create(Size, 0), Size = Size, At = 0 }, Ring)
end
function Ring.Push(self: any, X: number)
	self.At = self.At % self.Size + 1
	self.Data[self.At] = X
end
-- 0 is the newest sample. Fractions are allowed.
function Ring.Read(self: any, Delay: number): number
	Delay = math.clamp(Delay, 0, self.Size - 1)
	local Whole = math.floor(Delay)
	local Part = Delay - Whole
	local Data, Size, At = self.Data, self.Size, self.At - 1
	local A = Data[(At - Whole) % Size + 1]
	if Part == 0 then return A end
	return A + (Data[(At - math.min(Whole + 1, Size - 1)) % Size + 1] - A) * Part
end
Std.Ring = Ring

-- Random: random numbers you can repeat with a seed -------------------------

local Random = {}
Random.__index = Random
function Random.new(Seed: number?)
	return setmetatable({ State = ((Seed or math.random(1, 2 ^ 30)) * 7919 + 104729) % 4294967296 }, Random)
end
function Random.Number(self: any, Min: number?, Max: number?): number
	local S = self.State
	if S == 0 then S = 1 end
	S = bit32.bxor(S, bit32.lshift(S, 13))
	S = bit32.bxor(S, bit32.rshift(S, 17))
	S = bit32.bxor(S, bit32.lshift(S, 5))
	self.State = S
	local Low, High = Min or 0, Max or 1
	return Low + (High - Low) * (S / 4294967296)
end
function Random.Integer(self: any, Min: number, Max: number): number return math.floor(self:Number(Min, Max + 1)) end
function Random.Noise(self: any): number return self:Number(-1, 1) end
function Random.Chance(self: any, Of: number): boolean return self:Number() < Of end
function Random.Pick(self: any, List: { any }): any return List[self:Integer(1, #List)] end
Std.Random = Random

-- Music: notes, scales, chords and beats ------------------------------------

local Music = {}
local Names = { "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B" }
Music.Scales = {
	Chromatic = { 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11 }, Major = { 0, 2, 4, 5, 7, 9, 11 }, Minor = { 0, 2, 3, 5, 7, 8, 10 },
	Pentatonic = { 0, 2, 4, 7, 9 }, Blues = { 0, 3, 5, 6, 7, 10 }, Dorian = { 0, 2, 3, 5, 7, 9, 10 }, Phrygian = { 0, 1, 3, 5, 7, 8, 10 },
	Lydian = { 0, 2, 4, 6, 7, 9, 11 }, Mixolydian = { 0, 2, 4, 5, 7, 9, 10 }, HarmonicMinor = { 0, 2, 3, 5, 7, 8, 11 },
} :: { [string]: { number } }
Music.Chords = {
	Major = { 0, 4, 7 }, Minor = { 0, 3, 7 }, Power = { 0, 7, 12 }, Sus2 = { 0, 2, 7 }, Sus4 = { 0, 5, 7 }, Diminished = { 0, 3, 6 },
	Augmented = { 0, 4, 8 }, Major7 = { 0, 4, 7, 11 }, Minor7 = { 0, 3, 7, 10 }, Seventh = { 0, 4, 7, 10 },
} :: { [string]: { number } }
function Music.Number(Note: string): number
	local Name, Octave = string.match(string.upper(Note), "^([A-G][#B]?)(%-?%d*)$")
	if not Name then error(`Music: "{Note}" is not a note. Try "A4" or "C#3"`, 2) end
	local N = (table.find(Names, string.sub(Name :: string, 1, 1)) :: number) - 1
	if #(Name :: string) == 2 then N += if string.sub(Name :: string, 2) == "#" then 1 else -1 end
	return N + ((tonumber(Octave) or 4) + 1) * 12
end
function Music.Hz(Note: string | number): number
	local N = if type(Note) == "number" then Note else Music.Number(Note :: string)
	return 440 * 2 ^ ((N - 69) / 12)
end
function Music.Note(Hz: number): string
	local N = math.round(69 + 12 * math.log(Hz / 440, 2))
	return Names[N % 12 + 1] .. (N // 12 - 1)
end
function Music.Ratio(Semitones: number): number return 2 ^ (Semitones / 12) end
function Music.Semitones(Ratio: number): number return 12 * math.log(Ratio, 2) end
function Music.Chord(Root: string, Type: string?): { number }
	local List = Music.Chords[Type or "Major"]
	if not List then error(`Music: there is no chord called "{Type}"`, 2) end
	local Base, Out = Music.Number(Root), {}
	for I, Step in List do Out[I] = Music.Hz(Base + Step) end
	return Out
end
-- The nearest note of a scale, in Hz.
function Music.Snap(Hz: number, Key: string?, Scale: string?): number
	local List = Music.Scales[Scale or "Chromatic"]
	if not List then error(`Music: there is no scale called "{Scale}"`, 2) end
	local Base, N = Music.Number(Key or "C") % 12, 69 + 12 * math.log(Hz / 440, 2)
	local Best, Gap = N, math.huge
	for Note = math.floor(N) - 6, math.ceil(N) + 6 do
		if table.find(List, (Note - Base) % 12) and math.abs(Note - N) < Gap then Best, Gap = Note, math.abs(Note - N) end
	end
	return Music.Hz(Best)
end
function Music.Beats(Bpm: number, Count: number?): number return 60 / Bpm * (Count or 1) end
Std.Music = Music

-- Tables: what the table library leaves out ---------------------------------

local Tables = {}
function Tables.Copy(T: any): any return table.clone(T) end
function Tables.DeepCopy(T: any): any
	local Out = {}
	for K, V in T do Out[K] = if type(V) == "table" then Tables.DeepCopy(V) else V end
	return Out
end
function Tables.Map(T: any, F: (any, any) -> any): any
	local Out = {}
	for K, V in T do Out[K] = F(V, K) end
	return Out
end
function Tables.Filter(T: { any }, F: (any) -> boolean): { any }
	local Out = {}
	for _, V in T do if F(V) then table.insert(Out, V) end end
	return Out
end
function Tables.Reduce(T: { any }, F: (any, any) -> any, Start: any): any
	for _, V in T do Start = F(Start, V) end
	return Start
end
function Tables.Keys(T: any): { any }
	local Out = {}
	for K in T do table.insert(Out, K) end
	return Out
end
function Tables.Values(T: any): { any }
	local Out = {}
	for _, V in T do table.insert(Out, V) end
	return Out
end
function Tables.Count(T: any): number
	local N = 0
	for _ in T do N += 1 end
	return N
end
function Tables.Merge(A: any, B: any): any
	local Out = table.clone(A)
	for K, V in B do Out[K] = V end
	return Out
end
function Tables.Reverse(T: { any }): { any }
	local Out, N = table.create(#T), #T
	for I = 1, N do Out[I] = T[N + 1 - I] end
	return Out
end
function Tables.Slice(T: { any }, From: number, To: number?): { any } return table.move(T, From, To or #T, 1, {}) end
function Tables.Shuffle(T: { any }): { any }
	local Out = table.clone(T)
	for I = #Out, 2, -1 do
		local J = math.random(I)
		Out[I], Out[J] = Out[J], Out[I]
	end
	return Out
end
function Tables.Pick(T: { any }): any return T[math.random(#T)] end
function Tables.Contains(T: any, X: any): boolean
	for _, V in T do if V == X then return true end end
	return false
end
function Tables.Range(From: number, To: number, Step: number?): { number }
	local Out = {}
	for I = From, To, Step or 1 do table.insert(Out, I) end
	return Out
end
function Tables.Sum(T: { number }): number
	local S = 0
	for _, V in T do S += V end
	return S
end
function Tables.Average(T: { number }): number return if #T > 0 then Tables.Sum(T) / #T else 0 end
Std.Tables = Tables

-- Strings -------------------------------------------------------------------

local Strings = {}
function Strings.Trim(S: string): string return (string.match(S, "^%s*(.-)%s*$")) :: string end
function Strings.StartsWith(S: string, With: string): boolean return string.sub(S, 1, #With) == With end
function Strings.EndsWith(S: string, With: string): boolean return With == "" or string.sub(S, -#With) == With end
function Strings.Contains(S: string, What: string): boolean return string.find(S, What, 1, true) ~= nil end
function Strings.Title(S: string): string return (string.gsub(S, "(%a)([%w']*)", function(A, B) return string.upper(A) .. string.lower(B) end)) end
Std.Strings = Strings

-- Timer: do something every few seconds -------------------------------------

local Timer = {}
Timer.__index = Timer
function Timer.new(Seconds: number)
	return setmetatable({ Every = Seconds, At = os.clock() + Seconds }, Timer)
end
-- True once each time the time is up.
function Timer.Ready(self: any): boolean
	local Now = os.clock()
	if Now < self.At then return false end
	self.At = math.max(self.At + self.Every, Now)
	return true
end
Std.Timer = Timer

return Std
