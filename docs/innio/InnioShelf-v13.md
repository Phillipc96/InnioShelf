# InnioShelf v13 on the Y2

In Classic, open **Home → InnioShelf**, just above **Music**. Scroll with the wheel, press Center to select and press Menu to go back. The settings below are inside InnioShelf. For a new sign-in, enter your usual Audiobookshelf HTTPS address and credentials under **Settings → Server Setup**.

This custom USB update uses Y2Linux Beta 9.3.69. Back up important files before installing. Skip the official **Update Now** button to keep InnioShelf. Official updates replace the customized player. Opening a downloaded book’s details now starts preparing the audio in the background. You can back out without changing what was playing. After a normal shutdown, press Play on Home to resume the last local book you played.

## Choose where to save audiobooks

Open **InnioShelf → Settings → Download Location**. Check the separate internal and microSD free-space readings. The previous single reading was for internal storage.

- **Prefer microSD** is the default. New audiobooks go to a writable card. Without one, downloads use internal storage. A full writable card will trigger a space warning.
- **microSD Only** keeps downloads off internal storage even if you forget the card.
- **Internal Storage** keeps new downloads on the player.

A healthy card can stay protected while idle. InnioShelf requests temporary write access for downloads, moves and deletions. If access is denied, check the card status in system storage settings before retrying.

Existing books stay where they are. To move internal audiobooks, pause playback and wait for active transfers to finish. Open **InnioShelf → Downloads** and select **Move to microSD**, then confirm **Move Audiobooks**. Keep the player powered and the card inserted until the move finishes. The player verifies each copy before removing the internal audio. EPUBs, history and settings stay internal. Reinsert the original card to access books saved on it.

If a previous transfer failed, open **Settings → Manage Downloads → Resume Queue**. Changing locations can restart a partial transfer. v13 checks the file size directly with the server before relying on the catalog. If both live size checks fail, outdated catalog sizes can still cause errors.

## Find a book

**Search** checks titles, authors, narrators and series across your libraries. Browse **Recently Added**, **Series**, **Authors**, **Narrators**, **Genres**, **All Books** or **Collections**. Open **Book Details** for the description and publication date when available.

Hold Center on a section or in a book list for **View Options**. Each section remembers your choices.

- Switch between **Titles** and **Cover Art**. Sort by title or length in either direction. **Use Default** follows **Settings → Default Sort**, initially **Section Order**.
- Choose **Finished**, **Unfinished**, **Unstarted** or **In Progress**. **Unfinished** includes unstarted books. **Any Progress** clears this filter.
- **Series Order** follows book numbers. **Next in Series** opens the next numbered audiobook in the same library.

For EPUBs, enable **Only Show Ebooks**. Choose **Read Ebook** or **Download Ebook** without downloading audio. Turn the wheel to change pages and press Center to toggle text size. The Y2 saves your place locally.

## Listen now or save for later

| On a book’s screen | What happens |
| --- | --- |
| **Stream** | Buffers the next part and retries brief interruptions. Requires Wi-Fi and server support for byte ranges. |
| **Download & Play** | Starts playback after downloading if you stay on that screen. |
| **Download Only** | Queues the book without starting playback. |
| **Play** | Opens the saved audiobook directly. |

Offline, **Continue Listening** shows downloaded audiobooks in progress. **Downloads** also includes saved EPUBs.

**Settings → Manage Downloads** shows free space and up to 250 queued books. The queue survives restarts. Transfers run one at a time and reserve 256 MiB of free space. **Pause Queue** keeps partial files for **Resume Queue**. If retries run out, check Wi-Fi and free space, then choose **Resume Queue**. Resuming partway through a file needs server support for byte ranges. **Cancel Download** discards the partial transfer.

On a new setup both automatic downloads are off. Enable **Auto-download Continue Listening** in **Settings** to save missing books, or **Auto-download Next Book** to queue the next numbered title as you listen. You can also hold Center on **Continue Listening** or **Series** to change the corresponding option. Background transfers wait during active or paused streams.

**Delete Download** removes only local audio. **Reset Playback** requires Wi-Fi, resets progress across devices and then offers **Keep Download** or **Delete Download**.

## While listening

Hold Center on **Now Playing** for **Chapters**, **Speed**, **Add Bookmark**, **Bookmarks** or **Sleep Timer**. Choose **End of Chapter** to pause at the next boundary. New downloads use chapter names and timing from Audiobookshelf when available. Older downloads can recover embedded chapters after playback starts.

Time left accounts for playback speed. A three-hour stretch at 1.5× shows two hours remaining. Bookmarks keep their original positions when you change speed.

Under InnioShelf **Settings** you can adjust these defaults.

- **Default Playback Speed** starts at 1× and ranges from 0.5× to 2×. **Remember Speed Per Book** starts on.
- **Playback Options** lets you change **Skip Back** and **Skip Forward** from chapters to 5–120 second presets. **Voice Boost** and **Skip Silence** start off.
- **Night Sleep Timer** starts off. Choose a **Timer Length** of 5–120 minutes to activate it during the selected hours, initially 10 PM to 6 AM.

Offline progress, bookmarks and **Mark as Finished** changes sync after reconnection. **Mark as Unfinished** clears the book’s progress. Check **Settings → Listening History → Sync Now** for sync status. Listening history counts time spent listening and excludes time skipped.

When the Y2 detects conflicting positions more than 15 seconds apart, open **Choose Resume Point**. Compare the times and select **This Y2** or **Audiobookshelf** to resume. If you switch devices often, sync before choosing a book.

## Optional home connection

At home, select **Settings → Home Wi-Fi → Use Current Wi-Fi**. Enter a **Local HTTPS Address** such as `https://192.168.1.10:8443` without a path. The local server needs a trusted TLS certificate for **your usual server hostname**. The Y2 uses your regular address elsewhere or if the local connection fails.

## First checks on your player

1. Check the card reading and retry the previously failing title. After it finishes, leave Wi-Fi off and switch between two downloads. Check the cover, chapter, resume point and delay until you hear audio.
2. Reconnect, use **Download Only** on another book, pause the queue and resume. Check that playback stays on your current book.
3. Add a bookmark, sync and check your other client. Try the timer and audio options one at a time.

These checks still need the physical Y2 and your server. For the update, use the preserve-data ZIP and keep a separate backup of anything irreplaceable.
