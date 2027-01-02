import { effect, lifecycle, mount, untracked, View } from "nsh";
import { Window } from "nsh/desktop";
import { TabBar } from "nsh/mobile";
import { Toaster } from "nsh-omarchy";
import { loadLanguage, t } from "./src/i18n";
import { loadLibrary } from "./src/library";
import { loadNotes } from "./src/notes";
import { loadSpeech } from "./src/aloud";
import { keepInStep, loadSync, sync } from "./src/in-step";
import { documentId, homeTab, keep, loadPhone, lookThrough } from "./src/phone";
import { PhoneLibrary } from "./src/phone-library";
import { PhoneNotes } from "./src/phone-notes";
import { watchKnowledge, watchOpened } from "./src/knowledge";
import { loadCommons } from "./src/commons";
import { loadModels } from "./src/models";
import { listensToSystem } from "./src/phone-listen";
import { PhoneReader } from "./src/phone-reader";
import { PhoneSettingsTab, SettingsSheets } from "./src/phone-settings";
import { loadTheme } from "./src/themes";

function Home() {
  return (
    <View class="flex-1">
      <If when={homeTab() === 0}><PhoneLibrary /></If>
      <If when={homeTab() === 1}><PhoneNotes /></If>
      <If when={homeTab() === 2}><PhoneSettingsTab /></If>
      <TabBar
        testID="phone-tabs" class="absolute inset-x-0 bottom-0" selectedIndex={homeTab()} onChange={({ index }) => homeTab.set(index)}
        items={[{ title: t("书架"), icon: "books.vertical", selectedIcon: "books.vertical.fill" }, { title: t("笔记"), icon: "highlighter" }, { title: t("设置"), icon: "gearshape", selectedIcon: "gearshape.fill" }]}
      />
      <SettingsSheets />
    </View>
  );
}

/** The app of a phone. `App.tsx` is that of a computer. */
function Phone() {
  let away = false;
  listensToSystem();
  watchOpened();
  watchKnowledge();
  effect(() => {
    // Books may have been put into the app's folder, or taken out of it, while it was away.
    // The system may stop it before it hears of the background.
    if (lifecycle() !== "active") {
      if (!away)
        untracked(keep);
      away = true;
      void untracked(sync);
    } else if (away) {
      away = false;
      void lookThrough();
      void untracked(sync);
    }
  });
  return (
    <View class="flex-1 bg-background">
      <If when={documentId() !== ""} else={<Home />}><PhoneReader /></If>
      <Toaster />
    </View>
  );
}

mount(() => <Window id="main"><Phone /></Window>);

void Promise.all([loadLanguage(), loadTheme(), loadLibrary(), loadNotes(), loadSync(), loadSpeech(), loadModels(), loadCommons()]).then(loadPhone).then(() => { keepInStep(); });
