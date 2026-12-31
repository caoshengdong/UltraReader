import { effect, lifecycle, mount, signal, untracked, View } from "nsh";
import { Window } from "nsh/desktop";
import { TabBar } from "nsh/mobile";
import { Toaster } from "nsh-omarchy";
import { loadLanguage, t } from "./src/i18n";
import { loadLibrary } from "./src/library";
import { loadNotes } from "./src/notes";
import { loadSpeech } from "./src/aloud";
import { keepInStep, loadSync, sync } from "./src/in-step";
import { documentId, keep, loadPhone, lookThrough } from "./src/phone";
import { PhoneLibrary } from "./src/phone-library";
import { PhoneNotes } from "./src/phone-notes";
import { watchKnowledge, watchOpened } from "./src/knowledge";
import { loadCommons } from "./src/commons";
import { loadModels } from "./src/models";
import { listensToSystem } from "./src/phone-listen";
import { PhoneReader } from "./src/phone-reader";
import { syncOpen, SyncSheet } from "./src/phone-sync";
import { loadTheme } from "./src/themes";

const tab = signal(0);

function Home() {
  return (
    <View class="flex-1">
      <If when={tab() === 0} else={<PhoneNotes />}><PhoneLibrary /></If>
      <TabBar
        testID="phone-tabs" class="absolute inset-x-0 bottom-0" selectedIndex={tab()} onChange={({ index }) => tab.set(index)}
        items={[{ title: t("书架"), icon: "books.vertical", selectedIcon: "books.vertical.fill" }, { title: t("笔记"), icon: "highlighter" }]}
      />
      <If when={syncOpen()}><SyncSheet /></If>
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
