# Colour plan

Voxshift uses colour for one thing: **where a sound comes from**.

| Colour | Means | Where you see it |
|---|---|---|
| Coral | Your voice | Voice Changer, mic button, Voices.luau, signal strip |
| Yellow | Soundboard | Pads, Beats, Add sounds, Sounds.luau, signal strip |
| Blue | Speech | Text to Speech, signal strip |
| Green | Good, go ahead | Save, Submit, output level |
| Red | Needs attention | Errors, not connected, Delete |

Everything else is a quiet background, so those colours stand out. Dark is the default theme. The other themes change the background and keep the meanings.

All values are in `src/ui/theme.rs`.

| Theme | Sidebar | Background | Panel | Raised | Hover | Line | Text | Muted text |
|---|---|---|---|---|---|---|---|---|
| Dark | `#161719` | `#1D1E21` | `#26272B` | `#303237` | `#3C3F45` | `#44474E` | `#F2F3F5` | `#B4B7BE` |
| Black | `#000000` | `#080809` | `#141416` | `#1F2023` | `#2C2D31` | `#37393E` | `#F2F3F5` | `#AEB1B8` |
| Aqua | `#0F2127` | `#152B32` | `#1B353D` | `#23424B` | `#2C4F59` | `#31555F` | `#EDF5F2` | `#A3BDBE` |
| Grape | `#1A1326` | `#221A31` | `#2C223E` | `#382C4E` | `#463861` | `#50416D` | `#F4F0FA` | `#C0B4D2` |
| Forest | `#121C16` | `#19271F` | `#213228` | `#2B4034` | `#365041` | `#3F5B4B` | `#EEF5F0` | `#ABC1B3` |
| Cocoa | `#1E1614` | `#281E1B` | `#342825` | `#413330` | `#50403C` | `#5A4945` | `#F8F1EE` | `#CDBBB5` |
| Light | `#E3E5E8` | `#F3F4F6` | `#FFFFFF` | `#E7E9ED` | `#D9DCE1` | `#C9CDD4` | `#1B1D21` | `#565B65` |

| Theme | Voice | Sound | Speech | Good | Bad |
|---|---|---|---|---|---|
| All dark themes | `#FF8F6B` | `#FFC857` | `#8FC7FF` | `#6FD69A` | `#FF7D7D` |
| Light | `#C4441F` | `#946500` | `#1D66AE` | `#1B7A47` | `#B92F2F` |

Fonts: Barlow for the app, JetBrains Mono for code. Icons: Phosphor.
