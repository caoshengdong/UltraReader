import { signal } from "nsh";
import { windowState } from "nsh/desktop";
import { Gestures } from "ultra-reader-native";

/** The camera that looks at the hand now, as the camera loop names it. */
export const activeCamera = signal("");

/** Cameras that keep their own picture upright when the display they sit in is turned. */
const turnsItsOwnPicture = (camera: string) => /studio display/i.test(camera);

let sent = "";

/** What the camera's angle depends on, to notice when it has to be worked out again. */
function situation(interfaceTurn: number) {
  const display = windowState()?.display;
  const bounds = display?.bounds;
  return [
    interfaceTurn, activeCamera(), display?.id,
    bounds?.origin.x, bounds?.origin.y, bounds?.size.width, bounds?.size.height,
  ].join("|");
}

/**
 * A camera sits in its display and turns with it. Its images are turned back by as much as the
 * reader sees the picture turned: by the reader's own rotation of the interface, and by the
 * system's rotation of the display the window is on.
 */
export function sendCameraTurn(interfaceTurn: number) {
  sent = situation(interfaceTurn);
  // Without word of the window's display, the primary one: the desktop's coordinates start on it.
  const bounds = windowState()?.display?.bounds;
  const x = bounds ? bounds.origin.x + bounds.size.width / 2 : 0;
  const y = bounds ? bounds.origin.y + bounds.size.height / 2 : 0;
  const system = turnsItsOwnPicture(activeCamera()) ? 0 : Gestures.screenTurn(x, y);
  Gestures.rotation((interfaceTurn + system) % 360);
}

/** Sends the angle again when the camera, the display or its rotation is another one. */
export function followCameraTurn(interfaceTurn: number) {
  if (situation(interfaceTurn) !== sent)
    sendCameraTurn(interfaceTurn);
}
