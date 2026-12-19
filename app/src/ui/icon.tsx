// A Lucide icon (../icons), in the color of a theme token. A terminal shows no images.
import { Image, token } from "nsh";
import type { Tokens } from "nsh";

export type IconSource = Parameters<typeof Image>[0]["src"] & {};

export function Icon(props: { src: IconSource; size?: number; color?: Exclude<keyof Tokens, "radius"> }) {
  const size = () => props.size ?? 16;
  return <Image src={props.src} style={{ width: size(), height: size(), tintColor: token(props.color ?? "foreground") }} />;
}
