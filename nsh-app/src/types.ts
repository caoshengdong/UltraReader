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

/** A PDF keeps its pages as they are; a book is laid out on pages here; a comic is a picture a page. */
export type DocumentKind = "pdf" | "book" | "comic";

export interface DocumentInfo {
  /** Names the document by its content, wherever its file is. */
  id: string;
  title: string;
  pages: PageInfo[];
  outline: OutlineItem[];
  kind?: DocumentKind;
  /** For a book: the place in its text that each page starts with. */
  places?: string[];
  /** For a PDF whose text is set anew: the page of it, from 0, that each page begins on. */
  origins?: number[];
  /** What the pages are called, such as `iv`, where that is not only their number. */
  labels?: string[];
  /** The pages follow each other from right to left. */
  rightToLeft?: boolean;
  /** It has a form with fields to fill in. */
  form?: boolean;
  /** Beside it lies what `latex -synctex=1` writes, which leads to its source. */
  source?: boolean;
  /** For a book: long words of its language can be parted at the end of a line. */
  hyphens?: boolean;
  /** The book is Chinese, whose characters can be turned into others. */
  chinese?: boolean;
}

/** How books are laid out. Sizes are in points. */
export interface TypesetSettings {
  fontSize: number;
  lineHeight: number;
  margin: number;
  family: "serif" | "sans";
  /** An installed font by its name, or an empty text for the ones `family` stands for. */
  font: string;
  justify: boolean;
  /** Room between paragraphs in lines, and before them in ems; `null` as the language of the book has it. */
  paragraphGap: number | null;
  indent: number | null;
  /** Room after every letter, and how much thicker the strokes are, in ems. */
  letterSpacing: number;
  /** Long words are parted at the end of a line. */
  hyphenate: boolean;
  /** Chinese books in these characters, whichever they were written in, or `null` as they are. */
  characters: "simplified" | "traditional" | null;
  weight: number;
}

/** Where the notes of a book are once it is laid out anew. Pages count from 0. */
export interface Located {
  page: number;
  bookmarks: number[];
  highlights: { page: number; rects: PageRect[] }[][];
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

/** Selected text, with where it is on each of its pages, in reading order. */
export interface TextSelection {
  text: string;
  parts: SelectedPart[];
}

/** The selected text of one page. In a book, `from` and `to` name it whatever the layout. */
export interface SelectedPart {
  page: number;
  rects: PageRect[];
  from?: string;
  to?: string;
}

/** A place on a page: `page` from 0, `x` and `y` 0..1 before the reader rotates the page. */
export interface PagePlace {
  page: number;
  x: number;
  y: number;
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
  /** "on" while the camera images are kept, empty, or why they are not. */
  recording: string;
  preview: string | null;
}

export type FitMode = "auto" | "page" | "width" | "height";
/** One screen at a time, or all pages below each other. */
export type ViewMode = "continuous" | "single";
/** `cover`: two pages side by side, the first one alone as in a printed book. */
export type PageLayout = "single" | "double" | "cover";
export type PageColors = "original" | "sepia" | "green" | "gray" | "dark" | "black" | "own";
/** Colors of the reader's own, as `#rrggbb`. */
export interface OwnColors { paper: string; ink: string }
export type SidebarTab = "pages" | "outline" | "notes" | "search" | "knowledge";
export type GestureKind = "pinch" | "drag" | "scroll" | "hold" | "point" | "zoom";

/** The paper of a page before it is drawn. */
/** The color of the text on each paper. */
export const PAPER_INK: Record<Exclude<PageColors, "own">, string> = {
  original: "#18181a", sepia: "#43362a", green: "#26362a", gray: "#2a2c32", dark: "#d6d8dc", black: "#bcbdc2",
};
export const PAPER: Record<Exclude<PageColors, "own">, string> = {
  original: "#ffffff", sepia: "#f6ecd9", green: "#ddebd6", gray: "#e2e3e6", dark: "#18191e", black: "#000000",
};
