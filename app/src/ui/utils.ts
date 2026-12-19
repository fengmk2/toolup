// What the components in this folder share. They follow shadcn/ui (https://ui.shadcn.com): the same
// names, variants and classes, on NSH's unstyled `nsh/base` components. The theme's tokens are in
// `nsh.json`, with shadcn's default values (neutral).
import { platform } from "nsh";

/** In a terminal a component keeps to the character grid and draws no backgrounds behind text. */
export const terminal = platform.idiom === "terminal";

/** Joins classes, leaving out the empty ones. NSH resolves classes in order and a later class wins,
 * so a class passed after a component's own replaces it, as tailwind-merge does in shadcn/ui. */
export function cn(...classes: (string | false | null | undefined)[]): string {
  return classes.filter(Boolean).join(" ");
}
