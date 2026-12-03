# Changelog

User-visible changes for each release. The release workflow copies a version's section into its
release notes and stops if the version has no entry.

## 0.1.0-beta.13

* Fixed: on Android, holding the S Pen's side button did nothing: the pen neither drew nor erased.
  Now it erases. Press the button before the pen touches the screen; pressing it partway through a
  stroke doesn't switch.

## 0.1.0-beta.12

* New: an infinite canvas of ruled paper works like a note. As a text box gets longer while you
  type, the drawings and text below it move down to make room, and move back up when it gets
  shorter. Strokes close together move as one drawing, and ink that touches a text box moves with
  it. After you draw, drag the grip under the drawing to open or close the space below it. The
  ruled column also stays in the middle of the window now: it only scrolls up and down. See the
  manual's chapter on pages and the infinite canvas.
* New: Penroam opens where you left off: the folder you were looking at, or the notebook and page
  you had open, scrolled and zoomed as you left it.
* Changed: where a finger moves the page, one finger scrolls up and down and keeps going for a
  moment when you flick it (except in the ePaper theme). Moving sideways or zooming takes two
  fingers.
* Changed: on a phone, notebooks open with the pan tool, so a finger scrolls and a tap on text
  starts typing. Choose the pen to draw with your finger.
* Changed: search indexing now runs on battery by default, so new pages are searchable straight
  away. Turn on **Wait while on battery** in **Settings → Search** to index only while charging.
  On phones and tablets, indexing waits while Low Power Mode or Battery Saver is on; that's a
  separate setting, on by default.
* New: the iPhone and iPad beta is open to everyone on TestFlight.
* Fixed: on phones, the on-screen keyboard covered the editor's toolbar and its text formatting
  controls.
* Fixed: library covers could stop appearing for the rest of a session after one cover failed to
  draw.

## 0.1.0-beta.11

* New: Penroam Cloud now offers shared notebooks. Share one from **Share notebook…** in its **⋮**
  menu. See the manual's chapter on shared notebooks.
* New: select several notebooks in the library and move them to the trash or to a folder in one go.
  Click the select button at the top of the library, or **Select** in a notebook's **⋮** menu, then
  tick the cards you want. **Undo** brings back everything you trashed. `Ctrl+A` selects every
  notebook in the open folder and `Esc` stops selecting.
* New: while a device's first sync runs, the library says so and the sync icons spin. A first sync
  can bring over a whole library and take a few minutes, and the app used to look stuck meanwhile.
* New: the Android beta is open to everyone on Google Play.
* Fixed: comment markers and outlines vanished into the page in the dark theme.
* Fixed: after sync was turned off, **Settings → Sync** could still show you as signed in, with a
  **Connect** button that could only fail.
* Fixed: turning sync off on Windows could fail when another program had just opened one of its files.

## 0.1.0-beta.10

* New: shared notebooks. Share a notebook from **Share notebook…** in its **⋮** menu and invite people
  by their verified email address as editors, commenters or viewers. Notebooks shared with you appear
  under **Shared with me**. Everyone can work offline; changes merge when you're back online, and
  two people typing in the same text block keep both their text. While you're both online you see
  who else is in the notebook and where they are. Shared notebooks have comments with mentions and
  notifications, an activity list that shows who changed what, and version history with a restore
  preview that keeps other people's newer work. Shared notebooks need a sync server that offers
  them: **Penroam Cloud doesn't offer sharing yet** and will turn it on after testing, so until then
  **Share notebook…** only explains that the server doesn't support it. See the manual's chapters on
  shared notebooks, comments, and history and activity.
* Changed: restoring an earlier version now shows a preview of exactly what will change before
  anything is touched, for a page or the whole notebook. You can untick parts of it. In your own
  notebooks the default still puts everything back as it was; pages made since go to the trash.
* New: **Keep both as copies** in the sync conflicts window keeps the version shown and adds the
  other one as a copy next to it. Keeping the version shown now also ends the conflict on your other
  devices, which it didn't always do before.
* New: exports of shared notebooks can include comments and who wrote what. Both are off unless you
  tick them.
* Fixed: a notebook that arrived from another device showed no cover in the library until you
  opened it on this one. The library now draws missing covers itself, and redraws a cover when a
  synced change alters the page.

## 0.1.0-beta.9

* New: an on-screen ruler for straight lines. Show it with the **Ruler** button in the toolbar or
  `R`, drag it into place, and turn it with its centre dial, two fingers, or `[` and `]`. It
  clicks into place every 15°, and its ticks measure the page in centimetres at any zoom. A pen
  or highlighter stroke that starts along an edge follows that edge. On BOOX and iPad the
  device's own pen layer is off while the ruler is shown, so ink can feel a little slower then.
* New: the first time you open Penroam, a short guided tour shows you the library and then your
  first notebook. Take it again from **Settings → General**.
* New: the notice about a new version now stays until you close it, and has an **Update** button
  that installs the new version and shows how the download is going.
* New: **Compare plans** in **Settings → Sync**, where your build can sell a plan, opens a window
  that sets the free storage beside each Penroam Cloud plan and lists what every plan includes.
* New: duplicate a notebook with **Duplicate** in the **⋮** menu on its card. The copy is called
  "*title* (copy)" and goes in the same folder, or the same vault. It has every page and
  attachment, but starts with an empty trash and no version history.
* Fixed: on Android phones, the pen toolbar at the bottom sat on the system navigation area, so
  swiping along it could switch apps or go home. The toolbar, dialogs and notices now stay clear
  of the navigation bar and the gesture area.
* Fixed: on Android devices with an older system WebView, PDFs could fail to show.
* Fixed: clearing the search box while a search was running left the spinner turning.
* Improved: you can keep writing while a notebook is exported, printed or backed up. An export or
  backup saves each page as it was when it got to that page.
* Improved: looking through a few pages no longer makes Penroam stop to save the page you're
  editing, and opening or searching very large pages holds up your writing less.

## 0.1.0-beta.8

* Fixed: in the dark theme, text you were typing or editing showed black on the black paper.
  It now shows in the same colours as the rest of the page.
* Fixed: in the dark theme, selected text and a table's selected cells were tinted almost black.
  They now get a lighter tint that stands out on the black paper.

## 0.1.0-beta.7

* New: infinite canvases. A canvas is a page with no edges: write, type and pan in any direction
  and it grows with you, on blank, grid or dotted paper. Ruled paper keeps the page's width,
  header and margin line and goes on downward for as long as you write. Tick **Infinite canvas**
  when you create a notebook, or use **Page template → Infinite canvas** to switch a notebook
  either way. Turning it off shows the pages as sheets again without changing anything on them.
* A canvas notebook can still have several pages, each a canvas of its own. The page sidebar
  starts closed there. When you turn the canvas on for a notebook with several pages, you can keep
  them or combine them onto one canvas, one below the other; the emptied pages go to the
  notebook's trash.
* On a canvas, **Import PDF onto this canvas** puts a whole PDF on the open page, below what's
  already there. Its text is searchable, and **Undo** takes it off again.
* Annotated PDF export and printing lay a canvas out on pages of the notebook's paper size,
  breaking between lines where they can; on ruled paper only the first page has the header. PNG
  and SVG export give one picture of the whole canvas.
* Devices still on an older version show canvas notebooks as ordinary pages, and ask to be updated
  once a notebook is switched to or from a canvas.
* New: spreadsheets in notes. A table in a text box becomes a grid while you edit: type into
  cells, move with `Tab`, `Enter` and the arrow keys, fill down with `Ctrl+D`, and copy and paste
  blocks of cells to and from other spreadsheet apps. Tables keep the box's font, so handwritten
  tables stay handwritten, and they are still saved as ordinary Markdown tables.
* Cells starting with `=` are formulas (`=B2*C2`, `=SUM(B2:B5)`, with `AVERAGE`, `MIN`, `MAX`,
  `COUNT`, `PRODUCT`, `ROUND` and `ABS`), and the page and PDF exports show their results. Click a
  cell while writing a formula to put in its reference. `[ ]` and `[x]` cells are checkboxes you
  can tick in the grid or on the page.
* Numbers can be money (`$9.99`, `$ 9.99`, `9.99 €`, `($9.99)` for a negative amount, in `$`,
  `€`, `£` or `¥`), percentages or plain numbers with thousands separators, and dates are
  `2026-11-10` or `11/10/2026`.
* Each column header has a hand-drawn sort arrow: tap it to sort by that column, and again to sort
  the other way. Sorting understands numbers, money, dates and checkboxes, and keeps a totals row
  in place. The menu next to the arrow aligns, formats, inserts and deletes columns, and the
  filter row hides rows by text, numbers, dates or checkboxes while you work.
* The bar above a table formats the selected cells: bold, italic, strikethrough, currency,
  percentage, thousands separators, decimals and alignment. The main toolbar's bold, italic and
  strikethrough buttons format cells too, and a bold number still counts as a number.
* Devices still on an older version show a table's formulas as written, not their results.
* New: handwritten text. Text boxes can use a handwritten font (Excalifont) or the formatted font
  used until now, picked with the two **Aa** buttons in the toolbar for new text or for selected
  text boxes. New text is handwritten by default; existing text stays formatted. Bullets,
  numbered lists, checkboxes (sketched by hand in handwritten text), links, bold and italic all
  work in both, and PDF and SVG exports include the handwritten font. Older versions show handwritten text in the formatted font.
* The dark theme now shows pages dark too: the paper and PDF pages are inverted, and black, white
  and grey ink and text swap, so black writing shows white on black paper. Coloured ink and
  pictures keep their colours. Only the screen changes: exports, printing and page thumbnails
  stay as written.

## 0.1.0-beta.6

0.1.0-beta.5 reached TestFlight and Google Play testing but never got a GitHub release, so if you
install from GitHub, its changes below are new to you as well.

* Pages scroll continuously: scroll past the end of a page and the next one follows, and a press
  on another page opens it. The switch at the bottom right of the canvas goes back to one page at a
  time.
* New: folders in the library. Make one with the folder button at the top, then use a notebook's
  **⋮** menu and **Move to folder…**. Folders can hold folders and sync with your account. Deleting
  a folder moves what's inside it up one level. Devices still on an older version keep the folder
  changes and ask to be updated.
* Text boxes have formatting buttons while you edit (bold, italic, headings, lists, checkboxes,
  links, tables and more), and `Ctrl+B`, `Ctrl+I` and `Ctrl+K` work. Formatting shows as you type,
  with the Markdown symbols only on the line you're on.
* Tap a checkbox in a task list to tick or untick it.
* The palette button after the toolbar colours picks any colour, and **Settings → General → Tool
  colours** changes which colours the toolbar offers.
* When the toolbar doesn't fit the window, arrows at each end move along it, and so does the mouse
  wheel.

## 0.1.0-beta.5

* The Linux AppImage adds Penroam to your app menu. **Settings → Advanced** can remove it before you
  delete the AppImage.
* Vaults moved from Settings to a row above your notebooks on the library screen, where you create,
  unlock and manage them.
* Vaults can be locked on a device: their notebooks disappear from the library and search and are
  encrypted there until you enter the passphrase again, which works offline. **Settings → Advanced**
  can lock every vault when the app closes.
* Vault notebooks are no longer included in backups.
* **Delete vault** is now **Stop syncing with the cloud**: the cloud copy is erased and the notebooks
  stay on your devices, marked **Not synced**, where you can **Restore cloud sync** or remove them.
* Dialogs have room below their buttons again, and messages no longer sit on the bottom edge of the
  window.
* A long press while drawing no longer selects the text in the top bar and toolbar.
* Penroam no longer crashes on Android when the handwriting model finishes downloading or loads at
  startup.
* If a handwriting model ever crashes Penroam while loading, Penroam stops using it so the app still
  opens, and says so in **Settings → Advanced**.

## 0.1.0-beta.4

The first public test build. It's for testers: expect rough edges, and keep a backup of notebooks
you care about.

* Adding a device now takes a sign-in. There's no pairing code, comparison code or recovery code, and
  a device names itself after your computer or tablet.
* New: vaults. Notebooks in a vault are readable only with your passphrase. Ordinary notebooks are
  encrypted too, but Penroam now holds their key, so Penroam could read them.
