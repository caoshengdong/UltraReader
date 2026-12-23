export interface PageInfo {
  width: number;
  height: number;
}

export interface DocumentInfo {
  title: string;
  pages: PageInfo[];
}

export interface GestureSnapshot {
  event: number;
  handVisible: boolean;
  handX: number;
  handY: number;
  status: string;
  preview: string | null;
}

export type FitMode = "auto" | "page" | "width" | "height";
export type ViewMode = "continuous" | "single";
export type SetupStep = 0 | 1 | 2 | 3;
