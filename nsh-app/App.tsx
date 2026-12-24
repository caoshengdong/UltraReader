import { keymap, mount, View } from "nsh";
import { Application, currentWindow, Window } from "nsh/desktop";
import { Pdf } from "ultra-pdf-reader-native";
import { Omarchy, Toaster } from "nsh-omarchy";
import { Reader } from "./src/reader";
import {
  LinkDialog, PasswordDialog, ReaderEmpty, ReaderToolbar, SettingsPanel, settingsOpen, ShortcutsDialog,
} from "./src/chrome";
import { copySelection } from "./src/reader";
import { closeSearch, nextMatch, openSearch, searchOpen } from "./src/search";
import { loadLibrary, recentDocuments } from "./src/library";
import { keepPreferences, loadPreferences } from "./src/preferences";
import { closeGestureSetup, GestureSetupPage, gestureSetupOpen, loadGestureSettings, toggleGestures } from "./src/gestures";
import {
  changePage, changeZoom, cycleFitMode, cyclePageColors, goBack, loading, openDropped, openKnown, openPdfPath, pages,
  pickPdf, readOn, reopenLast, resetScreenRotation, rotateClockwise, rotateCounterclockwise, rotateScreen, screenRotation, selection,
  setPageLayout, setViewMode, shortcutsOpen, showSidebar, viewMode,
} from "./src/store";

function App() {
  Omarchy.followSystem();
  const win = currentWindow();
  const testSize = process.env.ULTRAPDF_WINDOW_SIZE?.split("x").map(Number);
  if (testSize?.length === 2 && testSize.every((value) => value > 0))
    setTimeout(() => win.setBounds({ size: { width: testSize[0], height: testSize[1] } }), 100);

  keymap.bind("mod+o", pickPdf);
  keymap.bind("space", () => readOn(1));
  keymap.bind("shift+space", () => readOn(-1));
  keymap.bind("pagedown", () => changePage(1));
  keymap.bind("pageup", () => changePage(-1));
  keymap.bind("down", () => readOn(1, 0.12));
  keymap.bind("right", () => changePage(1));
  keymap.bind("up", () => readOn(-1, 0.12));
  keymap.bind("left", () => changePage(-1));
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
  keymap.bind("mod+1", () => setPageLayout("single"));
  keymap.bind("mod+2", () => setPageLayout("double"));
  keymap.bind("mod+3", () => setPageLayout("cover"));
  keymap.bind("mod+f", openSearch);
  keymap.bind("mod+g", () => nextMatch(1));
  keymap.bind("mod+shift+g", () => nextMatch(-1));
  keymap.bind("mod+[", goBack);
  keymap.bind("alt+left", goBack);
  keymap.bind("mod+c", copySelection, { when: "notEditing" });
  keymap.bind("g", toggleGestures);
  keymap.bind("mod+.", () => settingsOpen.update((open) => !open));
  keymap.bind("escape", () => {
    if (gestureSetupOpen())
      void closeGestureSetup(false);
    else if (searchOpen())
      closeSearch();
    else if (selection())
      selection.set(null);
    else
      settingsOpen.set(false);
  }, { when: "always" });
  keymap.bind("mod+r", () => rotateScreen(-90));
  keymap.bind("mod+shift+r", () => rotateScreen(90));
  keymap.bind("mod+0", resetScreenRotation);
  keymap.bind("mod+shift+m", () => setViewMode(viewMode() === "continuous" ? "single" : "continuous"));
  keymap.bind("mod+t", () => showSidebar.update((shown) => !shown));
  keymap.bind("mod+shift+f", () => win.setMode(win.state()?.mode === "fullScreen" ? "normal" : "fullScreen"));
  keymap.bind("f1", () => shortcutsOpen.set(true));

  // A document opens at its remembered page, so what is remembered comes first.
  const ready = Promise.all([loadLibrary(), loadPreferences()]).then(() => {
    savePending = keepPreferences();
  });
  Application.on("openFiles", ({ paths }) => {
    if (paths[0])
      void ready.then(() => openPdfPath(paths[0]));
  });
  void loadGestureSettings();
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
  if (process.env.ULTRAPDF_TEST_FILE)
    void ready.then(() => openPdfPath(process.env.ULTRAPDF_TEST_FILE ?? ""));
  else if (launch.args[0])
    void ready.then(() => openPdfPath(launch.args[0]));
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
        <ReaderToolbar />
        <View class="flex-1 min-h-0">
          <If when={pages().length > 0} else={<ReaderEmpty />}>
            <Reader />
          </If>
          <If when={settingsOpen()}><SettingsPanel /></If>
        </View>
      </If>
      <ShortcutsDialog />
      <PasswordDialog />
      <LinkDialog />
      <Toaster />
    </View>
  );
}

let savePending = async () => {};

const finish = async () => {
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
    title="Ultra PDF Reader"
    titleBar={{ style: "hidden" }}
    defaultSize={{ width: 1200, height: 800 }}
    minSize={{ width: 640, height: 480 }}
    restoreBounds
  >
    {App}
  </Window>
));
