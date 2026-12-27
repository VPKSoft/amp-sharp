# Main window

![The main window](images/main-window.png)

## Playback

The buttons from left to right:

- **Previous track** goes back to what was played before.
- **Play** or **Pause**.
- **Next track** plays the next one from the queue. If the queue is empty, the next one comes from the album.
- **Show queue** shows only the queued tracks in the list, in their playing order.
- **Shuffle** selects tracks at random. The [preferences](preferences.md) decide which tracks are favoured.
- **Stack queue** keeps the queue going forever. See [Queues](queues.md).

Click the name of the playing track to find it in the list. The time shows how much of the track is left. The cover image is shown if the track has one, and clicking it makes it larger.

## Volume and rating

- The slider with the loudspeaker is the volume of amp#.
- The slider with the note is the volume of the playing track only. Use it for tracks that are quieter or louder than the others. It is remembered.
- The stars are the rating of the playing track. Clicking the same rating again removes it.

Hold <kbd>Ctrl</kbd> (<kbd>⌘</kbd> on macOS) while changing the track volume or the rating to change the selected tracks instead of the playing one.

## Search

Start typing, and the list shows the tracks that match. All words must be found, in any order. They are searched in the names, the tags, the lyrics and the file names. <kbd>Esc</kbd> empties the search.

You can also search by year, or by the date when the file was created:

| Search | Finds |
|---|---|
| `abba gold` | Tracks that have both words |
| `y:1990` | Tracks from 1990 |
| `y:>=1990&<2000` | Tracks from the 1990s |
| `>2024-12-31` | Files created after 2024 |
| `>=1.1.2024&<1.2.2024` | Files created in January 2024 |

When you haven't used amp# for 30 seconds, the list shows the playing track even if the search would hide it. Your search comes back when you return.

## Track list

- Double-click a track, or press <kbd>Enter</kbd>, to play it.
- Select several tracks with <kbd>Ctrl</kbd> or <kbd>Shift</kbd>.
- Click **Rating** to sort by rating. The third click returns the normal order.
- Drag the column titles to change their order.
- The columns **Q** and **\*** show the position in the queue and in the alternate queue.
- <kbd>F2</kbd> gives the track another name in amp#. The file doesn't change, and an empty name restores the original one.
- <kbd>Delete</kbd> removes the selected tracks from the album. The files stay on the disk.

The bottom of the window shows the number of queued, shown and all tracks, and the audio device.
