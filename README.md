# Write_Open

A quiet macOS writing app for thinking through a draft. Try different wording right inside the text, fade passages you aren't sure about, and set sentences aside. When you want an editor's eye, optional AI ([OpenCode](https://opencode.ai)) can suggest alternatives, proofread, or preview trims—strictly on request, never unsolicited.

> Inspired by [Jason Fried's Write_On demo on X](https://x.com/jasonfried/status/2105403067793584590). Write_Open is an independent, open-source take built from scratch in Rust with [Rune](https://github.com/anomalyco/rune).

[![25-second Write_Open demo: marks draw in as Focus ends, a word swaps in place, a click on a mark opens Alternatives, a passage is ghosted, a sentence goes to Overflow, Lab previews a trim, and a removed version bursts. Click for the 1080p video.](assets/write-open-demo.gif)](assets/write-open-demo.mp4)

[Watch the 1080p MP4](assets/write-open-demo.mp4)

## What's inside

- **Alternatives** — Keep multiple versions of a word, sentence, or paragraph directly in the draft. Cycle wording in place, click any mark to inspect or reorder versions in the sidebar, or press **Backspace** at the end of a version to burst it away and reveal the previous one (**Cmd+Z** brings it back).
- **Ghosting** — Fade a passage back while keeping it in the draft so you can read around it without committing to a cut, then revive it anytime.
- **Overflow** — A scratchpad rail beside the page. Stash passages out of the way, then drag notes back onto the draft or insert them at the caret.
- **Lab** *(optional AI)* — Proofread punctuation and typos, flag weak, long, convoluted, off-tone, or hedged sentences, or preview a trim (10% to 50% shorter). Click any crossed-out cut to keep it before applying edits in one undo step.
- **Focus & craft** — Starts in Focus mode with only the page and word count; leaving Focus draws the marks back in down the page. Set in [OpenMono](https://github.com/anomalyco/openmono), with macOS Reduce Motion support and optional [sound effects](assets/sounds/README.md) (**Write_Open → Sound Effects**).
- **Files** — Saves your draft, alternatives, ghosts, and Overflow together in one `.writeopen` file. **Open** imports plain text and Markdown; **Share** copies or exports plain text and Markdown.

## Run on a Mac

Requires macOS, Rust `1.99.1+`, and Xcode Command Line Tools. The first build fetches the pinned Rune revision and Cargo dependencies.

```sh
./scripts/bundle-macos.sh
open target/release/Write_Open.app
```

Opens with a sample draft in Focus mode—click the word count (or press **Cmd+Shift+F**) for tools, or **Cmd+N** for a blank page. For development, run `cargo run --locked`.

## Keyboard shortcuts

Press **Cmd+/** in the app for the full reference, or right-click in the draft for writing actions.

| Action | Shortcut |
| --- | --- |
| Cycle wording in place | Hover + **Left/Right** (word/sentence) or **Up/Down** (paragraph) |
| Cycle wording at the caret | **Option+Arrow** |
| Remove current alternative | **Backspace** at the end of the passage |
| Reorder alternatives | Drag one in **Alternatives**, or **Option+Up/Down** on the focused one |
| Add alternatives for selection | **Ctrl+Shift+A** |
| Suggest alternatives *(OpenCode)* | **Ctrl+Shift+G**, or type `??` in **Add your version…** |
| Ghost / revive passage | **Ctrl+/** |
| Stash selection in Overflow | **Ctrl+Shift+X** |
| Insert from Overflow | **Ctrl+Enter** (or drag onto the draft) |
| Toggle Overflow / Lab / Focus | **Cmd+Shift+O** / **Cmd+Shift+L** / **Cmd+Shift+F** |
| AI Settings / Shortcuts | **Cmd+,** / **Cmd+/** |
| Dismiss current tool | **Esc** |

## Optional AI with OpenCode

Write_Open works fully offline without AI. Connect a local [OpenCode](https://opencode.ai) service to enable **Suggest** in Alternatives and **Lab** reviews:

1. [Install OpenCode](https://opencode.ai/docs/#install) and [connect a provider](https://opencode.ai/docs/providers/#setup) (or choose a local model). If the background service isn't running, start it with `opencode service start`.
2. In Write_Open, open **Write_Open → AI Settings…** (**Cmd+,**) and click **Check connection**.
3. Pick a text model (or **Use OpenCode's current model** to lock in its current selection) and click **Test model**.

**How requests work:**
- **Alternatives** sends the selected passage and up to 1 KiB of surrounding context from the same paragraph. Returned versions appear with a robot icon.
- **Lab** sends the current selection, or the full draft (up to 32 KiB) when nothing is selected.
- Requests go to your local OpenCode service, which forwards them to whichever provider or local model you configured. Clicking **Cancel** closes Write_Open's request and discards late replies.

---

Run `cargo test --locked` for the Rust suite and `./scripts/tear.sh` for generated sequences of file operations, AI requests, and edits. The [Tear guide](ARCHITECTURE.md#model-based-tests-with-tear) covers replaying failures and inspecting recordings.

For code layout, `.writeopen` format details, and recording the demo, see [ARCHITECTURE.md](ARCHITECTURE.md).

## License

[MIT](LICENSE). Bundled [OpenMono](assets/fonts/openmono/OFL.txt) and [OpenMono Nerd](assets/fonts/openmono-nerd/NERD-FONTS.md) fonts and [sound effects](assets/sounds/README.md) remain under their respective licenses.
