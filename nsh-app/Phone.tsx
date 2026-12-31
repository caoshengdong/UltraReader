import { mount, View } from "nsh";
import { Window } from "nsh/desktop";
import { Toaster } from "nsh-omarchy";
import { loadLanguage } from "./src/i18n";
import { loadLibrary } from "./src/library";
import { documentId, loadPhone } from "./src/phone";
import { PhoneLibrary } from "./src/phone-library";
import { PhoneReader } from "./src/phone-reader";
import { loadTheme } from "./src/themes";

/** The app of a phone. `App.tsx` is that of a computer. */
function Phone() {
  return (
    <View class="flex-1 bg-background">
      <If when={documentId() !== ""} else={<PhoneLibrary />}><PhoneReader /></If>
      <Toaster />
    </View>
  );
}

mount(() => <Window id="main"><Phone /></Window>);

void Promise.all([loadLanguage(), loadTheme(), loadLibrary()]).then(loadPhone);
