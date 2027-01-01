import { effect, keymap, mount, View } from "nsh";
import { Application, currentWindow, Window } from "nsh/desktop";
import { Pdf } from "ultra-reader-native";
import { Toaster } from "nsh-omarchy";
import { loadLanguage } from "./src/i18n";
import { loadTheme, setGround } from "./src/themes";
import { TOP_BAR_HEIGHT } from "./src/parts";
import { Reader } from "./src/reader";
import {
  DocumentTabs, LinkDialog, PasswordDialog, ReaderEmpty, ReaderToolbar, showsShelf,
} from "./src/chrome";
import { activeHighlight, copySelection, highlightSelection, selectShownPages } from "./src/reader";
import { closeSearch, nextMatch, openSearch, searchOpen } from "./src/search";
import { loadLibrary, recentDocuments } from "./src/library";
import { loadNotes } from "./src/notes";
import { changeChapter } from "./src/chapters";
import { closePalette, openPalette, Palette, paletteOpen, present } from "./src/palette";
import { closeHints, HintKeys, hints, openHints } from "./src/links";
import { keepStats, loadStats, statsOpen } from "./src/stats";
import { besidePage, closeBeside, toggleBeside, watchBeside } from "./src/beside";
import { loadAnswers } from "./src/answers";
import { askingFor, bindKey, loadKeys, ShortcutsDialog } from "./src/keys";
import { keepInStep, loadSync, sync } from "./src/sync";
import { WordsDialog, wordsOpen } from "./src/words";
import { openPrint, PrintDialog, printOpen } from "./src/print";
import { Overview, overviewOpen, toggleOverview } from "./src/overview";
import { loadCommons } from "./src/commons";
import { pairing } from "./src/entities";
import { knowledgeOpen, stopReading, watchKnowledge, watchOpened } from "./src/knowledge";
import { KnowledgePage, toggleKnowledge } from "./src/knowledge-page";
import { loadModels } from "./src/models";
import { drawing, toggleDrawing } from "./src/draw";
import { capturing, toggleCapture } from "./src/capture";
import { catalogsOpen, loadCatalogs } from "./src/catalogs";
import { DictionaryCard, dictionaryOpen, explain, loadDictionaries, lookUp, saveWords, toggleDictionary } from "./src/dictionary";
import { loadMarks, marking, startMark } from "./src/marks";
import { closePicture, PictureView, shownPicture } from "./src/picture";
import { InfoDialog, infoOpen, openInfo } from "./src/info";
import { watchDocument, watchLeaving } from "./src/watch";
import { loadShelf, rescan, shelfOpen, toggleShelf } from "./src/shelf";
import { Shelf } from "./src/bookshelf";
import { AppearanceCard, appearanceOpen } from "./src/appearance";
import { PAPER, PAPER_INK } from "./src/types";
import { StatsDialog, StatusLine } from "./src/status";
import { AutoReadBar, loadAutoRead, rulerOn, stopAutoRead, toggleAutoRead, toggleRuler } from "./src/autoread";
import { loadSpeech, stopSpeech, toggleSpeech } from "./src/speech";
import { ListenPage, listenOpen, SpeechBar } from "./src/listen";
import { keepPreferences, loadPreferences } from "./src/preferences";
import { ReadingPanel, SettingsWindow } from "./src/settings";
import { closeSettings, openSettings, panelOpen, settingsOpen, toggleSettings } from "./src/settings-open";
import { closeGestureSetup, GestureSetupPage, gestureSetupOpen, loadGestureSettings, toggleGestures } from "./src/gestures";
import {
  applyEngine, applyTypeset, turnToSide, autoRead, presenting, readerWindow, toggleFullScreen, speech, changePage, changeZoom, closeDocument, cycleDocument, cycleFitMode, cyclePageColors, goBack, goForward, jumpToPage, loading, openDocuments, openDropped, openKnown, openLastTabs, openPaths, reopenClosed, pages,
  pickPdf, readOn, reopenLast, resetScreenRotation, rotateClockwise, rotateCounterclockwise, rotateScreen, rustEngine, screenRotation, selection,
  setPageLayout, setViewMode, shortcutsOpen, showSidebar, toggleColumns, toggleCrop, toggleCurrentBookmark, viewMode, toggleText,
  documentKind, nearBars, ownColors, pageColors,
} from "./src/store";

function App() {
  // The colors first, so that the window does not open in others.
  void loadTheme();
  void loadLanguage();
  const win = currentWindow();
  readerWindow.current = win;
  const testSize = process.env.ULTRAREADER_WINDOW_SIZE?.split("x").map(Number);
  if (testSize?.length === 2 && testSize.every((value) => value > 0))
    setTimeout(() => win.setBounds({ size: { width: testSize[0], height: testSize[1] } }), 100);

  bindKey("mod+o", pickPdf);
  bindKey("space", () => readOn(1));
  bindKey("shift+space", () => readOn(-1));
  bindKey("pagedown", () => changePage(1));
  bindKey("pageup", () => changePage(-1));
  bindKey("down", () => readOn(1, 0.12));
  bindKey("right", () => turnToSide(1));
  bindKey("up", () => readOn(-1, 0.12));
  bindKey("left", () => turnToSide(-1));
  bindKey("i", () => pages().length > 0 && void openInfo());
  bindKey("mod+pagedown", () => changeChapter(1));
  bindKey("mod+pageup", () => changeChapter(-1));
  bindKey("home", () => jumpToPage(1));
  bindKey("end", () => jumpToPage(pages().length));
  bindKey("r", rotateClockwise);
  bindKey("shift+r", rotateCounterclockwise);
  bindKey("f", cycleFitMode);
  bindKey("plus", () => changeZoom(0.25));
  bindKey("minus", () => changeZoom(-0.25));
  bindKey("mod+plus", () => changeZoom(0.25));
  bindKey("mod+minus", () => changeZoom(-0.25));
  bindKey("n", cyclePageColors);
  bindKey("c", toggleCrop);
  bindKey("v", toggleColumns);
  bindKey("mod+1", () => setPageLayout("single"));
  bindKey("mod+2", () => setPageLayout("double"));
  bindKey("mod+3", () => setPageLayout("cover"));
  bindKey("mod+f", openSearch);
  bindKey("mod+g", () => nextMatch(1));
  bindKey("mod+shift+g", () => nextMatch(-1));
  bindKey("mod+[", goBack);
  bindKey("alt+left", goBack);
  bindKey("mod+]", goForward);
  bindKey("alt+right", goForward);
  bindKey("mod+d", toggleCurrentBookmark);
  // Without a document the key closes the window, as it does everywhere.
  bindKey("mod+w", () => openDocuments().length > 0 ? closeDocument() : win.close());
  bindKey("mod+shift+t", () => void reopenClosed());
  bindKey("ctrl+tab", () => cycleDocument(1), { when: "always" });
  bindKey("ctrl+shift+tab", () => cycleDocument(-1), { when: "always" });
  bindKey("mod+c", copySelection, { when: "notEditing" });
  bindKey("mod+a", selectShownPages, { when: "notEditing" });
  bindKey("h", () => highlightSelection());
  bindKey("g", toggleGestures);
  bindKey("mod+.", () => showsShelf() || shelfOpen() ? openSettings("reading") : panelOpen.update((open) => !open));
  bindKey("mod+,", toggleSettings);
  bindKey("l", () => void openHints());
  bindKey("s", toggleSpeech);
  bindKey("d", toggleDictionary);
  bindKey("m", () => startMark("set"));
  bindKey("'", () => startMark("go"));
  bindKey("mod+b", toggleShelf);
  bindKey("x", toggleCapture);
  bindKey("w", () => toggleDrawing("ink"));
  bindKey("e", () => toggleDrawing("note"));
  bindKey("o", toggleOverview);
  bindKey("k", toggleKnowledge);
  bindKey("b", toggleBeside);
  bindKey("mod+p", () => void openPrint());
  bindKey("t", () => void toggleText());
  bindKey("a", toggleAutoRead);
  bindKey("u", toggleRuler);
  bindKey("f5", present);
  bindKey("mod+k", () => paletteOpen() ? closePalette() : openPalette(), { when: "always" });
  keymap.bind("escape", () => {
    if (askingFor() !== "")
      askingFor.set("");
    else if (paletteOpen())
      closePalette();
    else if (infoOpen() || statsOpen() || shortcutsOpen() || printOpen() || wordsOpen())
      [infoOpen, statsOpen, shortcutsOpen, printOpen, wordsOpen].forEach((dialog) => dialog.set(false));
    else if (settingsOpen())
      closeSettings();
    else if (drawing() !== "off")
      drawing.set("off");
    else if (capturing())
      toggleCapture();
    else if (marking() !== "off")
      marking.set("off");
    else if (shownPicture())
      closePicture();
    else if (catalogsOpen())
      catalogsOpen.set(false);
    else if (overviewOpen())
      overviewOpen.set(false);
    else if (knowledgeOpen() && pairing())
      pairing.set(null);
    else if (knowledgeOpen())
      knowledgeOpen.set(false);
    else if (shelfOpen())
      shelfOpen.set(false);
    else if (dictionaryOpen())
      dictionaryOpen.set(false);
    else if (hints().length > 0)
      closeHints();
    else if (gestureSetupOpen())
      void closeGestureSetup(false);
    else if (searchOpen())
      closeSearch();
    else if (listenOpen())
      listenOpen.set(false);
    else if (appearanceOpen())
      appearanceOpen.set(false);
    else if (activeHighlight() !== "")
      activeHighlight.set("");
    else if (selection())
      selection.set(null);
    else if (speech() !== "off")
      stopSpeech();
    else if (autoRead() !== "off")
      stopAutoRead();
    else if (presenting())
      present();
    else if (besidePage() > 0)
      closeBeside();
    else if (rulerOn())
      toggleRuler();
    else
      panelOpen.set(false);
  }, { when: "always" });
  bindKey("mod+r", () => rotateScreen(-90));
  bindKey("mod+shift+r", () => rotateScreen(90));
  bindKey("mod+0", resetScreenRotation);
  bindKey("mod+shift+m", () => setViewMode(viewMode() === "continuous" ? "single" : "continuous"));
  bindKey("mod+t", () => showSidebar.update((shown) => !shown));
  bindKey("mod+shift+f", toggleFullScreen);
  bindKey("f1", () => shortcutsOpen.set(true));

  // A document opens at its remembered page, so what is remembered comes first.
  const ready = Promise.all([loadLibrary(), loadMarks(), loadDictionaries(), loadShelf(), loadCatalogs(), loadPreferences(), loadNotes(), loadStats(), loadSync(), loadAnswers(), loadKeys()]).then(() => {
    const keeping = [keepPreferences(), keepStats()];
    savePending = async () => {
      await Promise.all(keeping.map((save) => save()));
      await sync();
    };
    // The library may be what the window shows since before its folders were known.
    void rescan();
    // Before any book opens: it is laid out as the reader left the settings.
    keepInStep();
    return Promise.all([applyTypeset(), rustEngine() ? applyEngine() : undefined]);
  });
  Application.on("openFiles", ({ paths }) => {
    void ready.then(() => openPaths(paths));
  });
  void loadGestureSettings();
  void loadSpeech();
  void loadModels();
  void loadCommons();
  watchOpened();
  watchKnowledge();
  void loadAutoRead();
  watchDocument();
  watchLeaving();
  watchBeside();
  // A book is read on its own paper, up to the sides of the window.
  effect(() => {
    const reading = documentKind() === "book" && pages().length > 0 && !shelfOpen() && !gestureSetupOpen();
    const colors = pageColors();
    const ground = !reading ? null : colors === "own" ? { ...ownColors(), plain: false } : { paper: PAPER[colors], ink: PAPER_INK[colors], plain: colors === "original" };
    queueMicrotask(() => setGround(ground));
  });
  // What is read aloud next starts in the bar again.
  effect(() => {
    if (speech() === "off")
      queueMicrotask(() => listenOpen.set(false));
  });
  // The bars show while the pointer is at the top, and a moment longer.
  let leaving: ReturnType<typeof setTimeout> | undefined;
  const watchPointer = (y: number) => {
    if (y < TOP_BAR_HEIGHT * 2) {
      clearTimeout(leaving);
      leaving = undefined;
      nearBars.set(true);
    }
    else if (nearBars() && !leaving) {
      leaving = setTimeout(() => {
        leaving = undefined;
        // What was opened from them still belongs to them.
        if (!appearanceOpen() && !settingsOpen() && !panelOpen() && !searchOpen())
          nearBars.set(false);
      }, 900);
    }
  };
  const launch = Application.launch();
  const screenStyle = () => {
    const size = win.state()?.contentBounds.size ?? { width: 1200, height: 800 };
    const angle = screenRotation();
    if (angle === 0)
      return { flex: 1 };
    const width = angle % 180 === 0 ? size.width : size.height;
    const height = angle % 180 === 0 ? size.height : size.width;
    return {
      position: "absolute" as const,
      left: (size.width - width) / 2,
      top: (size.height - height) / 2,
      width,
      height,
      rotate: `${angle}deg`,
      transformOrigin: "50% 50%",
    };
  };
  if (process.env.ULTRAREADER_TEST_FILE)
    void ready.then(() => openPaths((process.env.ULTRAREADER_TEST_FILE ?? "").split("\n")));
  else if (launch.args[0])
    void ready.then(() => openPaths(launch.args));
  else
    void ready.then(async () => {
      const last = recentDocuments()[0];
      // A file the system opened the reader with comes first.
      const free = () => reopenLast() && !loading() && pages().length === 0;
      if (free() && !await openLastTabs() && last && free())
        void openKnown(last);
    });

  return (
    <View testID="app" class="flex-1 bg-background" style={screenStyle()} onMouseMove={({ position }) => watchPointer(position.y)} onFileDrop={({ uris }) => openDropped(uris)}>
      <If when={!gestureSetupOpen()} else={<GestureSetupPage />}>
        <If when={!presenting() && !showsShelf()}>
          <ReaderToolbar />
          <DocumentTabs />
        </If>
        <View class="flex-1 min-h-0">
          <If when={pages().length > 0} else={<ReaderEmpty />}>
            <Reader />
          </If>
          <If when={overviewOpen() && pages().length > 0}>
            <View class="absolute bg-background" style={{ left: 0, top: 0, right: 0, bottom: 0 }}><Overview /></View>
          </If>
          <If when={knowledgeOpen() && pages().length > 0}>
            <View class="absolute bg-background" style={{ left: 0, top: 0, right: 0, bottom: 0 }}><KnowledgePage /></View>
          </If>
          <If when={dictionaryOpen() && pages().length > 0}><DictionaryCard /></If>
          <If when={appearanceOpen() && pages().length > 0}><AppearanceCard onMore={() => panelOpen.set(true)} /></If>
          <If when={panelOpen() && !shelfOpen()}><ReadingPanel /></If>
          <If when={shownPicture() !== null}><PictureView /></If>
        </View>
        <If when={pages().length > 0 && speech() !== "off" && !shelfOpen()}><SpeechBar /></If>
        <If when={pages().length > 0 && autoRead() !== "off"}><AutoReadBar /></If>
        <If when={pages().length > 0 && !presenting()}><StatusLine /></If>
        {/* The library fills the window. The document stays as it is behind it. */}
        <If when={shelfOpen() && pages().length > 0}>
          <View class="absolute bg-background" style={{ left: 0, top: 0, right: 0, bottom: 0, zIndex: 20 }}>
            <Shelf />
            <If when={speech() !== "off"}><SpeechBar /></If>
          </View>
        </If>
        <If when={listenOpen() && speech() !== "off"}>
          <View class="absolute" style={{ left: 0, top: 0, right: 0, bottom: 0, zIndex: 25 }}><ListenPage /></View>
        </If>
      </If>
      <If when={settingsOpen()}><SettingsWindow /></If>
      <ShortcutsDialog />
      <PasswordDialog />
      <LinkDialog />
      <StatsDialog />
        <PrintDialog />
        <WordsDialog explain={explain} save={saveWords} onLookUp={(word) => {
          wordsOpen.set(false);
          dictionaryOpen.set(true);
          lookUp(word);
        }} />
        <InfoDialog />
      <Palette />
      <If when={hints().length > 0}><HintKeys /></If>
      <Toaster />
    </View>
  );
}

let savePending = async () => {};

const finish = async () => {
  stopSpeech();
  stopReading();
  void Pdf.shutdown();
  void closeGestureSetup(false);
  await savePending();
};

// These belong to the application: listeners of the App component go with its window.
// The reader ends with its window on every system, and the camera with it. Left to the system, the
// app would be gone before the last page is saved.
Application.setQuitMode("explicit");
Application.on("lastWindowClosed", async () => {
  await Promise.race([finish(), new Promise((resolve) => setTimeout(resolve, 1000))]);
  Application.quit();
});
// The Quit item ends the app at once. The system waits a moment for what is returned here.
Application.on("quit", finish);

mount(() => (
  <Window
    id="main"
    title="UltraReader"
    // As far from the window's side as from its top.
    titleBar={{ style: "hidden", height: TOP_BAR_HEIGHT, controlsOffset: { x: 15, y: 15 } }}
    defaultSize={{ width: 1200, height: 800 }}
    minSize={{ width: 640, height: 480 }}
    restoreBounds
  >
    {App}
  </Window>
));
