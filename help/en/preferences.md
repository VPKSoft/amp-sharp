# Preferences

**Tools → Preferences** has four tabs. The changes take effect when you press **Ok**.

## General

The language, the dark mode, and what the main window shows: the visualizer, the cover image and the rating column. **Save window position** opens the window where you left it.

## Playback

![Playback preferences](images/preferences-playback.png)

### Shuffle

Each track belongs to one of four groups:

| Group | Tracks |
|---|---|
| High-rated tracks | Your rating is 3 stars or more |
| Low-rated or skipped tracks | Your rating is 2 stars or less, or you skip the track at least as often as you listen to it |
| Tracks played to the end | You usually listen to the whole track |
| New tracks | Not played or skipped yet |

The sliders decide how often the shuffle selects from each group. They are together always 100 %, so moving one changes the others. The number of tracks in a group doesn't matter: with a share of 45 %, almost every second track is a high-rated one, even if you have only rated a few.

**Don't repeat the last files** prevents hearing the same tracks again too soon. If a group is so small that it can't get its share because of this, amp# tells you how much it can get.

If you turn off **Favour tracks in the shuffle**, all tracks are equally likely.

### Other settings

- **Skipped if played less than** decides when changing the track counts as skipping it.
- **Scramble in the stack queue** is how much of the end of the [stack queue](queues.md) gets a new order after each track.
- **Stop after files that can't be played** is how many such files in a row stop the playback.
- **When the queue ends** can continue with the album, stop, bring back the queue you put aside, or close amp#.

## Quiet hours

Pauses the playback or lowers the volume every day at the same time. The time can continue past midnight, for example from 23:00 to 08:00.

## Track names

![Track name preferences](images/preferences-names.png)

The template makes the names in the track list from the tags. The examples show the result at once.

| Text | Meaning |
|---|---|
| `{artist}`, `{album}`, `{title}`, `{year}` | From the tags |
| `{track}` | The track number. `{track:00}` always has at least two digits |
| `{file}` | The name of the file |
| `{folder}` | The name of the folder |

When a tag is missing, the brackets and the separator around it are left out. If the result is too short or has no letters, the name of the file is used.

The template doesn't affect tracks that you have named yourself with <kbd>F2</kbd>.
