export interface PageInfo {
  width: number;
  height: number;
}

/** A heading of the document's outline. Pages count from 0; -1 is a heading that leads nowhere. */
export interface OutlineItem {
  title: string;
  page: number;
  depth: number;
}

export interface DocumentInfo {
  /** Names the document by its content, wherever its file is. */
  id: string;
  title: string;
  pages: PageInfo[];
  outline: OutlineItem[];
}

/** A part of a page, 0..1 from its top left corner, before the reader rotates it. */
export interface PageRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface TextMatch {
  /** From 0. */
  page: number;
  before: string;
  text: string;
  after: string;
  rects: PageRect[];
}

export interface TextSelection {
  page: number;
  text: string;
  rects: PageRect[];
}

/** What turned the page: a held palm or fist, a double pinch, or a page pulled between two fingers. */
export type GestureSource = "none" | "hold" | "pinch" | "drag";
export type GestureMode = "idle" | "pinching" | "turning" | "scrolling" | "pointing" | "zooming";

/** One answer of `Gestures.poll()`. Positions are 0..1 of the camera image as the reader sees it. */
export interface GestureSnapshot {
  /** 1 turns to the next page, -1 to the previous one. */
  event: number;
  source: GestureSource;
  mode: GestureMode;
  handVisible: boolean;
  handX: number;
  handY: number;
  /** Width / height of the camera image. */
  aspect: number;
  holdProgress: number;
  holdDirection: number;
  awaitingSecondPinch: boolean;
  /** 1 or more turns to the next page once the fingers open, -1 or less to the previous one. */
  turnProgress: number;
  /** Hand movement since the previous poll, in palm sizes. */
  scrollDelta: number;
  zoomDelta: number;
  pointerX: number;
  pointerY: number;
  /** x and y of the 21 MediaPipe hand landmarks. */
  landmarks: number[];
  status: string;
  /** The camera in use, or an empty text. */
  camera: string;
  /** The names of the connected cameras. */
  cameras: string[];
  preview: string | null;
}

export type FitMode = "auto" | "page" | "width" | "height";
/** One screen at a time, or all pages below each other. */
export type ViewMode = "continuous" | "single";
/** `cover`: two pages side by side, the first one alone as in a printed book. */
export type PageLayout = "single" | "double" | "cover";
export type PageColors = "original" | "sepia" | "dark";
export type SidebarTab = "pages" | "outline" | "search";
export type GestureKind = "pinch" | "drag" | "scroll" | "hold" | "point" | "zoom";
