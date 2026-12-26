import { Scroll } from "nsh";
import type { ViewProps } from "nsh";

/** A row of choices that may be wider than its panel, in a language of long words: it scrolls sideways. */
export function Sideways(props: { children?: ViewProps["children"] }) {
  return <Scroll horizontal scrollbar={false} style={{ flexGrow: 0 }}>{props.children}</Scroll>;
}
