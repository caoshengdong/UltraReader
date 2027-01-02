// The phone's app for `Phone.test.tsx`. Without a screen there is no tab bar of the system: a test says which tab is chosen.
import { host } from "nsh";
import "../Phone";
import { homeTab } from "./phone";

host.on("tab", (index) => homeTab.set(Number(index)));
