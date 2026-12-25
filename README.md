<img src="share/ultrareader.svg" width="96" alt="">

# UltraReader

[English](README.md) | [简体中文](README.zh-CN.md)

A native reader for e-books and PDFs, designed for sideways laptops, one-page and two-page reading, search, and touch-free navigation. It opens **PDF, EPUB, MOBI / AZW3, FB2, TXT and CBZ comics**. The interface uses **Native Shell (NSH), TSX, and Omarchy native components**. A Rust nshm module reads the documents and calls the local gesture engine through C++ FFI.

## Features

- **PDFium rendering** for PDFs, using the same PDF engine family as Chrome.
- **A second PDF engine to try**: [pdfium-rs](https://github.com/caoshengdong/pdfium-rs), PDFium rewritten in Rust. Switch it on under *PDF engine* in the settings, also while a document is open. It is experimental and off by default. PDFium stays in the background: it reads the page sizes and the outline, and shows forms, annotations without an appearance of their own, and any page the other engine fails on.
- **E-books set into pages**: EPUB 2 and 3, MOBI and AZW3 (KF8), FB2 (also zipped), plain text in the common encodings, and CBZ comics. A book is laid out in pages by the reader itself, so thumbnails, two-page spreads, search, selection, highlights, bookmarks, tabs and gestures work as they do in a PDF.
- **Typesetting of books**: type size, line spacing, margins, serif or sans-serif type, and justified text. After a change the reading position, bookmarks and highlights stay with their words.
- **One page, two pages, or two pages with a separate cover**, turned page by page or scrolled continuously.
- **Full-text search** that highlights and lists every match, plus the **outline and links**, with a way back after a jump.
- **Text selection and copying**: drag to select, across pages too; double-click for a word. A right click offers what fits the selection.
- **Bookmarks, highlights and notes**: four highlight colors, a note on each highlight, all listed in the sidebar and copied as Markdown. They are kept beside your reading positions, not written into the file.
- **Several documents in tabs**, each with its own page, zoom and layout.
- **Cropped margins**: cuts the white margins all pages share, so the text is larger.
- **Form fields are drawn** with the page (filling them in is not supported).
- **Fourteen themes**: neutral light and dark by default, following the system; a warm pair; Tokyo Night, One Dark, Nord, Dracula, Catppuccin, Gruvbox, Rosé Pine and Solarized; or the Omarchy desktop's theme.
- **Nineteen interface languages**, following the system or chosen in the settings.
- **Goes on where you stopped**: every document keeps its page, scroll position, zoom, rotation and page layout, and recent files are listed. The window, sidebar and page colors are kept too. Files can be dropped on the window, and protected PDFs open with their password, which is never saved.
- **Original, sepia, and night page colors.**
- **Automatic, full-page, page-width, and page-height fitting**, plus zoom and centered full-page layout.
- **Independent page and window rotation**, including a fully rotated toolbar, thumbnail panel, and camera preview.
- **Responsive reading layouts**: thumbnails move below the document in rotated or narrow windows and can be hidden for a larger reading area.
- **On-device hand gestures**: double-pinch to turn a page, or pull it to the side. Scrolling, zooming and pointing can be switched on.
- **Keyboard shortcuts** for navigation, zoom, fitting, rotation, full-screen mode, and settings.
- **Local camera processing**: camera frames stay in memory on your device and are not saved or uploaded by the application.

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

## Keyboard shortcuts

| Key | Action |
| --- | --- |
| Ctrl+O | Open a book or a PDF |
| Space, Shift+Space | Read down or up, turning the page at its end or start |
| Down Arrow, Up Arrow | Scroll a little, turning the page at its end or start |
| Right Arrow, PageDown; Left Arrow, PageUp | Next page; previous page |
| Ctrl+[, Alt+Left Arrow; Ctrl+], Alt+Right Arrow | Back to the page before a jump; forward again |
| Ctrl+D | Add or remove a bookmark on this page |
| Ctrl+F | Search the document |
| Ctrl+G, Ctrl+Shift+G | Next or previous match |
| Ctrl+C | Copy the selected text |
| Ctrl+A | Select all text on the page |
| H | Highlight the selected text |
| Ctrl+W | Close the tab |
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
| Ctrl+. | Show or hide reading settings |
| F | Cycle automatic, page-width, page-height, and full-page fitting |
| C | Crop or restore the white margins |
| +, −, Ctrl+wheel | Zoom in or out |
| G | Turn gestures on or off (the first time, open the guide) |
| Esc | Close the gesture guide, search, selection, or reading settings, in that order |
| F1 | Show keyboard help |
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
nsh-app/
  App.tsx                         Application entry, window, and keyboard shortcuts
  App.test.tsx                    Headless and GTK integration tests
  Reading.test.tsx                Tests of layouts, search, the outline, and selection
  Notes.test.tsx                  Tests of bookmarks, highlights, selection over pages, and cropping
  Tabs.test.tsx                   Tests of several open documents
  Interface.test.tsx              Tests of languages and themes
  Books.test.tsx                  Tests of e-books and their typesetting
  Gestures.test.tsx               Gesture tests with a simulated camera
  src/                            Reader, toolbar, settings, and gesture setup components
    themes.ts                     The palettes of the themes
    i18n.ts, locales/             The interface languages: a table per language
  ext/ultra-reader-native/
    src/lib.rs                    Async Rust nshm interface
    src/books.rs                  E-books behind the interface PDFs have
    build.rs                      C++ FFI build configuration
crates/
  ultra-book-model/               What a book is: sections, blocks, spans, pictures, outline
  ultra-book/                     Readers of EPUB, MOBI / AZW3, FB2, TXT and CBZ
  ultra-typeset/                  Sets a book into pages: shaping, line breaking, drawing, search, selection
  ultra-pdf/                      PDFs through PDFium's C interface, or through pdfium-rs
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

Not supported: books with DRM (as sold by Kindle, Apple Books and others), DjVu, CBR and other RAR or 7z archives, KFX. Fixed-layout EPUBs are read as flowing text. There is no hyphenation, and no vertical text, ruby or MathML; a table is shown row by row; CSS is followed for emphasis, alignment and indentation only. The MOBI and AZW3 readers were tested with files this project's own writer produces, not with books from a store.

The sample books in `tests/data/books/` are written by `cargo run --example fixtures -- ../../tests/data/books` in `crates/ultra-book`.

## Languages and themes

The interface is written in Simplified Chinese, and that text is the key of each other language's table in `nsh-app/src/locales/`. English was written by hand; the other tables were machine-translated and have not been reviewed by native speakers, so corrections are welcome. Right-to-left languages are not included, as the layout is not mirrored yet. After changing interface text, run `python3 tools/locales.py check`: it reports text a table lacks and placeholders that differ.

A theme is a row of thirteen colors in `nsh-app/src/themes.ts`. The component set draws square controls whatever the theme.

## Icon

One shape: a page of 1 : √2, 1/φ as high as the icon, whose corner turns along a circle with a radius of 1/φ of the page's width; see [logo-construction.svg](share/logo-construction.svg).

## License and privacy

UltraReader is available under the [MIT License](LICENSE). Third-party components and models retain their own licenses; see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

Books, PDF files and camera frames are processed locally. The application does not upload documents or camera images, and keeps camera images only while you record them. Reading positions and the paths of recent files also stay on your device; clear them in the settings.
