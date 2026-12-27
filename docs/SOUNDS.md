# Soundboard and catalog

## The sounds you start with

A new project has 15 real recordings from Freesound: people, animals and things. All of them are CC0, so you can use them anywhere, videos included. `audio/CREDITS.md` names everyone who made them.

## Playing

- The round button in the corner of a tile plays the sound. Press it again to stop it.
- Hold Shift while you press it, and only you hear it.
- **Stop all** is always at the top right. It silences everything, speech too. The red button at the bottom left does the same on every tab. You can give it a hotkey in Settings.
- Click the rest of the tile to open its settings on the right.
- Right-click a tile for quick actions.

## Several sounds at once

- Hold **Ctrl** and click sounds to select them. On a Mac, hold **Cmd**.
- Hold **Shift** and click to select everything in between.
- Right-click one of them to delete all of them, move them to another group or change their category. **Undo** brings them back.
- **Esc** selects none.

## Groups

The Soundboard opens with your sound groups. A group is a board of its own, like a folder on a phone. The tile shows some of the sounds inside.

- Click a group to open it. **All groups** at the top brings you back.
- Voxshift remembers which group was open.
- **New group** makes one. Right-click a group to rename, move or delete it. If you delete a group, its sounds move to **Default**.
- Every sound is in exactly one group. New sounds go into the group that is open, or into **Default**.
- To move a sound, right-click it and choose **Move to group**.
- Searching on the first screen looks through all groups. Inside a group it only looks there.

## Categories

Categories sort the sounds inside one group. **+ Category** makes one, and you put sounds in it with a right-click or in their settings. Click the name above a category to fold it away.

## Settings of one sound

Every change is heard at once, even while the sound plays. It is saved as a tag above the sound in `Sounds.luau`, so you can also write it by hand.

| Setting | Tag | Example |
|---|---|---|
| Name | `@name` | `@name Air horn` |
| Description | `@description` | |
| Picture or icon | `@icon` | `@icon ghost` or `@icon audio/icons/cat.png` |
| Audio file | `@file` | `@file audio/horn.mp3` |
| Group | `@group` | `@group Memes`. Leave it out for Default |
| Category | `@category` | `@category Animals` |
| Favourite | `@favorite` | `@favorite yes` |
| Key | `@hotkey` | `@hotkey Ctrl+1` |
| Only while the key is held | `@hold` | `@hold yes` |
| Pressing it again | `@again` | `restart`, `overlap`, `stop` or `pause` |
| Stop other sounds | `@solo` | `@solo yes` |
| Repeat | `@loop` | `@loop yes` |
| How often | `@loops` | `@loops 3`. Leave it out to repeat until stopped |
| Wait between | `@gap` | `@gap 0.5` seconds |
| Volume | `@volume` | `@volume 80%` |
| Speed, same pitch | `@speed` | `@speed 1.25` |
| Pitch, same speed | `@pitch` | `@pitch -5` semitones |
| Left and right | `@pan` | `-1` is left, `1` is right |
| Backwards | `@reverse` | `@reverse yes` |
| Start and end | `@start`, `@end` | `@start 0.4` seconds |
| Fades | `@fadein`, `@fadeout` | `@fadeout 1.5` seconds |
| Who hears it | `@output` | `me` or `others`. Leave it out for everyone |
| Mute your mic meanwhile | `@mutemic` | `@mutemic yes` |
| Turn your mic down meanwhile | `@duck` | `@duck 60%` |
| Voices on the sound | `@voices` | `@voices mix` or `@voices 8, 12` |

## Pictures

If an audio file has a picture inside, like an album cover, Voxshift shows it. No setup needed. This works for mp3, flac, m4a, ogg and wav files.

Click the picture in the sound's settings to change it. The new picture is saved inside the audio file when that type can hold one. If not, it is saved as a png in `audio/icons` and `@icon` points to it.

## Catalog

Search, click a sound to hear it (only you hear it), and press **+** to add it. The file goes into your project, and the picture from the site goes inside the audio file.

| Site | What you find there |
|---|---|
| MyInstants | Meme buttons made by its users |
| Freesound | Real recordings, all with a Creative Commons licence |

Voicemod is not in the list, because it has no public way for other programs to use its sounds.

**Please note:** many meme sounds are cut from films, games and songs. Nobody checks who owns them. That is usually fine among friends, but think twice before you use one in a video or a stream. Freesound shows a licence for each sound:

| Licence | What it means |
|---|---|
| CC0 | Free for anything |
| CC BY | Free, but name the author |
| CC BY-NC | Name the author, and don't make money with it |

Voxshift searches Freesound through Openverse, because that needs no account.
