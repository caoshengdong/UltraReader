import { keymap, mount, View } from "nsh";
import { Application, currentWindow, Window } from "nsh/desktop";
import { Pdf } from "ultra-reader-native";
import { Toaster } from "nsh-omarchy";
import { loadLanguage } from "./src/i18n";
import { loadTheme } from "./src/themes";
import { Reader } from "./src/reader";
import {
  DocumentTabs, LinkDialog, PasswordDialog, ReaderEmpty, ReaderToolbar, SettingsPanel, settingsOpen, ShortcutsDialog,
} from "./src/chrome";
import { activeHighlight, copySelection, highlightSelection, selectShownPages } from "./src/reader";
import { closeSearch, nextMatch, openSearch, searchOpen } from "./src/search";
import { loadLibrary, recentDocuments } from "./src/library";
import { loadNotes } from "./src/notes";
import { changeChapter } from "./src/chapters";
import { closePalette, openPalette, Palette, paletteOpen } from "./src/palette";
import { closeHints, HintKeys, hints, openHints } from "./src/links";
import { keepStats, loadStats, statsOpen } from "./src/stats";
import { besidePage, closeBeside, toggleBeside, watchBeside } from "./src/beside";
import { loadAnswers } from "./src/answers";
import { keepInStep, loadSync, sync } from "./src/sync";
import { WordsDialog, wordsOpen } from "./src/words";
import { openPrint, PrintDialog, printOpen } from "./src/print";
import { Overview, overviewOpen, toggleOverview } from "./src/overview";
import { DrawBar, drawing, toggleDrawing } from "./src/draw";
import { CapturePrompt, capturing, toggleCapture } from "./src/capture";
import { catalogsOpen, loadCatalogs } from "./src/catalogs";
import { DictionaryCard, dictionaryOpen, explain, loadDictionaries, lookUp, saveWords, toggleDictionary } from "./src/dictionary";
import { loadMarks, MarkPrompt, marking, startMark } from "./src/marks";
import { closePicture, PictureView, shownPicture } from "./src/picture";
import { InfoDialog, infoOpen, openInfo } from "./src/info";
import { watchDocument } from "./src/watch";
import { loadShelf, Shelf, shelfOpen, toggleShelf } from "./src/shelf";
import { StatsDialog, StatusLine } from "./src/status";
import { AutoReadBar, loadAutoRead, rulerOn, stopAutoRead, toggleAutoRead, togglePresentation, toggleRuler } from "./src/autoread";
import { loadSpeech, SpeechBar, stopSpeech, toggleSpeech } from "./src/speech";
import { keepPreferences, loadPreferences } from "./src/preferences";
import { closeGestureSetup, GestureSetupPage, gestureSetupOpen, loadGestureSettings, toggleGestures } from "./src/gestures";
import {
  applyEngine, applyTypeset, turnToSide, autoRead, presenting, readerWindow, toggleFullScreen, speech, changePage, changeZoom, closeDocument, cycleDocument, cycleFitMode, cyclePageColors, goBack, goForward, loading, openDocuments, openDropped, openKnown, openPaths, pages,
  pickPdf, readOn, reopenLast, resetScreenRotation, rotateClockwise, rotateCounterclockwise, rotateScreen, rustEngine, screenRotation, selection,
  setPageLayout, setViewMode, shortcutsOpen, showSidebar, toggleCrop, toggleCurrentBookmark, viewMode, toggleText,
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

  keymap.bind("mod+o", pickPdf);
  keymap.bind("space", () => readOn(1));
  keymap.bind("shift+space", () => readOn(-1));
  keymap.bind("pagedown", () => changePage(1));
  keymap.bind("pageup", () => changePage(-1));
  keymap.bind("down", () => readOn(1, 0.12));
  keymap.bind("right", () => turnToSide(1));
  keymap.bind("up", () => readOn(-1, 0.12));
  keymap.bind("left", () => turnToSide(-1));
  keymap.bind("i", () => pages().length > 0 && void openInfo());
  keymap.bind("mod+pagedown", () => changeChapter(1));
  keymap.bind("mod+pageup", () => changeChapter(-1));
  keymap.bind("home", () => changePage(-100000));
  keymap.bind("end", () => changePage(100000));
  keymap.bind("r", rotateClockwise);
  keymap.bind("shift+r", rotateCounterclockwise);
  keymap.bind("f", cycleFitMode);
  keymap.bind("plus", () => changeZoom(0.25));
  keymap.bind("minus", () => changeZoom(-0.25));
  keymap.bind("mod+plus", () => changeZoom(0.25));
  keymap.bind("mod+minus", () => changeZoom(-0.25));
  keymap.bind("n", cyclePageColors);
  keymap.bind("c", toggleCrop);
  keymap.bind("mod+1", () => setPageLayout("single"));
  keymap.bind("mod+2", () => setPageLayout("double"));
  keymap.bind("mod+3", () => setPageLayout("cover"));
  keymap.bind("mod+f", openSearch);
  keymap.bind("mod+g", () => nextMatch(1));
  keymap.bind("mod+shift+g", () => nextMatch(-1));
  keymap.bind("mod+[", goBack);
  keymap.bind("alt+left", goBack);
  keymap.bind("mod+]", goForward);
  keymap.bind("alt+right", goForward);
  keymap.bind("mod+d", toggleCurrentBookmark);
  // Without a document the key closes the window, as it does everywhere.
  keymap.bind("mod+w", () => openDocuments().length > 0 ? closeDocument() : win.close());
  keymap.bind("ctrl+tab", () => cycleDocument(1));
  keymap.bind("ctrl+shift+tab", () => cycleDocument(-1));
  keymap.bind("mod+c", copySelection, { when: "notEditing" });
  keymap.bind("mod+a", selectShownPages, { when: "notEditing" });
  keymap.bind("h", () => highlightSelection());
  keymap.bind("g", toggleGestures);
  keymap.bind("mod+.", () => settingsOpen.update((open) => !open));
  keymap.bind("mod+,", () => settingsOpen.update((open) => !open));
  keymap.bind("l", () => void openHints());
  keymap.bind("s", toggleSpeech);
  keymap.bind("d", toggleDictionary);
  keymap.bind("m", () => startMark("set"));
  keymap.bind("'", () => startMark("go"));
  keymap.bind("mod+b", toggleShelf);
  keymap.bind("x", toggleCapture);
  keymap.bind("w", () => toggleDrawing("ink"));
  keymap.bind("e", () => toggleDrawing("note"));
  keymap.bind("o", toggleOverview);
  keymap.bind("b", toggleBeside);
  keymap.bind("mod+p", () => void openPrint());
  keymap.bind("t", () => void toggleText());
  keymap.bind("a", toggleAutoRead);
  keymap.bind("u", toggleRuler);
  keymap.bind("f5", togglePresentation);
  keymap.bind("mod+k", () => paletteOpen() ? closePalette() : openPalette(), { when: "always" });
  keymap.bind("escape", () => {
    if (paletteOpen())
      closePalette();
    else if (infoOpen() || statsOpen() || shortcutsOpen() || printOpen() || wordsOpen())
      [infoOpen, statsOpen, shortcutsOpen, printOpen, wordsOpen].forEach((dialog) => dialog.set(false));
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
    else if (activeHighlight() !== "")
      activeHighlight.set("");
    else if (selection())
      selection.set(null);
    else if (speech() !== "off")
      stopSpeech();
    else if (autoRead() !== "off")
      stopAutoRead();
    else if (presenting())
      togglePresentation();
    else if (besidePage() > 0)
      closeBeside();
    else if (rulerOn())
      toggleRuler();
    else
      settingsOpen.set(false);
  }, { when: "always" });
  keymap.bind("mod+r", () => rotateScreen(-90));
  keymap.bind("mod+shift+r", () => rotateScreen(90));
  keymap.bind("mod+0", resetScreenRotation);
  keymap.bind("mod+shift+m", () => setViewMode(viewMode() === "continuous" ? "single" : "continuous"));
  keymap.bind("mod+t", () => showSidebar.update((shown) => !shown));
  keymap.bind("mod+shift+f", toggleFullScreen);
  keymap.bind("f1", () => shortcutsOpen.set(true));

  // A document opens at its remembered page, so what is remembered comes first.
  const ready = Promise.all([loadLibrary(), loadMarks(), loadDictionaries(), loadShelf(), loadCatalogs(), loadPreferences(), loadNotes(), loadStats(), loadSync(), loadAnswers()]).then(() => {
    const keeping = [keepPreferences(), keepStats()];
    savePending = async () => {
      await Promise.all(keeping.map((save) => save()));
      await sync();
    };
    // Before any book opens: it is laid out as the reader left the settings.
    keepInStep();
    return Promise.all([applyTypeset(), rustEngine() ? applyEngine() : undefined]);
  });
  Application.on("openFiles", ({ paths }) => {
    void ready.then(() => openPaths(paths));
  });
  void loadGestureSettings();
  void loadSpeech();
  void loadAutoRead();
  watchDocument();
  watchBeside();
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
    void ready.then(() => {
      const last = recentDocuments()[0];
      // A file the system opened the reader with comes first.
      if (reopenLast() && last && !loading() && pages().length === 0)
        void openKnown(last);
    });

  return (
    <View testID="app" class="flex-1 bg-background" style={screenStyle()} onFileDrop={({ uris }) => openDropped(uris)}>
      <If when={!gestureSetupOpen()} else={<GestureSetupPage />}>
        <If when={!presenting()}>
          <ReaderToolbar />
          <DocumentTabs />
        </If>
        <View class="flex-1 min-h-0">
          <If when={pages().length > 0} else={<ReaderEmpty />}>
            <Reader />
          </If>
          <If when={shelfOpen() && pages().length > 0}>
            <View class="absolute bg-background" style={{ left: 0, top: 0, right: 0, bottom: 0 }}><Shelf /></View>
          </If>
          <If when={overviewOpen() && pages().length > 0}>
            <View class="absolute bg-background" style={{ left: 0, top: 0, right: 0, bottom: 0 }}><Overview /></View>
          </If>
          <If when={dictionaryOpen() && pages().length > 0}><DictionaryCard /></If>
          <If when={settingsOpen()}><SettingsPanel /></If>
          <If when={marking() !== "off"}><MarkPrompt /></If>
          <If when={capturing()}><CapturePrompt /></If>
          <If when={drawing() !== "off"}><DrawBar /></If>
          <If when={shownPicture() !== null}><PictureView /></If>
        </View>
        <If when={pages().length > 0 && speech() !== "off"}><SpeechBar /></If>
        <If when={pages().length > 0 && autoRead() !== "off"}><AutoReadBar /></If>
        <If when={pages().length > 0 && !presenting()}><StatusLine /></If>
      </If>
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
    titleBar={{ style: "hidden" }}
    defaultSize={{ width: 1200, height: 800 }}
    minSize={{ width: 640, height: 480 }}
    restoreBounds
  >
    {App}
  </Window>
));
