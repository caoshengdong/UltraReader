<img src="share/ultrareader.svg" width="96" alt="">

# UltraReader

[English](README.md) | [简体中文](README.zh-CN.md) | [日本語](README.ja.md) | [Español](README.es.md) | [Français](README.fr.md) | [Deutsch](README.de.md)

A native reader for e-books and PDFs, designed for sideways laptops, one-page and two-page reading, search, and touch-free navigation. It opens **PDF, EPUB, MOBI / AZW3, FB2, Word (DOCX), ODT, HTML, Markdown, TXT and CBZ / CBT comics**. The interface uses **Native Shell (NSH), TSX, and Omarchy native components**. A Rust nshm module reads the documents and calls the local gesture engine through C++ FFI.

![The library: books being read with their covers and progress, the reading goal, and what was added last](docs/img/en/home.webp)

<table>
  <tr>
    <td width="50%"><img src="docs/img/en/read-sepia.webp" alt="Two pages of a book on sepia paper"><br>A book on its own paper, up to the sides of the window</td>
    <td width="50%"><img src="docs/img/en/read-dark.webp" alt="Two pages of a book at night"><br>The same pages at night</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/img/en/player.webp" alt="The player for reading aloud, with the cover and the text by sentence"><br>Reading aloud, with the text sentence by sentence</td>
    <td width="50%"><img src="docs/img/en/columns.webp" alt="A two-column PDF with its outline in the sidebar"><br>A two-column PDF with its outline</td>
  </tr>
</table>

## Features

- **PDFium rendering** for PDFs, using the same PDF engine family as Chrome.
- **A second PDF engine to try**: [pdfium-rs](https://github.com/caoshengdong/pdfium-rs), PDFium rewritten in Rust. Switch it on under *PDF engine* in the settings, also while a document is open. It is experimental and off by default. PDFium stays in the background: it reads the page sizes and the outline, and shows pages with form fields and any page the other engine fails on.
- **E-books set into pages**: EPUB 2 and 3, MOBI and AZW3 (KF8), FB2 (also zipped), DOCX, ODT, HTML, Markdown, plain text in the common encodings, and CBZ or CBT comics. A book is laid out in pages by the reader itself, so thumbnails, two-page spreads, search, selection, highlights, bookmarks, tabs and gestures work as they do in a PDF.
- **Typesetting of books**: type size and weight, any installed font (one for Latin and one for Chinese, Japanese and Korean text), line, paragraph and letter spacing, first-line indent, margins, justified text, and long words parted at the end of a line. After a change the reading position, bookmarks and highlights stay with their words.
- **One page, two pages, or two pages with a separate cover**, turned page by page or scrolled continuously.
- **Full-text search** that highlights and lists every match, with match case and whole words, in one document or in all books of the shelf.
- **Outline and links**: an outline that folds and can be filtered, made from the headings when a PDF has none. Pointing at a link, a citation or a mention such as "Figure 3" shows what it leads to. There is a way back after every jump.
- **Command palette** (Ctrl+K): commands, chapters, documents, and page numbers or percentages in one field.
- **Two places side by side**, all pages at a glance, and a presentation mode with nothing but the page.
- **The text of a PDF set anew** like an e-book, for small windows.
- **Text selection and copying**: drag to select, across pages too; double-click for a word. A right click offers what fits the selection.
- **Bookmarks, highlights and notes**: highlight, underline or strike text through, write on the page by hand, and put sticky notes on it. Everything is listed in the sidebar, for one document or for all, and can be exported as Markdown, HTML, CSV or plain text. The file itself is never changed; a copy of a PDF can be saved with the notes in it.
- **A library** that opens with the books you are reading, your reading goal and what was added last. At its side are the shelf, all notes, catalogs and your lists. The shelf has the books in the folders you choose, with covers, search, sorting, favorites and lists, and **catalogs** (OPDS) to download free books from, or books from your own calibre.
- **Reading aloud**, the sentence marked and the page turned, also while you look through the library. The player has the cover, the text sentence by sentence, the chapters, the speed and a sleep timer; press a sentence, or right-click on a page, to go on from there. The voice is the system's, that of an open source program on your own computer (such as [Kokoro-FastAPI](https://github.com/remsky/Kokoro-FastAPI)), or, with your own key, one of MiniMax, ElevenLabs, Azure, Alibaba Cloud CosyVoice or any service with `/v1/audio/speech`. Sentences are sent to a cloud service only once you choose one, and its key is kept in the system's key store alone. Pages can also scroll by themselves, and a ruler can mark the line being read.
- **A knowledge graph of the book** (`k`): a language model you connect reads it chapter by chapter and lists its people, groups, places, events, things, works and ideas and how they belong together. See [below](#knowledge-graph).
- **Looking words up** in offline dictionaries (StarDict) or, when you ask for it, on the web. Looked-up words come back as cards to learn.
- **Reading statistics**: time per day and document, the time left in a chapter and a book, and a daily goal.
- **Backup and sync**: all records in one file, or merged between computers through a folder that you sync yourself, for example with Syncthing.
- **Several documents in tabs**, each with its own page, zoom and layout.
- **Cropped margins**: cuts the white margins all pages share, so the text is larger.
- **Reading by column**: enlarges one column of a paper at a time; at its end, Space goes on to the next. Works for scans too.
- **Forms**: text fields, check boxes and choices are filled in on the page and saved as a new PDF.
- **Printing** of a PDF: pages, copies, both sides, with or without the notes.
- **From a PDF to its LaTeX source**: with a SyncTeX file beside it, a right click opens the line in your editor.
- **Fourteen themes**: neutral light and dark by default, following the system; a warm pair; Tokyo Night, One Dark, Nord, Dracula, Catppuccin, Gruvbox, Rosé Pine and Solarized; or the Omarchy desktop's theme.
- **All settings in one window** (the gear, or Ctrl+,): theme and language, how pages look, the model and key for the knowledge graph, the voice and its key, book and dictionary folders, sync and backup, gestures and shortcuts. Keys can be taken out again there.
- **Nineteen interface languages**, following the system or chosen in the settings.
- **Books set your way**: typeface, size, weight, spacing and margins, for all books or for one alone, and Chinese ones in Simplified or Traditional characters.
- **Goes on where you stopped**: every document keeps its page, scroll position, zoom, rotation and page layout, and recent files are listed. The window, sidebar and page colors are kept too. Files can be dropped on the window, and protected PDFs open with their password, which is never saved.
- **Nothing but the book**: the window takes on the color of its paper, and the toolbar fades when the pointer leaves it. *Themes & layout* (Aa) has the type size, six looks, one page or two, and how pages turn.
- **Page colors**: original, sepia, night, several others or two of your own, and darker text for pale scans.
- **Automatic, full-page, page-width, and page-height fitting**, plus zoom and centered full-page layout.
- **Independent page and window rotation**, including a fully rotated toolbar, thumbnail panel, and camera preview.
- **Responsive reading layouts**: thumbnails move below the document in rotated or narrow windows and can be hidden for a larger reading area.
- **On-device hand gestures**: double-pinch to turn a page, or pull it to the side. Scrolling, zooming and pointing can be switched on.
- **Keyboard shortcuts** for nearly everything, which can be changed (F1).
- **Local camera processing**: camera frames stay in memory on your device and are never uploaded. They are not saved either, unless you turn recording on to improve the recognition.

The application does not use Qt, Electron, or a WebView.

## Platform and requirements

The packaged application currently targets **Linux**. The repository includes prebuilt x86-64 Linux PDFium and ONNX Runtime libraries, hand models, and their license notices. Books are read and typeset by Rust code in `crates/`, which uses the fonts installed on the computer.

Building requires:

- [Native Shell (NSH)](https://github.com/longbridge/nsh)
- Rust and Cargo
- A C++20 compiler
- CMake 3.25 or newer for the native core tests
- GTK4 and SDL3
- A camera, only if you want gesture navigation

A few features use programs of the system when they are there: reading aloud with the system's voice needs Speech Dispatcher (`spd-say`) with a voice, keeping the key to a cloud voice needs libsecret (`secret-tool`), printing needs CUPS (`lp`), and parting words needs the hyphenation patterns of the book's language (packages such as `hyphen-en`).

## Build and test

From the repository root:

```bash
export LD_LIBRARY_PATH="$PWD/third_party/pdfium/lib:$PWD/third_party/onnxruntime/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"

nsh check nsh-app
nsh test nsh-app
ULTRAREADER_TEST_FILE="$PWD/tests/data/two-pages.pdf" nsh test nsh-app --target linux
nsh package nsh-app --target linux --icon share/ultrareader.svg
```

The test suite covers real PDF rendering, opening and typesetting the sample books of every format, page navigation, two-page layouts, search, the outline, text selection, passwords, the reading position, arrow-key navigation, fitting and centering, rotation, viewport limits, thumbnail scrolling, and the gesture guide and controls (with a simulated camera). The GTK suite opens a real test PDF because headless tests cannot operate the native open dialog.

The Rust packages have tests of their own:

```bash
for crate in ultra-book-model ultra-book ultra-typeset ultra-pdf; do (cd crates/$crate && cargo test); done
(cd nsh-app/ext/ultra-reader-native && cargo test)
```

You can also run the tests of the native gesture core:

```bash
cmake -S . -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build -j
ctest --test-dir build --output-on-failure
```

## Run the packaged application

```bash
export LD_LIBRARY_PATH="$PWD/third_party/pdfium/lib:$PWD/third_party/onnxruntime/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
'.nsh/out/UltraReader/UltraReader' path/to/book.epub
```

## Install for the current user

After packaging:

```bash
bin/install
```

It copies the application, its libraries and the hand models below `~/.local` (or `$ULTRAREADER_HOME`), and adds the launcher and the icon. Then run `ultrareader path/to/book.epub`, or open **UltraReader** from the application launcher.

## iPhone (trial)

`nsh-app/Phone.tsx` is the reader for a phone: a shelf that finds, sorts and deletes books, and pages that fill the screen and turn with a tap or a swipe. A finger held on text chooses it, to highlight it, write a note or copy it; all notes are together on a page of their own. Two fingers zoom a PDF or set the type of a book larger, and a double tap zooms to the width of a column. There is search, a list of contents, bookmarks and notes, and a way back after a jump.

A book can be listened to with the voices of the system, or with those of an online service and your own key. The sentence that is read is marked, the pages follow it, and it goes on with the screen locked, where the lock screen shows the book and takes play, pause and the sentences before and after. There are speeds, chapters and a sleep timer. Progress and notes come together with those of a computer through a folder both reach, such as one in iCloud Drive: choose the same one in both.

The [knowledge graph](#knowledge-graph) is on the phone too: a model in the cloud reads the book while the app stays on the screen, or you get what others found and need no model.

All settings are on the third tab: theme and language, how books are set, the model and its key, the voice and its key, and syncing. Over an open book the same list opens from **Themes & layout**. Keys are kept in the keychain of the phone.

The phone shares the e-book and typesetting packages with the desktop, and draws PDFs with [pdfium-rs](https://github.com/caoshengdong/pdfium-rs) alone, so nothing but Rust has to be built for it. With Xcode and the Rust target `aarch64-apple-ios-sim` installed:

```bash
cd nsh-app
nsh run Phone.tsx --target ios
```

That is the build for development: it gets its pages from the computer over a WebSocket and shows nothing once that command has ended. An app that runs on its own is packaged:

```bash
nsh package Phone.tsx --target ios-simulator --run
```

Books come in through the plus button or the app's folder in Files. Form fields are not on the phone yet, text is chosen within one page, and it has only been run in the simulator: the buttons of the lock screen and of headphones, and a folder in iCloud Drive, still have to be tried on a real phone.

## Keyboard shortcuts

| Key | Action |
| --- | --- |
| Ctrl+O | Open a book or a PDF |
| Space, Shift+Space | Read down or up, turning the page at its end or start |
| Down Arrow, Up Arrow | Scroll a little, turning the page at its end or start |
| Right Arrow, PageDown; Left Arrow, PageUp | Next page; previous page |
| Ctrl+[, Alt+Left Arrow; Ctrl+], Alt+Right Arrow | Back to the page before a jump; forward again |
| Ctrl+PageDown, Ctrl+PageUp | Next or previous chapter |
| Ctrl+K | Command palette |
| Ctrl+B | Shelf |
| Ctrl+P | Print |
| Ctrl+D | Add or remove a bookmark on this page |
| Ctrl+F | Search the document |
| Ctrl+G, Ctrl+Shift+G | Next or previous match |
| Ctrl+C | Copy the selected text |
| Ctrl+A | Select all text on the page |
| H | Highlight the selected text |
| W, E | Write on the page by hand; put a sticky note on it |
| D | Look up the selected word |
| L | Open a link with the keyboard |
| M, ' | Mark this place with a letter; go back to it |
| O, B | All pages at a glance; a second view beside the page |
| T | The text of a PDF set anew, or the original pages |
| X | Copy a part of the page as a picture |
| S | Read aloud, pause and go on |
| A, U | Pages scroll by themselves; reading ruler |
| I | Information about the document |
| F5 | Presentation |
| Ctrl+W | Close the tab |
| Ctrl+Shift+T | Open the closed tab again |
| Ctrl+Tab, Ctrl+Shift+Tab | Next or previous tab |
| Ctrl+1, Ctrl+2, Ctrl+3 | One page, two pages, two pages with a separate cover |
| N | Cycle original, sepia, and night colors |
| Home, End | First or last page |
| R, Shift+R | Rotate the pages clockwise or counterclockwise |
| Ctrl+R | Rotate the window and interface counterclockwise by 90° |
| Ctrl+Shift+R | Rotate the window and interface clockwise by 90° |
| Ctrl+0 | Reset window rotation |
| Ctrl+Shift+M | Toggle page-by-page and continuous scrolling |
| Ctrl+T | Show or hide the sidebar |
| Ctrl+Shift+F | Toggle full-screen mode |
| Ctrl+, | Settings |
| Ctrl+. | Show or hide reading settings beside the page |
| F | Cycle automatic, page-width, page-height, and full-page fitting |
| C | Crop or restore the white margins |
| V | Read column by column, or whole pages |
| +, −, Ctrl+wheel | Zoom in or out |
| G | Turn gestures on or off (the first time, open the guide) |
| Esc | Leave a mode or close what is open, the topmost first |
| F1 | Show the keys, and change them |
| Ctrl+Q | Quit |

Recent files can be removed one by one or all at once, which can be undone. A document is known by its content: after you move or rename a file, choose it again and it opens where you stopped. The settings can make the reader open the last document when it starts.

## Gesture navigation

Press **G**. The first time, a guide shows the camera image with your hand drawn over it. Once the camera sees your hand you can practice each gesture without moving the document, and turn gestures on. After that, **G** turns them on and off directly.

Choose the camera in the guide. The automatic choice prefers an external camera, such as the one in a display, over the built-in one. If the chosen camera is not connected, another one takes over. Press **Detect again** after connecting a camera while the guide is open.

Only the gestures that turn pages are on at first:

| Gesture | Action |
| --- | --- |
| Pinch thumb and index finger twice | Next page |
| Pinch thumb and middle finger twice | Previous page |
| Pinch, pull to the left, let go | Next page; after a short pull, go back before letting go to cancel |
| Pinch, pull to the right, let go | Previous page |

You can pinch, wait up to five seconds, and then pull; such a pull turns the page as soon as it is far enough. To turn several pages in a row, close the fingers on the way back and pull again within two seconds. Hold the hand up and steady, then pinch. A hand that types, rests on the desk, waves, arrives already holding something, or closes from a fist does not turn pages.

The others can be switched on in the guide. Gestures that are off take no part in the recognition:

| Gesture | Action |
| --- | --- |
| Hold an open palm / a fist for about 0.6 seconds | Next page / previous page |
| Pinch and pull up or down | Scroll |
| Raise the index finger | Move a laser pointer over the page |
| Raise index and middle finger, move up or down | Zoom in or out |

A small view in the corner shows the tracked hand and what it is about to do; it never shows the camera image.

The recognizer finds the palm once, then follows the hand from frame to frame and turns each crop upright, so it works at any hand angle. Poses come from MediaPipe hand landmarks. PINTO's pretrained keypoint classifier can veto an open palm or a fist. Camera input and preview are both corrected for window rotation.

### Recording samples

**Start the recorded test** in the guide asks for one movement after another and keeps the camera images, to measure and improve the recognition. Reading can be recorded too. Recording is off whenever the reader starts, and a red mark shows while it is on. It needs `ffmpeg`, keeps no sound, and stops when less than 5 GB of disk space are left.

Each video (`.mp4`) comes with a table of what was recognized in every frame (`.csv`), in `~/.local/share/ultrareader/recordings` on Linux or `~/Library/Application Support/ultrareader/recordings` on macOS. The guide can delete them all. After a change to the recognizer, compare it with the recorded results:

```bash
cmake --build build --target gesture_replay
./build/gesture_replay third_party/models ~/.local/share/ultrareader/recordings/*.mp4
```

**Page rotation** rotates only document content. **Window rotation** rotates the toolbar, document, thumbnails, settings, and camera preview together.

A camera sits in its display and turns with it, so the camera images are turned back as far as the screen is turned and gestures keep their directions: by the window rotation, and on macOS also by the rotation set in the system's display settings. A Studio Display keeps the picture of its own camera upright and is left alone. On Linux a rotation set in the compositor is not followed yet; use the window rotation there.

## Project layout

```text
docs/                             The landing page, for GitHub Pages, and the screenshots
nsh-app/
  App.tsx                         Application entry, window, and keyboard shortcuts
  App.test.tsx                    Headless and GTK integration tests
  Reading.test.tsx                Tests of layouts, search, the outline, and selection
  Notes.test.tsx                  Tests of bookmarks, highlights, selection over pages, and cropping
  Tabs.test.tsx                   Tests of several open documents
  Interface.test.tsx              Tests of languages and themes
  Books.test.tsx                  Tests of e-books and their typesetting
  Navigate, Documents, Shelf,     Tests of links and the palette, documents, the shelf, catalogs,
  Catalogs, Dictionary, Speech,     dictionaries, reading aloud, reading modes, forms and sync
  Modes, Forms, Sync .test.tsx
  Gestures.test.tsx               Gesture tests with a simulated camera
  src/                            Reader, toolbar, settings, and gesture setup components
    themes.ts                     The palettes of the themes
    i18n.ts, locales/             The interface languages: a table per language
    voices.ts                     The voices of services and of programs on this computer
  ext/nsh-omarchy/                The controls, with a softer look
  ext/ultra-reader-native/
    src/lib.rs                    Async Rust nshm interface
    src/books.rs                  E-books behind the interface PDFs have
    build.rs                      C++ FFI build configuration
crates/
  ultra-book-model/               What a book is: sections, blocks, spans, pictures, outline
  ultra-book/                     Readers of e-books, documents and comics; dictionaries and catalogs
  ultra-typeset/                  Sets a book into pages: shaping, line breaking, drawing, search, selection
  ultra-pdf/                      PDFs through PDFium's C interface, or through pdfium-rs
  ultra-ontology/                 What a model finds in a book: questions, checking, joining, graph
server/                           Where readers give what was found to others (optional)
src/
  hand_pose.cpp                   Hand poses from landmarks
  gesture_*.cpp                   Camera, hand tracking, and gesture recognition
  frame_rotation.cpp              Camera-frame rotation
  screen_turn.cpp                 The rotation the system gives a display
  ffi.cpp                         C ABI used by the Rust module
tools/
  gesture_replay.cpp              Replays recorded gestures against the recognition
  locales.py                      Lists the interface text and checks every language's table
tests/                            Native tests and PDF, book and image fixtures
third_party/                      PDFium, ONNX Runtime, models, and license notices
share/                            Desktop launcher, application icon, and its construction
```

## E-books

A book is read into sections of paragraphs, headings and pictures, and set into pages of 420 × 595 points with the fonts of the computer; the reader then treats it as it treats a PDF. A place in a book is kept as section, paragraph and character, so it survives a change of type size.

Not supported: books with DRM (as sold by Kindle, Apple Books and others), DjVu, CBR and other RAR or 7z archives, KFX. Fixed-layout EPUBs are read as flowing text. There is no vertical text, ruby or MathML; a table is shown row by row; CSS is followed for emphasis, alignment and indentation only. The MOBI and AZW3 readers were tested with files this project's own writer produces, not with books from a store.

The sample books in `tests/data/books/` are written by `cargo run --example fixtures -- ../../tests/data/books` in `crates/ultra-book`.

## Knowledge graph

Open a book or a PDF and press `k`, or the button with three circles in the toolbar.

- **Connect a model**: Claude, OpenAI, DeepSeek, Qwen, Kimi or any other service with an OpenAI-compatible address, with your own key. With [Ollama](https://ollama.com) the model runs on your computer and nothing leaves it.
- **Read**: the whole book or the chapter you are in. Before it starts you see how much text goes out, to whom, and about what it costs. You can pause; what was read is kept.
- **Every entry must quote the book.** The quotation is looked up in the text, and an entry that is not there is thrown away. That a quotation is real does not make the conclusion right, so each entry shows where it was found.
- **Go to the text**: choose someone or something and press a chapter to jump to the place, which is marked. The sidebar has the same list while you read.
- **Graph**: the weightiest of the book, those around one of them, or the shortest way between two.
- **Correct it**: join two entries that are the same, or remove one. That survives reading again.
- **Export** as Markdown or JSON.
- **Share, if you want to**: a [small server](server/README.md) of your own or of others collects what readers found, so that a book need not be read by a model twice. No server is built in. The text of the book, quotations and your notes are never sent to it.

What was found is kept in a file for each book, with [Grafeo](https://github.com/GrafeoDB/grafeo), an embedded graph database, across all books. The idea of tying everything that is known of a text to its places comes from [shiji-kb](https://github.com/baojie/shiji-kb), a knowledge base of the *Records of the Grand Historian*; neither its text nor its data is used here.

## Languages and themes

The interface is written in Simplified Chinese, and that text is the key of each other language's table in `nsh-app/src/locales/`. English was written by hand; the other tables were machine-translated and have not been reviewed by native speakers, so corrections are welcome. Right-to-left languages are not included, as the layout is not mirrored yet. After changing interface text, run `python3 tools/locales.py check`: it reports text a table lacks and placeholders that differ.

A theme is a row of thirteen colors in `nsh-app/src/themes.ts`. The component set draws square controls whatever the theme.

## Icon

One shape: a page of 1 : √2, 1/φ as high as the icon, whose corner turns along a circle with a radius of 1/φ of the page's width; see [logo-construction.svg](share/logo-construction.svg).

## License and privacy

UltraReader is available under the [MIT License](LICENSE). Third-party components and models retain their own licenses; see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

Books, PDF files and camera frames are processed locally. The application never uploads camera images, and keeps them only while you record. The text of a book leaves your computer only when you connect a model or a voice in the cloud: the chapters you let the model read, or the sentences that are read aloud, go to the service you chose. What a model found is sent to a server only when you give it there. Reading positions, notes, statistics and the paths of recent files also stay on your device; clear them in the settings. The reader goes online only when you ask it to: for the services above, to open a catalog you added, or to look something up on the web, which your browser does. A sync folder holds your notes and records as plain files, so whoever can read that folder can read them.
