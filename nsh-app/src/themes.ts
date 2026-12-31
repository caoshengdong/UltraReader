import { setColorScheme, setTheme, signal, Storage } from "nsh";
import { Omarchy } from "nsh-omarchy";
import { tr } from "./i18n";

/** The colors of a theme. The component set's tokens are all derived from them. */
interface Palette {
  id: string;
  name: string;
  mode: "light" | "dark";
  /** Toolbars, panels and dialogs. */
  background: string;
  /** Cards and raised controls. */
  surface: string;
  /** What lies behind the pages. */
  inset: string;
  foreground: string;
  secondary: string;
  bright: string;
  accent: string;
  onAccent: string;
  /** The current row, a pressed or hovered control. */
  selection: string;
  border: string;
  danger: string;
  warning: string;
  success: string;
}

const palette = (id: string, name: string, mode: "light" | "dark", colors: string): Palette => {
  const [background, surface, inset, foreground, secondary, bright, accent, onAccent, selection, border, danger, warning, success] =
    colors.split(" ").map((color) => `#${color}`);
  return { id, name, mode, background, surface, inset, foreground, secondary, bright, accent, onAccent, selection, border, danger, warning, success };
};

/**
 * The reader's own two come first: neutral grays, nearly black or white, with one blue. The warm
 * pair and the well-known palettes of editors follow, each with its published colors.
 *                                        background surface inset foreground secondary bright accent onAccent selection border danger warning success
 */
export const THEMES: Palette[] = [
  palette("light", tr("浅色"), "light", "ffffff f5f5f7 ececef 2b2b31 6e6e78 0c0c10 2f6fec ffffff e8eaf0 dedee4 d43f3f a86400 2b8a4b"),
  palette("dark", tr("深色"), "dark", "111114 18181c 060607 cfcfd6 8b8b94 f0f0f4 6ea8ff 0a0a0c 222228 26262c f2777a e3b464 79c98b"),
  palette("warm-light", tr("暖色浅色"), "light", "faf9f5 f0eee6 e8e6dc 3d3d3a 73726c 141413 2f6fec ffffff e6e3d8 dad7cc c8452f 9a6200 3f7d3a"),
  palette("warm-dark", tr("暖色深色"), "dark", "262624 30302e 1f1e1d d6d3c9 9c9a92 faf9f5 6ea8ff 141413 3a3937 3f3e3b f08a7e e3b464 8fc98a"),
  palette("tokyo-night", "Tokyo Night", "dark", "1a1b26 24283b 13141c a9b1d6 858baa c0caf5 7aa2f7 13141c 292e42 414868 f7768e e0af68 9ece6a"),
  palette("one-dark", "One Dark", "dark", "282c34 31353f 21252b abb2bf 7f848e e6e9ef 61afef 1b1f27 3e4451 3e4451 e06c75 e5c07b 98c379"),
  palette("nord", "Nord", "dark", "2e3440 3b4252 272c36 d8dee9 9aa3b5 eceff4 88c0d0 2e3440 434c5e 4c566a bf616a ebcb8b a3be8c"),
  palette("dracula", "Dracula", "dark", "282a36 343746 21222c dcdcd6 8f97bf f8f8f2 bd93f9 21222c 44475a 44475a ff5555 f1fa8c 50fa7b"),
  palette("catppuccin-mocha", "Catppuccin Mocha", "dark", "1e1e2e 313244 181825 bac2de 9399b2 cdd6f4 89b4fa 11111b 45475a 45475a f38ba8 f9e2af a6e3a1"),
  palette("catppuccin-latte", "Catppuccin Latte", "light", "eff1f5 e6e9ef dce0e8 4c4f69 6c6f85 303446 1e66f5 ffffff ccd0da bcc0cc d20f39 df8e1d 40a02b"),
  palette("gruvbox-dark", "Gruvbox Dark", "dark", "282828 3c3836 1d2021 d5c4a1 a89984 fbf1c7 83a598 1d2021 504945 504945 fb4934 fabd2f b8bb26"),
  palette("rose-pine", "Rosé Pine", "dark", "191724 1f1d2e 14121f cfcce6 908caa e0def4 c4a7e7 191724 26233a 403d52 eb6f92 f6c177 9ccfd8"),
  palette("solarized-dark", "Solarized Dark", "dark", "002b36 073642 00212b 93a1a1 6c8188 eee8d5 268bd2 fdf6e3 0e4553 1a4b57 dc322f b58900 859900"),
  palette("solarized-light", "Solarized Light", "light", "fdf6e3 eee8d5 e6dfc8 586e75 7b8b8f 073642 268bd2 fdf6e3 e4dcc4 d9d1b8 dc322f b58900 859900"),
];

/** The corners of `rounded-*` in what the app draws itself, round as those of its controls. */
const RADIUS = "0.5rem";

/** A palette as the tokens that classes and the component set name. */
function tokens(p: Palette): Record<string, string> {
  return {
    background: p.background, foreground: p.foreground, card: p.surface, "card-foreground": p.foreground,
    popover: p.background, "popover-foreground": p.foreground, primary: p.accent, "primary-foreground": p.onAccent,
    secondary: p.surface, "secondary-foreground": p.foreground, muted: p.inset, "muted-foreground": p.secondary,
    accent: p.selection, "accent-foreground": p.bright, destructive: p.danger, border: p.border, input: p.border, ring: p.accent,
    "chart-1": p.accent, "chart-2": p.success, "chart-3": p.warning, "chart-4": p.danger, "chart-5": p.secondary,
    sidebar: p.background, "sidebar-foreground": p.foreground, surface: p.surface, inset: p.inset, bright: p.bright,
    selection: p.selection, "on-accent": p.onAccent, danger: p.danger, warning: p.warning, success: p.success,
    "text-secondary": p.secondary, "omarchy-accent": p.accent,
  };
}

const STORAGE_KEY = "theme";
/** "system" follows the system's light or dark appearance, "omarchy" the Omarchy desktop's theme; else a palette's id. */
export const themeChoice = signal("system");

const find = (id: string) => THEMES.find((theme) => theme.id === id);

/** A color between two, `share` of the way to the second. */
function mix(from: string, to: string, share: number) {
  const part = (color: string, at: number) => parseInt(color.slice(at, at + 2), 16);
  return `#${[1, 3, 5].map((at) => Math.round(part(from, at) + (part(to, at) - part(from, at)) * share).toString(16).padStart(2, "0")).join("")}`;
}

/** A palette on the paper of a book: what is around the page is made of its two colors. */
export function onPaper(base: Palette, paper: string, ink: string): Palette {
  return {
    ...base, background: paper, surface: mix(paper, ink, 0.04), inset: mix(paper, ink, 0.07), foreground: ink, bright: ink,
    secondary: mix(paper, ink, 0.62), selection: mix(paper, ink, 0.09), border: mix(paper, ink, 0.12),
  };
}

interface Ground {
  paper: string;
  ink: string;
  /** The paper is white because the book has no other: a dark window stays as it is. */
  plain: boolean;
}

/** The paper the window takes on while a book is read. */
let ground: Ground | null = null;

export function setGround(next: Ground | null) {
  if (next?.paper === ground?.paper && next?.ink === ground?.ink && next?.plain === ground?.plain)
    return;
  ground = next;
  apply(themeChoice());
}

/** Whether a color is a dark one. */
export const isDark = (color: string) => [1, 3, 5].reduce((sum, at, index) => sum + parseInt(color.slice(at, at + 2), 16) * [0.3, 0.59, 0.11][index], 0) < 110;

function apply(choice: string) {
  if (ground && !ground.plain) {
    const mode = isDark(ground.paper) ? "dark" : "light";
    const own = find(choice);
    const base = own?.mode === mode ? own : THEMES[mode === "light" ? 0 : 1];
    Omarchy.stopFollowing();
    const colors = tokens(onPaper(base, ground.paper, ground.ink));
    setTheme({ cssVars: { theme: { radius: RADIUS }, light: colors, dark: colors } });
    setColorScheme(mode);
    return;
  }
  if (choice === "omarchy") {
    setTheme(null);
    Omarchy.followSystem();
    return;
  }
  Omarchy.stopFollowing();
  const one = find(choice);
  const usual = one ?? THEMES[0];
  const light = tokens(ground && usual.mode === "light" ? onPaper(usual, ground.paper, ground.ink) : usual);
  const dark = tokens(one ?? THEMES[1]);
  setTheme({ cssVars: { theme: { radius: RADIUS }, light, dark } });
  setColorScheme(one?.mode ?? "system");
}

export async function loadTheme() {
  const saved = await Storage.getItem(STORAGE_KEY).catch(() => null);
  if (saved && (saved === "omarchy" || saved === "system" || find(saved)))
    themeChoice.set(saved);
  apply(themeChoice());
}

export function chooseTheme(choice: string) {
  themeChoice.set(choice === "system" || choice === "omarchy" || find(choice) ? choice : "system");
  apply(themeChoice());
  void Storage.setItem(STORAGE_KEY, themeChoice()).catch(() => undefined);
}
