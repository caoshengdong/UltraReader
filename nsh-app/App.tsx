import { keymap, mount, View } from "nsh";
import { Application, currentWindow, Window } from "nsh/desktop";
import { Pdf } from "ultra-reader-native";
import { Toaster } from "nsh-omarchy";
import { loadLanguage } from "./src/i18n";
import { loadTheme } from "./src/themes";
import { Reader } from "./src/reader";
import {
  DocumentTabs, LinkDialog, PasswordDialog, ReaderEmpty, ReaderToolbar, SettingsPanel, settingsOpen,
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
import { askingFor, bindKey, loadKeys, ShortcutsDialog } from "./src/keys";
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
import { watchDocument, watchLeaving } from "./src/watch";
import { loadShelf, Shelf, shelfOpen, toggleShelf } from "./src/shelf";
import { StatsDialog, StatusLine } from "./src/status";
import { AutoReadBar, loadAutoRead, rulerOn, stopAutoRead, toggleAutoRead, togglePresentation, toggleRuler } from "./src/autoread";
import { loadSpeech, SpeechBar, stopSpeech, toggleSpeech } from "./src/speech";
import { keepPreferences, loadPreferences } from "./src/preferences";
import { closeGestureSetup, GestureSetupPage, gestureSetupOpen, loadGestureSettings, toggleGestures } from "./src/gestures";
import {
  applyEngine, applyTypeset, turnToSide, autoRead, presenting, readerWindow, toggleFullScreen, speech, changePage, changeZoom, closeDocument, cycleDocument, cycleFitMode, cyclePageColors, goBack, goForward, loading, openDocuments, openDropped, openKnown, openLastTabs, openPaths, reopenClosed, pages,
  pickPdf, readOn, reopenLast, resetScreenRotation, rotateClockwise, rotateCounterclockwise, rotateScreen, rustEngine, screenRotation, selection,
  setPageLayout, setViewMode, shortcutsOpen, showSidebar, toggleColumns, toggleCrop, toggleCurrentBookmark, viewMode, toggleText,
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
  bindKey("home", () => changePage(-100000));
  bindKey("end", () => changePage(100000));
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
  bindKey("mod+.", () => settingsOpen.update((open) => !open));
  bindKey("mod+,", () => settingsOpen.update((open) => !open));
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
  bindKey("b", toggleBeside);
  bindKey("mod+p", () => void openPrint());
  bindKey("t", () => void toggleText());
  bindKey("a", toggleAutoRead);
  bindKey("u", toggleRuler);
  bindKey("f5", togglePresentation);
  bindKey("mod+k", () => paletteOpen() ? closePalette() : openPalette(), { when: "always" });
  keymap.bind("escape", () => {
    if (askingFor() !== "")
      askingFor.set("");
    else if (paletteOpen())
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
  watchLeaving();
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
    void ready.then(async () => {
      const last = recentDocuments()[0];
      // A file the system opened the reader with comes first.
      const free = () => reopenLast() && !loading() && pages().length === 0;
      if (free() && !await openLastTabs() && last && free())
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
