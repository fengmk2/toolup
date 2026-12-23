// The mark of a tool beside its name: the project's own logo in the color of the text, or the
// first letter of the tool's name when the app has no logo of it. icons/tools/README.md says
// where each logo came from and under which terms.
import { Image, Text, token, View } from "nsh";
import bat from "./icons/tools/bat.svg";
import bun from "./icons/tools/bun.svg";
import claudeCode from "./icons/tools/claude-code.svg";
import codiff from "./icons/tools/codiff.svg";
import geminiCli from "./icons/tools/gemini-cli.svg";
import gh from "./icons/tools/gh.svg";
import git from "./icons/tools/git.svg";
import homebrew from "./icons/tools/homebrew.svg";
import jq from "./icons/tools/jq.svg";
import node from "./icons/tools/node.svg";
import npm from "./icons/tools/npm.svg";
import pnpm from "./icons/tools/pnpm.svg";
import preCommit from "./icons/tools/pre-commit.svg";
import rustup from "./icons/tools/rustup.svg";
import uv from "./icons/tools/uv.svg";
import vitePlus from "./icons/tools/vite-plus.svg";
import yarn from "./icons/tools/yarn.svg";

/** The logos the app has, by the tool's id in the catalog. */
const marks: Record<string, typeof git | undefined> = {
  bat,
  bun,
  "claude-code": claudeCode,
  codiff,
  "gemini-cli": geminiCli,
  gh,
  git,
  homebrew,
  jq,
  node,
  npm,
  pnpm,
  "pre-commit": preCommit,
  rustup,
  uv,
  "vite-plus": vitePlus,
  yarn,
};

/** The tool's mark in a square of `size` points. The name beside it says the same to a screen reader. */
export function ToolIcon(props: { id: string; name: string; size: number }) {
  return (
    <View accessibilityElementsHidden style={{ width: props.size, height: props.size }}>
      {marks[props.id] ? (
        <Image src={marks[props.id]!} style={{ width: props.size, height: props.size, tintColor: token("foreground") }} />
      ) : (
        <View
          class="bg-muted"
          style={{ width: props.size, height: props.size, borderRadius: Math.round(props.size / 4), alignItems: "center", justifyContent: "center" }}
        >
          <Text class="text-muted-foreground" style={{ fontSize: Math.round(props.size * 0.6) }}>
            {props.name.slice(0, 1).toUpperCase()}
          </Text>
        </View>
      )}
    </View>
  );
}
