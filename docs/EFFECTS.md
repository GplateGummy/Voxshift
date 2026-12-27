# Every Engine function

Made by `voxshift docs`. Settings can be given by name, `{ Bits = 6 }`, or in order, `6, 9000`. Leave any of them out to use the default.

## Pitch and voice

### Pitch

Makes the sound higher or lower without changing its length.

```luau
Engine.Pitch(Audio, { Semitones = 0, KeepVoice = false })
```

| Setting | Default | Range | |
|---|---|---|---|
| Semitones | 0 | -36 to 36 | 12 = one octave up |
| KeepVoice | false | true or false | true keeps the voice's own character |

### Formant

Makes the speaker sound bigger or smaller without changing pitch.

```luau
Engine.Formant(Audio, { Semitones = 0 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Semitones | 0 | -24 to 24 | negative = bigger body, positive = smaller |

### VoiceShift

Moves pitch and body size separately. The best choice for natural voices.

```luau
Engine.VoiceShift(Audio, { Pitch = 0, Formant = 0 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Pitch | 0 | -36 to 36 | semitones |
| Formant | 0 | -24 to 24 | semitones |

### AutoTune

Pulls singing or talking onto the notes of a scale.

```luau
Engine.AutoTune(Audio, { Key = "C", Scale = "Chromatic", Speed = 0.8, Shift = 0 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Key | "C" | C, C#, D, D#, E, F, F#, G, G#, A, A#, B | root note |
| Scale | "Chromatic" | Chromatic, Major, Minor, Pentatonic, Blues | which notes are allowed |
| Speed | 0.8 | 0 to 1 | 1 = instant, robotic |
| Shift | 0 | -24 to 24 | extra semitones |

### Monotone

Holds the voice on one single pitch.

```luau
Engine.Monotone(Audio, { Pitch = 120, Formant = 0, Strength = 1 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Pitch | 120 | 50 to 800 | Hz |
| Formant | 0 | -24 to 24 | semitones |
| Strength | 1 | 0 to 1 | 0 = natural melody |

### Harmony

Adds one or two extra voices that follow you.

```luau
Engine.Harmony(Audio, { Second = 4, Third = 7, Mix = 0.7 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Second | 4 | -24 to 24 | semitones |
| Third | 7 | -24 to 24 | semitones, 0 = off |
| Mix | 0.7 | 0 to 1 | how loud the extra voices are |

### Robot

Classic flat robot voice.

```luau
Engine.Robot(Audio, { Pitch = 110, Mix = 1 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Pitch | 110 | 40 to 500 | Hz |
| Mix | 1 | 0 to 1 | 0 = original only, 1 = effect only |

### Vocoder

Your mouth shapes a synth, like a talking keyboard.

```luau
Engine.Vocoder(Audio, { Pitch = 110, Chord = "Single", Wave = "Saw", Noise = 0.15, Follow = false, Mix = 1 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Pitch | 110 | 30 to 800 | Hz |
| Chord | "Single" | Single, Octave, Power, Major, Minor, Sus4, Diminished | notes played together |
| Wave | "Saw" | Sine, Triangle, Saw, Square | synth sound |
| Noise | 0.15 | 0 to 1 | breath in the synth |
| Follow | false | true or false | true follows the pitch of your voice |
| Mix | 1 | 0 to 1 | 0 = original only, 1 = effect only |

### Whisper

Turns speech into a whisper.

```luau
Engine.Whisper(Audio, { Amount = 1 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Amount | 1 | 0 to 1 |  |

### Vowel

Shapes the sound like a mouth holding one vowel.

```luau
Engine.Vowel(Audio, { Vowel = "A", Sharpness = 6, Mix = 1 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Vowel | "A" | A, E, I, O, U |  |
| Sharpness | 6 | 1 to 20 |  |
| Mix | 1 | 0 to 1 | 0 = original only, 1 = effect only |

### Smear

Blurs sound into a long ghostly wash.

```luau
Engine.Smear(Audio, { Amount = 0.5 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Amount | 0.5 | 0 to 1 |  |

### MatchPitch

Learns how high you talk and moves you to a target pitch. Works for any speaker.

```luau
Engine.MatchPitch(Audio, { Pitch = 200, Formant = 0, Strength = 1 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Pitch | 200 | 60 to 500 | Hz. 110 = low man, 200 = woman, 280 = child |
| Formant | 0 | -24 to 24 | semitones, body size |
| Strength | 1 | 0 to 1 | 0 = leave pitch alone |

### ScaleHarmony

Extra singers that always stay in key.

```luau
Engine.ScaleHarmony(Audio, { Key = "C", Scale = "Major", Second = 2, Third = 4, Mix = 0.7 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Key | "C" | C, C#, D, D#, E, F, F#, G, G#, A, A#, B | root note |
| Scale | "Major" | Chromatic, Major, Minor, Pentatonic, Blues |  |
| Second | 2 | -14 to 14 | scale steps, 2 = a third up |
| Third | 4 | -14 to 14 | scale steps, 0 = off |
| Mix | 0.7 | 0 to 1 |  |

### Ensemble

Several different people say the same thing. Stereo.

```luau
Engine.Ensemble(Audio, { People = 4, Spread = 1.5, Width = 0.8 })
```

| Setting | Default | Range | |
|---|---|---|---|
| People | 4 | 2 to 8 |  |
| Spread | 1.5 | 0 to 12 | how different they are, in semitones |
| Width | 0.8 | 0 to 1 |  |

### SubOctave

Adds a deep layer one octave below.

```luau
Engine.SubOctave(Audio, { Amount = 0.6, Tone = 180 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Amount | 0.6 | 0 to 2 |  |
| Tone | 180 | 60 to 800 | Hz, higher = brighter |

### OctaveUp

Adds a fuzzy layer one octave above.

```luau
Engine.OctaveUp(Audio, { Amount = 0.5 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Amount | 0.5 | 0 to 1 |  |

### Growl

The throat growls at half your pitch, like a real monster voice.

```luau
Engine.Growl(Audio, { Amount = 0.6, Roughness = 0.5 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Amount | 0.6 | 0 to 1 |  |
| Roughness | 0.5 | 0 to 1 |  |

### Fry

Creaky, tired voice.

```luau
Engine.Fry(Audio, { Amount = 0.6, Rate = 42 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Amount | 0.6 | 0 to 1 |  |
| Rate | 42 | 15 to 90 | pulses per second |

### Breath

Adds air that follows your words.

```luau
Engine.Breath(Audio, { Amount = 0.4, Tone = 2500 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Amount | 0.4 | 0 to 1 |  |
| Tone | 2500 | 500 to 8000 | Hz |

### TalkBox

Slides through A, E, I, O and U.

```luau
Engine.TalkBox(Audio, { Rate = 2, Sharpness = 7, Mix = 1 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Rate | 2 | 0.05 to 20 | vowels per second |
| Sharpness | 7 | 1 to 20 |  |
| Mix | 1 | 0 to 1 | 0 = original only, 1 = effect only |

## Filters

### LowPass

Removes everything above the cutoff.

```luau
Engine.LowPass(Audio, { Cutoff = 2000, Q = 0.7, Steepness = 1 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Cutoff | 2000 | 20 to 20000 | Hz |
| Q | 0.7 | 0.1 to 20 | peak at the cutoff |
| Steepness | 1 | 1 to 4 | 1 to 4 |

### HighPass

Removes everything below the cutoff.

```luau
Engine.HighPass(Audio, { Cutoff = 200, Q = 0.7, Steepness = 1 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Cutoff | 200 | 10 to 20000 | Hz |
| Q | 0.7 | 0.1 to 20 | peak at the cutoff |
| Steepness | 1 | 1 to 4 | 1 to 4 |

### BandPass

Keeps only what is near one frequency.

```luau
Engine.BandPass(Audio, { Frequency = 1000, Q = 1, Steepness = 1 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Frequency | 1000 | 20 to 20000 | Hz |
| Q | 1 | 0.1 to 40 | higher = narrower |
| Steepness | 1 | 1 to 4 | 1 to 4 |

### Notch

Cuts out one frequency.

```luau
Engine.Notch(Audio, { Frequency = 1000, Q = 2 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Frequency | 1000 | 20 to 20000 | Hz |
| Q | 2 | 0.1 to 40 | higher = narrower |

### AllPass

Changes timing between frequencies, not loudness. Useful when mixed.

```luau
Engine.AllPass(Audio, { Frequency = 1000, Q = 0.7 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Frequency | 1000 | 20 to 20000 | Hz |
| Q | 0.7 | 0.1 to 20 |  |

### Peak

Boosts or cuts around one frequency.

```luau
Engine.Peak(Audio, { Frequency = 1000, Gain = 6, Q = 1 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Frequency | 1000 | 20 to 20000 | Hz |
| Gain | 6 | -36 to 36 | dB |
| Q | 1 | 0.1 to 20 | higher = narrower |

### LowShelf

Boosts or cuts the bass.

```luau
Engine.LowShelf(Audio, { Frequency = 200, Gain = 6 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Frequency | 200 | 20 to 20000 | Hz |
| Gain | 6 | -36 to 36 | dB |

### HighShelf

Boosts or cuts the treble.

```luau
Engine.HighShelf(Audio, { Frequency = 5000, Gain = 6 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Frequency | 5000 | 20 to 20000 | Hz |
| Gain | 6 | -36 to 36 | dB |

### BassBoost

Deep, heavy bass. The overtones make it work on small speakers too.

```luau
Engine.BassBoost(Audio, { Amount = 0.6, Frequency = 90, Harmonics = 0.4 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Amount | 0.6 | 0 to 1 |  |
| Frequency | 90 | 40 to 250 | Hz, everything below gets louder |
| Harmonics | 0.4 | 0 to 1 | overtones for small speakers |

### Rattle

Bass so heavy that the car boot rattles.

```luau
Engine.Rattle(Audio, { Amount = 0.6 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Amount | 0.6 | 0 to 1 |  |

### Equalizer

Five tone controls, in dB.

```luau
Engine.Equalizer(Audio, { Low = 0, LowMid = 0, Mid = 0, HighMid = 0, High = 0 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Low | 0 | -36 to 36 | 110 Hz |
| LowMid | 0 | -36 to 36 | 350 Hz |
| Mid | 0 | -36 to 36 | 1100 Hz |
| HighMid | 0 | -36 to 36 | 3300 Hz |
| High | 0 | -36 to 36 | 8000 Hz |

### Tilt

Brighter or darker with one number.

```luau
Engine.Tilt(Audio, { Amount = 3 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Amount | 3 | -18 to 18 | dB, negative = darker |

### Muffle

Sounds like it comes from behind a wall.

```luau
Engine.Muffle(Audio, { Amount = 0.5 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Amount | 0.5 | 0 to 1 |  |

### Comb

Short metallic ringing, like talking into a pipe.

```luau
Engine.Comb(Audio, { Frequency = 200, Feedback = 0.7, Mix = 0.6 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Frequency | 200 | 20 to 4000 | Hz |
| Feedback | 0.7 | -0.97 to 0.97 |  |
| Mix | 0.6 | 0 to 1 |  |

### AutoWah

A filter that opens when you get louder.

```luau
Engine.AutoWah(Audio, { Sensitivity = 1, Low = 250, High = 2600, Q = 4 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Sensitivity | 1 | 0 to 8 |  |
| Low | 250 | 40 to 2000 | Hz |
| High | 2600 | 200 to 7000 | Hz |
| Q | 4 | 0.5 to 20 |  |

### FilterSweep

A filter that moves up and down by itself.

```luau
Engine.FilterSweep(Audio, { Rate = 0.4, Low = 300, High = 4000, Q = 2.5, Type = "LowPass" })
```

| Setting | Default | Range | |
|---|---|---|---|
| Rate | 0.4 | 0.01 to 20 | per second |
| Low | 300 | 30 to 5000 | Hz |
| High | 4000 | 200 to 7500 | Hz |
| Q | 2.5 | 0.5 to 20 |  |
| Type | "LowPass" | LowPass, HighPass, BandPass |  |

### Speaker

Plays the sound through a small speaker.

```luau
Engine.Speaker(Audio, { Type = "Radio", Drive = 0.5, Mix = 1 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Type | "Radio" | Radio, Megaphone, Laptop, Toy, Guitar amp, Car, Intercom |  |
| Drive | 0.5 | 0 to 1 | how hard it is pushed |
| Mix | 1 | 0 to 1 | 0 = original only, 1 = effect only |

### DcBlock

Removes a constant offset from the signal.

```luau
Engine.DcBlock(Audio)
```

## Loudness

### Gain

Louder or quieter, in dB.

```luau
Engine.Gain(Audio, { Db = 0 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Db | 0 | -80 to 48 | +6 is about twice the level |

### Volume

Multiplies the level.

```luau
Engine.Volume(Audio, { Amount = 1 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Amount | 1 | 0 to 16 | 1 = unchanged |

### Limiter

Never lets the sound go above the ceiling.

```luau
Engine.Limiter(Audio, { Ceiling = -1, Release = 80 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Ceiling | -1 | -40 to 0 | dB |
| Release | 80 | 1 to 2000 | ms |

### Compressor

Evens out loud and quiet parts.

```luau
Engine.Compressor(Audio, { Threshold = -20, Ratio = 4, Attack = 5, Release = 90, Makeup = 0 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Threshold | -20 | -80 to 0 | dB |
| Ratio | 4 | 1 to 40 |  |
| Attack | 5 | 0.05 to 500 | ms |
| Release | 90 | 1 to 3000 | ms |
| Makeup | 0 | -20 to 40 | dB added after |

### Gate

Silences the sound while it is quiet.

```luau
Engine.Gate(Audio, { Threshold = -45, Attack = 2, Hold = 90, Release = 80 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Threshold | -45 | -90 to 0 | dB |
| Attack | 2 | 0.05 to 200 | ms |
| Hold | 90 | 0 to 2000 | ms |
| Release | 80 | 1 to 3000 | ms |

### Expander

Makes quiet parts even quieter.

```luau
Engine.Expander(Audio, { Threshold = -35, Ratio = 2 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Threshold | -35 | -90 to 0 | dB |
| Ratio | 2 | 1 to 10 |  |

### AutoGain

Keeps the level near a target by itself.

```luau
Engine.AutoGain(Audio, { Target = -18, Speed = 0.3 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Target | -18 | -50 to -3 | dB |
| Speed | 0.3 | 0 to 1 |  |

### DeEsser

Softens sharp S sounds.

```luau
Engine.DeEsser(Audio, { Threshold = -32, Frequency = 5500 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Threshold | -32 | -80 to 0 | dB |
| Frequency | 5500 | 2000 to 12000 | Hz |

### Denoise

Turns down constant background noise such as fans.

```luau
Engine.Denoise(Audio, { Amount = 0.5 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Amount | 0.5 | 0 to 1 |  |

### Multiband

Evens out bass, middle and treble on their own.

```luau
Engine.Multiband(Audio, { Amount = 0.6, Low = 0, Mid = 0, High = 0 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Amount | 0.6 | 0 to 1 |  |
| Low | 0 | -24 to 24 | dB |
| Mid | 0 | -24 to 24 | dB |
| High | 0 | -24 to 24 | dB |

### Maximizer

As loud as it goes without crackling.

```luau
Engine.Maximizer(Audio, { Amount = 0.5 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Amount | 0.5 | 0 to 1 |  |

### Transient

Sharper or softer starts, longer or shorter ends.

```luau
Engine.Transient(Audio, { Attack = 0.6, Sustain = 0 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Attack | 0.6 | -1 to 2 | positive = punchier |
| Sustain | 0 | -1 to 2 | positive = longer |

### Clarity

Studio polish for speech. Good as the last step.

```luau
Engine.Clarity(Audio, { Amount = 0.6 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Amount | 0.6 | 0 to 1 |  |

## Dirt

### Bitcrush

Old game console sound.

```luau
Engine.Bitcrush(Audio, { Bits = 8, Rate = 11025, Mix = 1 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Bits | 8 | 1 to 16 | fewer = rougher |
| Rate | 11025 | 200 to 48000 | Hz, lower = rougher |
| Mix | 1 | 0 to 1 | 0 = original only, 1 = effect only |

### Distortion

Heavy guitar-amp distortion.

```luau
Engine.Distortion(Audio, { Drive = 0.5, Tone = 0.6, Mix = 1 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Drive | 0.5 | 0 to 1 |  |
| Tone | 0.6 | 0 to 1 | 0 = dark, 1 = bright |
| Mix | 1 | 0 to 1 | 0 = original only, 1 = effect only |

### Overdrive

Softer, warmer breakup.

```luau
Engine.Overdrive(Audio, { Drive = 0.4 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Drive | 0.4 | 0 to 1 |  |

### Fuzz

Square and buzzy.

```luau
Engine.Fuzz(Audio, { Drive = 0.5, Bias = 0.2 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Drive | 0.5 | 0 to 1 |  |
| Bias | 0.2 | 0 to 1 | how uneven it is |

### Foldback

Folds loud peaks back down. Harsh and digital.

```luau
Engine.Foldback(Audio, { Threshold = 0.4, Drive = 2 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Threshold | 0.4 | 0.02 to 1 |  |
| Drive | 2 | 0.1 to 20 |  |

### Warmth

Gentle tube and tape colour.

```luau
Engine.Warmth(Audio, { Amount = 0.5 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Amount | 0.5 | 0 to 1 |  |

### HardClip

Chops off everything over the level.

```luau
Engine.HardClip(Audio, { Level = 0.5 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Level | 0.5 | 0.01 to 1 |  |

### SoftClip

Rounds off everything near the level.

```luau
Engine.SoftClip(Audio, { Level = 0.7 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Level | 0.7 | 0.01 to 1 |  |

### Rectify

Flips the lower half up. Adds an octave.

```luau
Engine.Rectify(Audio, { Amount = 1 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Amount | 1 | 0 to 1 |  |

### Exciter

Adds sparkle to the treble.

```luau
Engine.Exciter(Audio, { Amount = 0.5, Frequency = 3500 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Amount | 0.5 | 0 to 1 |  |
| Frequency | 3500 | 1000 to 12000 | Hz |

### Wavefold

Folds the wave like a synth. Glassy and aggressive.

```luau
Engine.Wavefold(Audio, { Drive = 0.4, Offset = 0 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Drive | 0.4 | 0 to 1 |  |
| Offset | 0 | -1 to 1 | makes it uneven |

### Corrupt

Flips random bits, like a damaged file.

```luau
Engine.Corrupt(Audio, { Chance = 0.4, Strength = 0.6 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Chance | 0.4 | 0 to 1 |  |
| Strength | 0.6 | 0 to 1 |  |

## Movement

### RingMod

Multiplies with a tone. Alien and metallic.

```luau
Engine.RingMod(Audio, { Frequency = 60, Mix = 1, Wave = "Sine" })
```

| Setting | Default | Range | |
|---|---|---|---|
| Frequency | 60 | 0.1 to 8000 | Hz |
| Mix | 1 | 0 to 1 | 0 = original only, 1 = effect only |
| Wave | "Sine" | Sine, Triangle, Saw, Square |  |

### FreqShift

Moves all frequencies by the same Hz. Sounds broken on purpose.

```luau
Engine.FreqShift(Audio, { Hz = 100, Mix = 1 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Hz | 100 | -5000 to 5000 |  |
| Mix | 1 | 0 to 1 | 0 = original only, 1 = effect only |

### Tremolo

Volume wobble.

```luau
Engine.Tremolo(Audio, { Rate = 6, Depth = 0.7, Wave = "Sine" })
```

| Setting | Default | Range | |
|---|---|---|---|
| Rate | 6 | 0.05 to 80 | per second |
| Depth | 0.7 | 0 to 1 |  |
| Wave | "Sine" | Sine, Triangle, Saw, Square |  |

### Vibrato

Pitch wobble.

```luau
Engine.Vibrato(Audio, { Rate = 5.5, Depth = 0.5 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Rate | 5.5 | 0.1 to 40 | per second |
| Depth | 0.5 | 0 to 12 | semitones |

### Chorus

Sounds like several people at once. Stereo.

```luau
Engine.Chorus(Audio, { Rate = 0.6, Depth = 0.5, Mix = 0.5, Voices = 3 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Rate | 0.6 | 0.01 to 10 | per second |
| Depth | 0.5 | 0 to 1 |  |
| Mix | 0.5 | 0 to 1 |  |
| Voices | 3 | 1 to 6 |  |

### Flanger

Jet plane sweep.

```luau
Engine.Flanger(Audio, { Rate = 0.3, Depth = 0.7, Feedback = 0.5, Mix = 0.7 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Rate | 0.3 | 0.01 to 10 | per second |
| Depth | 0.7 | 0 to 1 |  |
| Feedback | 0.5 | -0.95 to 0.95 |  |
| Mix | 0.7 | 0 to 1 |  |

### Phaser

Swirling, watery sweep.

```luau
Engine.Phaser(Audio, { Rate = 0.5, Depth = 0.8, Feedback = 0.5, Stages = 6, Mix = 0.8 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Rate | 0.5 | 0.01 to 10 | per second |
| Depth | 0.8 | 0 to 1 |  |
| Feedback | 0.5 | 0 to 0.92 |  |
| Stages | 6 | 2 to 12 |  |
| Mix | 0.8 | 0 to 1 |  |

### Rotary

A spinning organ speaker. Stereo.

```luau
Engine.Rotary(Audio, { Speed = 1, Drive = 0.3, Mix = 1 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Speed | 1 | 0 to 1.5 | 0 = slow, 1 = fast |
| Drive | 0.3 | 0 to 1 |  |
| Mix | 1 | 0 to 1 | 0 = original only, 1 = effect only |

### Slicer

Chops the sound to a rhythm.

```luau
Engine.Slicer(Audio, { Rate = 8, Pattern = "x-x-x-x-", Depth = 1, Smooth = 0.1 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Rate | 8 | 0.5 to 60 | steps per second |
| Pattern | "x-x-x-x-" | x-x-x-x-, x-xx-xx-, xxx-xxx-, x--x--x-, xx-x-xx-, xxxxxxx- | x = sound, - = silence |
| Depth | 1 | 0 to 1 |  |
| Smooth | 0.1 | 0 to 1 |  |

### Barber

A sweep that seems to rise forever.

```luau
Engine.Barber(Audio, { Rate = 0.6, Mix = 0.8 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Rate | 0.6 | -20 to 20 | Hz |
| Mix | 0.8 | 0 to 1 |  |

### Pump

The volume dips on every beat, like in dance music.

```luau
Engine.Pump(Audio, { Bpm = 120, Depth = 0.8 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Bpm | 120 | 40 to 240 | beats a minute |
| Depth | 0.8 | 0 to 1 |  |

### Scratch

A hand pushes the record back and forth.

```luau
Engine.Scratch(Audio, { Rate = 2.5, Depth = 0.7 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Rate | 2.5 | 0.5 to 10 | pushes per second |
| Depth | 0.7 | 0 to 1 |  |

### PowerCut

The sound slows down to nothing, again and again, as if someone pulled the plug.

```luau
Engine.PowerCut(Audio, { Length = 0.8, Every = 3 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Length | 0.8 | 0.1 to 1.8 | seconds to slow down |
| Every | 3 | 0.2 to 20 | seconds |

## Echo and space

### Echo

Repeats that fade away.

```luau
Engine.Echo(Audio, { Time = 0.3, Feedback = 0.4, Mix = 0.4, Tone = 0.6 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Time | 0.3 | 0.005 to 2 | seconds |
| Feedback | 0.4 | 0 to 0.97 | how many repeats |
| Mix | 0.4 | 0 to 1 | how loud |
| Tone | 0.6 | 0 to 1 | 0 = dark, 1 = bright |

### PingPong

Echoes that jump left and right. Stereo.

```luau
Engine.PingPong(Audio, { Time = 0.25, Feedback = 0.45, Mix = 0.4 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Time | 0.25 | 0.005 to 2 | seconds |
| Feedback | 0.45 | 0 to 0.95 |  |
| Mix | 0.4 | 0 to 1 |  |

### Reverb

Puts the sound in a room. Stereo.

```luau
Engine.Reverb(Audio, { Size = 0.5, Damping = 0.4, Mix = 0.3, PreDelay = 10, Width = 1 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Size | 0.5 | 0 to 1 | 0 = closet, 1 = cathedral |
| Damping | 0.4 | 0 to 1 | how soft the walls are |
| Mix | 0.3 | 0 to 1 |  |
| PreDelay | 10 | 0 to 200 | ms before it starts |
| Width | 1 | 0 to 1 |  |

### Shimmer

A huge reverb whose echoes climb in pitch. Stereo.

```luau
Engine.Shimmer(Audio, { Size = 0.8, Shift = 12, Amount = 0.5, Mix = 0.4 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Size | 0.8 | 0 to 1 |  |
| Shift | 12 | -24 to 24 | semitones per echo |
| Amount | 0.5 | 0 to 0.9 | how much climbs |
| Mix | 0.4 | 0 to 1 |  |

### Room

Real reflections from walls of a room you describe. Stereo.

```luau
Engine.Room(Audio, { Size = 6, Distance = 2, Hardness = 0.5 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Size | 6 | 1.5 to 60 | metres across |
| Distance | 2 | 0.3 to 50 | metres to the speaker |
| Hardness | 0.5 | 0 to 1 | 0 = curtains, 1 = tiles |

### Spring

Boingy spring reverb from old amps. Stereo.

```luau
Engine.Spring(Audio, { Tension = 0.4, Decay = 0.6, Mix = 0.4 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Tension | 0.4 | 0 to 1 |  |
| Decay | 0.6 | 0 to 0.92 |  |
| Mix | 0.4 | 0 to 1 |  |

### Distance

Moves the speaker further away. Stereo.

```luau
Engine.Distance(Audio, { Meters = 10, Room = 0.5 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Meters | 10 | 0 to 200 |  |
| Room | 0.5 | 0 to 1 | how much echo there is |

### Doubler

Two extra takes of your voice, left and right. Stereo.

```luau
Engine.Doubler(Audio, { Detune = 12, Delay = 18, Width = 1 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Detune | 12 | 0 to 100 | cents |
| Delay | 18 | 1 to 60 | ms |
| Width | 1 | 0 to 1 |  |

### Cloud

Many tiny copies floating around. Stereo.

```luau
Engine.Cloud(Audio, { Size = 0.15, Density = 0.4, Pitch = 0, Mix = 0.6 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Size | 0.15 | 0.02 to 0.6 | seconds |
| Density | 0.4 | 0 to 1 |  |
| Pitch | 0 | 0 to 24 | how much copies differ, in semitones |
| Mix | 0.6 | 0 to 1 |  |

### Delay

Moves the sound later. No repeats.

```luau
Engine.Delay(Audio, { Time = 0.2 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Time | 0.2 | 0 to 2 | seconds |

### Stutter

Repeats short slices.

```luau
Engine.Stutter(Audio, { Length = 0.09, Repeats = 2 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Length | 0.09 | 0.005 to 1 | seconds |
| Repeats | 2 | 1 to 16 |  |

### Backwards

Plays small pieces in reverse, live.

```luau
Engine.Backwards(Audio, { Length = 0.3, Mix = 1 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Length | 0.3 | 0.02 to 1 | seconds |
| Mix | 1 | 0 to 1 | 0 = original only, 1 = effect only |

### Glitch

Random digital skips.

```luau
Engine.Glitch(Audio, { Chance = 0.3, Length = 0.12 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Chance | 0.3 | 0 to 1 |  |
| Length | 0.12 | 0.01 to 0.5 | seconds |

### Bounce

Echoes that come faster and faster, like a ball that is let go.

```luau
Engine.Bounce(Audio, { Time = 0.32, Bounce = 0.75, Mix = 0.6 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Time | 0.32 | 0.05 to 1 | seconds until the first one |
| Bounce | 0.75 | 0.3 to 0.9 | how long it keeps going |
| Mix | 0.6 | 0 to 1 |  |

### Canyon

Late, dark echoes from walls far away. Stereo.

```luau
Engine.Canyon(Audio, { Size = 0.5, Mix = 0.6 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Size | 0.5 | 0 to 1 |  |
| Mix | 0.6 | 0 to 1 |  |

### Strings

Strings that ring along with the sound.

```luau
Engine.Strings(Audio, { Pitch = 110, Chord = "Octaves", Ring = 0.95, Mix = 0.5 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Pitch | 110 | 50 to 800 | Hz of the lowest string |
| Chord | "Octaves" | Octaves, Power, Major, Minor, Dream | how they are tuned |
| Ring | 0.95 | 0 to 0.995 | how long they ring |
| Mix | 0.5 | 0 to 1 |  |

## Noise and faults

### AddNoise

Adds hiss.

```luau
Engine.AddNoise(Audio, { Amount = 0.05, Color = "Pink", Follow = false })
```

| Setting | Default | Range | |
|---|---|---|---|
| Amount | 0.05 | 0 to 1 |  |
| Color | "Pink" | White, Pink, Brown |  |
| Follow | false | true or false | true = only while there is sound |

### Crackle

Old vinyl pops.

```luau
Engine.Crackle(Audio, { Amount = 0.5, Density = 0.4 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Amount | 0.5 | 0 to 2 |  |
| Density | 0.4 | 0 to 1 |  |

### Hum

Mains buzz from a bad cable.

```luau
Engine.Hum(Audio, { Frequency = 50, Amount = 0.05 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Frequency | 50 | 20 to 400 | Hz |
| Amount | 0.05 | 0 to 1 |  |

### Dropouts

The connection keeps cutting out.

```luau
Engine.Dropouts(Audio, { Chance = 0.2, Length = 0.06 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Chance | 0.2 | 0 to 1 |  |
| Length | 0.06 | 0.002 to 1 | seconds |

### Tape

Wobbly cassette speed.

```luau
Engine.Tape(Audio, { Wow = 0.5, Flutter = 0.3 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Wow | 0.5 | 0 to 1 | slow wobble |
| Flutter | 0.3 | 0 to 1 | fast wobble |

### PhoneLine

The exact band and format real phone networks use.

```luau
Engine.PhoneLine(Audio, { Line = "Landline", Noise = 0.4 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Line | "Landline" | Landline, Mobile, Satellite |  |
| Noise | 0.4 | 0 to 1 |  |

### LowBitrate

The watery sound of a tiny MP3 or a bad call.

```luau
Engine.LowBitrate(Audio, { Quality = 0.25, Mix = 1 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Quality | 0.25 | 0 to 1 | lower = worse |
| Mix | 1 | 0 to 1 | 0 = original only, 1 = effect only |

### Shortwave

A far-away radio station that keeps fading.

```luau
Engine.Shortwave(Audio, { Drift = 0.4, Static = 0.5 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Drift | 0.4 | 0 to 1 |  |
| Static | 0.5 | 0 to 1 |  |

### Bubbles

Bubbles that rise while you talk.

```luau
Engine.Bubbles(Audio, { Amount = 0.7, Size = 0.4 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Amount | 0.7 | 0 to 1 |  |
| Size | 0.4 | 0 to 1 |  |

### Wind

Wind blowing into the microphone. Stereo.

```luau
Engine.Wind(Audio, { Amount = 0.4, Gusts = 0.5 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Amount | 0.4 | 0 to 1 |  |
| Gusts | 0.5 | 0 to 1 |  |

## Stereo

### Pan

Moves the sound left or right.

```luau
Engine.Pan(Audio, { Position = 0 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Position | 0 | -1 to 1 | -1 = left, 1 = right |

### AutoPan

Moves from side to side by itself.

```luau
Engine.AutoPan(Audio, { Rate = 0.5, Depth = 0.9 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Rate | 0.5 | 0.01 to 20 | per second |
| Depth | 0.9 | 0 to 1 |  |

### Widen

Makes stereo wider or narrower.

```luau
Engine.Widen(Audio, { Amount = 1.5 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Amount | 1.5 | 0 to 2 | 0 = mono, 1 = unchanged |

### Place

Puts the sound somewhere around your head.

```luau
Engine.Place(Audio, { Angle = 90, Distance = 1 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Angle | 90 | -180 to 180 | 0 = front, 90 = right, 180 = behind |
| Distance | 1 | 0.3 to 20 | metres |

### Orbit

Circles around your head.

```luau
Engine.Orbit(Audio, { Rate = 0.2, Distance = 1 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Rate | 0.2 | 0.01 to 5 | rounds per second |
| Distance | 1 | 0.3 to 20 | metres |

### Mono

Joins left and right.

```luau
Engine.Mono(Audio)
```

### SwapSides

Swaps left and right.

```luau
Engine.SwapSides(Audio)
```

### VocalCut

Takes out what is the same on both sides, usually the singer. Needs a stereo recording.

```luau
Engine.VocalCut(Audio, { Amount = 1 })
```

| Setting | Default | Range | |
|---|---|---|---|
| Amount | 1 | 0 to 1 |  |

### Invert

Flips the wave upside down.

```luau
Engine.Invert(Audio)
```

## Combine

### Mix

Adds sounds together. `nil` is skipped.

```luau
Engine.Mix(...: Audio?) -> Audio
```

### Blend

0 = only A, 1 = only B.

```luau
Engine.Blend(A: Audio, B: Audio, Amount: number) -> Audio
```

### Subtract

A without B.

```luau
Engine.Subtract(A: Audio, B: Audio) -> Audio
```

### Multiply

One sound shapes the other.

```luau
Engine.Multiply(A: Audio, B: Audio) -> Audio
```

### Duck

Turns `Audio` down while `Key` is loud.

```luau
Engine.Duck(Audio: Audio, Key: Audio, Amount: number?) -> Audio
```

## Make sound

### Tone

A steady tone, as long as `Like`.

```luau
Engine.Tone(Like: Audio, Options: { Frequency: number?, Wave: string?, Level: number? }) -> Audio
```

### Noise

Noise, as long as `Like`.

```luau
Engine.Noise(Like: Audio, Options: { Color: string?, Level: number? }) -> Audio
```

### Silence

Nothing, as long as `Like`.

```luau
Engine.Silence(Like: Audio) -> Audio
```

## Measure

### Level

Loudness from 0 to 1.

```luau
Engine.Level(Audio: Audio) -> number
```

### Loudness

Loudness in dB.

```luau
Engine.Loudness(Audio: Audio) -> number
```

### IsSpeaking

True while there is sound above the threshold (dB).

```luau
Engine.IsSpeaking(Audio: Audio, Threshold: number?) -> boolean
```

### PitchOf

Pitch in Hz, or nil for silence and noise.

```luau
Engine.PitchOf(Audio: Audio) -> number?
```

### Spectrum

Loudness of each frequency band, low to high.

```luau
Engine.Spectrum(Audio: Audio, Bands: number?) -> { number }
```

### Length

Length in seconds.

```luau
Engine.Length(Audio: Audio) -> number
```

## Your own effects

### Extract

Unpacks audio into tables of numbers you can change.

```luau
Engine.Extract(Audio: Audio) -> AudioInfo
```

### Rebuild

The opposite of Extract.

```luau
Engine.Rebuild(Info: AudioInfo) -> Audio
```

### Memory

A table that is remembered between blocks. Use it for filters you write yourself.

```luau
Engine.Memory(Audio: Audio) -> { [any]: any }
```

### Time

Seconds since Voxshift started.

```luau
Engine.Time() -> number
```

### NoteToHz

"A4" gives 440.

```luau
Engine.NoteToHz(Note: string) -> number
```

## Sounds only

### Speed

2 = twice as fast and higher, like a record.

```luau
Engine.Speed(File: AudioFile, Factor: number) -> AudioFile
```

### Stretch

2 = twice as long, same pitch.

```luau
Engine.Stretch(File: AudioFile, Factor: number) -> AudioFile
```

### Reverse

Plays backwards.

```luau
Engine.Reverse(File: AudioFile) -> AudioFile
```

### Trim

Keeps only this part, in seconds.

```luau
Engine.Trim(File: AudioFile, Start: number, End: number?) -> AudioFile
```

### TrimSilence

Cuts silence off both ends.

```luau
Engine.TrimSilence(File: AudioFile, Threshold: number?) -> AudioFile
```

### FadeIn

Starts quiet.

```luau
Engine.FadeIn(File: AudioFile, Seconds: number) -> AudioFile
```

### FadeOut

Ends quiet.

```luau
Engine.FadeOut(File: AudioFile, Seconds: number) -> AudioFile
```

### Normalize

Makes it as loud as possible without clipping.

```luau
Engine.Normalize(File: AudioFile, PeakDb: number?) -> AudioFile
```

### Pad

Adds silence, in seconds.

```luau
Engine.Pad(File: AudioFile, Before: number, After: number?) -> AudioFile
```

### Repeat

Plays it several times in a row.

```luau
Engine.Repeat(File: AudioFile, Times: number) -> AudioFile
```

### Join

Plays B after A.

```luau
Engine.Join(A: AudioFile, B: AudioFile) -> AudioFile
```

### Overlay

Plays B on top of A, starting at a second.

```luau
Engine.Overlay(A: AudioFile, B: AudioFile, At: number?) -> AudioFile
```
