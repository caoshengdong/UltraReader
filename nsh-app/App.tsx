import { keymap, mount, View } from "nsh";
import { Application, currentWindow, Window } from "nsh/desktop";
import { Pdf } from "ultra-pdf-reader-native";
import { Omarchy, Toaster } from "nsh-omarchy";
import { Reader } from "./src/reader";
import { ReaderEmpty, ReaderToolbar, SettingsPanel, settingsOpen, ShortcutsDialog } from "./src/chrome";
import { closeGestureSetup, GestureSetupPage, gestureSetupOpen, loadGestureSettings, toggleGestures } from "./src/gestures";
import {
  changePage, changeZoom, cycleFitMode, fitMode, openPdfPath, pages, pickPdf,
  resetScreenRotation, rotateClockwise, rotateCounterclockwise, rotateScreen,
  screenRotation, shortcutsOpen, showSidebar, viewMode,
} from "./src/store";

function App() {
  Omarchy.followSystem();
  const win = currentWindow();
  const testSize = process.env.ULTRAPDF_WINDOW_SIZE?.split("x").map(Number);
  if (testSize?.length === 2 && testSize.every((value) => value > 0))
    setTimeout(() => win.setBounds({ size: { width: testSize[0], height: testSize[1] } }), 100);

  keymap.bind("mod+o", pickPdf);
  keymap.bind("space", () => changePage(1));
  keymap.bind("shift+space", () => changePage(-1));
  keymap.bind("pagedown", () => changePage(1));
  keymap.bind("pageup", () => changePage(-1));
  keymap.bind("down", () => changePage(1));
  keymap.bind("right", () => changePage(1));
  keymap.bind("up", () => changePage(-1));
  keymap.bind("left", () => changePage(-1));
  keymap.bind("home", () => changePage(-100000));
  keymap.bind("end", () => changePage(100000));
  keymap.bind("r", rotateClockwise);
  keymap.bind("shift+r", rotateCounterclockwise);
  keymap.bind("f", cycleFitMode);
  keymap.bind("plus", () => changeZoom(0.25));
  keymap.bind("minus", () => changeZoom(-0.25));
  keymap.bind("g", toggleGestures);
  keymap.bind("mod+.", () => settingsOpen.update((open) => !open));
  keymap.bind("escape", () => {
    if (gestureSetupOpen())
      void closeGestureSetup(false);
    else
      settingsOpen.set(false);
  });
  keymap.bind("mod+r", () => rotateScreen(-90));
  keymap.bind("mod+shift+r", () => rotateScreen(90));
  keymap.bind("mod+0", resetScreenRotation);
  keymap.bind("mod+shift+m", () => viewMode.update((mode) => mode === "continuous" ? "single" : "continuous"));
  keymap.bind("mod+t", () => showSidebar.update((shown) => !shown));
  keymap.bind("mod+f", () => win.setMode(win.state()?.mode === "fullScreen" ? "normal" : "fullScreen"));
  keymap.bind("f1", () => shortcutsOpen.set(true));

  Application.on("openFiles", ({ paths }) => {
    if (paths[0])
      void openPdfPath(paths[0]);
  });
  Application.on("quit", () => {
    void closeGestureSetup(false);
    void Pdf.shutdown();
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
    queueMicrotask(() => void openPdfPath(process.env.ULTRAPDF_TEST_FILE));
  else if (launch.args[0])
    queueMicrotask(() => void openPdfPath(launch.args[0]));

  return (
    <View class="flex-1 bg-background" style={screenStyle()}>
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
      <Toaster />
    </View>
  );
}

mount(() => (
  <Window
    id="main"
    title="Ultra PDF Reader"
    titleBar={{ style: "hidden" }}
    defaultSize={{ width: 1200, height: 800 }}
    minSize={{ width: 640, height: 480 }}
  >
    {App}
  </Window>
));
