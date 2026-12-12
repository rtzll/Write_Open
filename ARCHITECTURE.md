# Write_Open architecture

Write_Open is a Rust desktop app. Rune owns the window, text input, layout, rendering, accessibility, and motion. The app owns the writing workflow and document format. OpenCode powers Lab and suggested alternatives.

## How a change flows through the app

```mermaid
flowchart LR
    Input["Rune events"] --> State["Application state and commands"]
    State --> Draft["Draft and Rune TextEdit"]
    State --> View["Rune view tree"]
    Draft --> View
    State --> Store["Draft files and session recovery"]
    State --> OpenCode["Lab and alternatives via OpenCode and Rune Latest"]
    OpenCode --> State
```

`main.rs` registers one `AppSpec<State>`. Menus, keyboard shortcuts, buttons, and file-drop handlers dispatch to the same `State` commands where they perform the same action. Views build Rune elements and wire those commands to controls. Commands use Rune’s `Tx` for focus, scrolling, dialogs, clipboard access, and scheduling.

Typing enters through Rune’s editor and calls `Draft::sync_input` to reconcile alternative ranges with the new text. A command that replaces text, such as choosing a variant or applying Lab cuts, goes through `Draft::apply_replacements`. It validates the whole batch against the current UTF-8 text, applies edits from right to left in one Rune undo group, then remaps alternative ranges.

## Where to make a change

| Area | Start here |
| --- | --- |
| Desktop entry point and menus | [`src/main.rs`](src/main.rs) |
| Workspace state and Focus | [`src/app.rs`](src/app.rs) |
| Window key routing and shortcut labels | [`src/app/shortcuts.rs`](src/app/shortcuts.rs) |
| Alternative selection, versions, and suggestions | [`src/app/alternatives.rs`](src/app/alternatives.rs), [`src/ui/rails/alternatives.rs`](src/ui/rails/alternatives.rs) |
| OpenCode requests and AI provenance | [`src/app/ai_suggestions.rs`](src/app/ai_suggestions.rs), [`src/opencode.rs`](src/opencode.rs) |
| Overflow commands and selected-text dragging | [`src/app/overflow.rs`](src/app/overflow.rs), [`src/ui/rails/overflow.rs`](src/ui/rails/overflow.rs) |
| Writing actions and their context menu | [`src/app/writing.rs`](src/app/writing.rs), [`src/ui/writing_menu.rs`](src/ui/writing_menu.rs) |
| Draft ranges, variant groups, ghosts, and the file schema | [`src/document.rs`](src/document.rs) |
| Native dialogs, save confirmation, and recovery scheduling | [`src/app/files.rs`](src/app/files.rs) |
| Serialization and queued disk writes | [`src/store.rs`](src/store.rs), [`src/app/file_worker.rs`](src/app/file_worker.rs) |
| Lab prompts, results, commands, and previews | [`src/lab/ai.rs`](src/lab/ai.rs), [`src/app/review.rs`](src/app/review.rs), [`src/ui/review.rs`](src/ui/review.rs) |
| Workspace layout and chrome | [`src/ui.rs`](src/ui.rs), [`src/ui/chrome.rs`](src/ui/chrome.rs) |
| Sample draft and named Rune scenes | [`src/app/demo.rs`](src/app/demo.rs) |
| macOS bundle layout, document association, and signing | [`scripts/bundle-macos.sh`](scripts/bundle-macos.sh) and [`macos/Info.plist`](macos/Info.plist) |

## Draft and editor

- **Alternatives** attach a stable group ID and one or more versions to a UTF-8 byte range. The selected version matches the text in that range. Choosing a word variant can also adjust a preceding English *a* or *an* in the same undo step. When repeated passages make a paste or deletion ambiguous, the editor uses the caret to identify the edited copy. Batch replacements skip unchanged spans to preserve nested groups.
- **Ghosts** are color marks in the main `TextEdit`. The words stay in the document and remain part of the word count and plain-text export.
- **Overflow** has its own `TextEdit` and undo history. Moving a passage removes it from the draft and appends it to Overflow. Inserting a note copies it into the draft. Rune’s selection boxes make highlighted notes draggable, and both drag sources use Rune’s text hit-testing to find the insertion point.
- **Lab** holds a preview against the current draft. Findings can highlight passages, suggest replacements, or propose cuts. Applying the included edits commits one undoable batch. Editing the draft clears the preview.

Rune owns text undo and redo. The draft keeps up to 32 snapshots of alternatives in each direction so identical wording at different points can have different choices. A text fingerprint identifies where a coalesced edit ends without keeping a full copy of the draft per keystroke. The draft checks every selected passage against the restored text before reinstating the groups. When a snapshot is unavailable, the draft remaps the current ranges.

## Rendering and motion

[`editor.rs`](src/ui/editor.rs) binds Rune’s `text_input` to the draft with `on_edit`. The draft and Overflow attach `on_submit` to insert a newline on Return. Overflow handles Ctrl+Enter in its own `on_input_key` callback. Rune keeps text navigation, selection, and undo for each field.

[`annotations.rs`](src/ui/annotations.rs) anchors highlights, underlines, and variant indicators to Rune’s shaped text. At the pinned revision, a keyed `TextHighlight` exposes its bounding box through `Cx::layout_in`. A wrapped underline needs one box per visual line, so the app asks Rune to measure smaller ranges and groups the returned boxes by line. Add new text effects at this boundary so rendering can evolve independently of the saved document.

Rune’s key capture routes unmodified arrows to the hovered annotation. Away from the marks, the editor handles ordinary caret movement. Keyboard cycling applies the same variant edit as selecting an item in the rail and remaps both selection endpoints across the replacement. While the Alternatives list has focus, Rune’s `focus_group` handles Up and Down. Return chooses the focused version, and Delete removes it. Recent consecutive removals keep a bounded history for Undo and Redo. A removal that changes the draft saves Rune’s `TextEdit` with its native history so it can restore the editor and alternatives together.

The shortcut overlay and toolbar hints format the same Rune `Chord` values that the key handler matches. `El::modal_tx` handles focus trapping and Escape for dialogs. RuneKit’s menu handles the writing actions popup. Lab uses `El::anchored_fit` to fit above its footer button and `El::on_escape` to dismiss the active Lab surface. The trim preview leaves the draft available for clicking passages to keep.

Overflow places drag targets over `Cx::field_selection_rects`. A drag snapshots its payload on press. During movement, a Rune `Live` offset updates the excerpt without rebuilding the view for each pointer event. On drop, `Tx::text_offset_at` resolves the insertion point in the draft.

[`palette.rs`](src/ui/palette.rs) holds the color system. [`motion.rs`](src/ui/motion.rs) holds the transitions for rails, Lab, and controls. Pointer-opened tools animate in place. Keyboard shortcuts and Focus land immediately. Reduce Motion uses fades for the rail and Lab transitions. Keep element keys stable since Rune uses them for layout lookup, focus, and headless tests.

Backspace at the end of a passage with alternatives removes its current version. Rune handles ordinary Backspace editing elsewhere. On removal, `Tx::read_presented` reads the sidebar label or draft range before layout changes. The edit commits immediately. In the draft, a paint-only highlight hides the replacement for 180 ms while Rune’s finite `Sequence` tracks scatter clipped slices of the outgoing glyphs. Both surfaces use Rune’s vector paths, radial gradients, and sparks for the flame. `Tx::wake_at` clears the overlay after the embers fade. Reduce Motion reveals the replacement immediately. The optional sound cue uses Rune’s `Player`.

Rune registers OpenMono Regular for the draft, sidebars, and shortcut labels. Rail headings and the shortcut overlay title use OpenMono Semibold with tighter tracking. The rails occupy the full window height, and the title and footer controls sit above them. [OpenMono 1.001](https://github.com/anomalyco/openmono/releases/tag/v1.001) · [Bundled font license](assets/fonts/openmono/OFL.txt)

[`icons.rs`](src/ui/icons.rs) draws interface glyphs from the bundled OpenMono Nerd face. RuneKit buttons supply their text labels and shortcuts for tooltips and accessibility. [Icon attribution and licenses](assets/fonts/openmono-nerd/NERD-FONTS.md)

## Storage and recovery

**Draft files.** A `.writeopen` file is versioned JSON. Version 1 stores plain text, Rune’s rich-text HTML, ghost ranges, Overflow text, and groups with alternatives. The loader uses the HTML when its decoded text matches the saved plain text. Otherwise it restores the plain text and valid ghost ranges. It filters invalid or duplicate alternative groups. An imported UTF-8 text or Markdown file becomes a new draft that saves as `.writeopen`.

**Session recovery.** Edits schedule a snapshot after a 650 ms pause on Rune’s `Tx::clock`, using `Tx::wake_at` to wake the poll hook. Only one recovery write can be in flight, so further edits schedule a snapshot of the latest state. Rune’s close and quit request hooks flush pending edits before deciding whether to show the save confirmation. An unsaved draft can close without confirmation once recovery has written its latest revision with the current file path. Save As can change the path while the revision stays the same. The session includes the draft, its file path if saved, and whether it has unsaved changes. On macOS the default is `~/Library/Application Support/Write_Open/Session.json`. Set `WRITE_OPEN_SESSION` to a separate path for isolated testing, or to an empty value to disable recovery.

On restart, unsaved session edits take priority. For a clean session, the app opens the current `.writeopen` file when it can read and validate it, falling back to the snapshot otherwise. This covers a save that reached disk just before the app stopped. Each write creates a temporary file exclusively and skips any name left behind by a previous process.

**Writes.** One worker processes desktop save, recovery, and export requests in order. It writes and syncs a temporary file in the destination directory, then renames it into place. Rune’s `AppHandle::update_if` delivers results to the UI thread. The saved draft revision determines whether the current document can be marked clean. Edits made during the write stay dirty. Each background open has its own request number, even for repeated reads of the same path. Saving to a path supersedes any pending reload of that path so an earlier read cannot replace the saved text.

## Suggestions

**Suggest** asks OpenCode for alternatives to the current wording of the active group. The Suggest button, the Suggest alternatives action and `??` in the alternatives composer, which Rune’s `on_input_change` recognizes, all start the same request. Without OpenCode, Suggest shows a notice that links to AI Settings. It looks for the running service’s private registration under `$XDG_STATE_HOME/opencode` or `~/.local/state/opencode`. It authenticates to HTTP loopback and confirms the service’s identity via `/api/info`. It then calls the one-shot text generation endpoint with the passage, its scope, and a bounded amount of adjacent text from the same paragraph. The request names a model only when the writer selects an override. [OpenCode API](https://opencode.ai/docs/api#generate) · [Hex service contract](https://github.com/anomalyco/hex/blob/dev/docs/opencode-compatibility.md)

**AI Settings** uses RuneKit’s dialog and searchable combobox. Opening it or refreshing reads the OpenCode text model catalog and its default. The file worker saves the chosen model in `AI.json` in Rune’s app config directory, using the provider and catalog IDs. OpenCode’s default follows the model last used in OpenCode, so choosing its current model, or passing a test while none is saved, keeps the model it resolves to. Lab and Alternatives snapshot that choice when starting a request. **Test model** sends a short synthetic prompt through the same endpoint and checks the JSON response. A separate Rune `Latest` worker handles these settings requests. Closing Settings cancels the active check or test.

Rune’s `Latest` runs the request on its worker pool. The waker delivers the result to the UI thread through `AppSpec::poll`. A reply applies only while the same document, group, scope, range, wording, and nearby context are active. Closing Alternatives, changing the target, or clicking Cancel closes the active loopback socket and drops the result. OpenCode controls any work already submitted to its provider. Discovery, route fallback, and a single retry for a still-loading model share a 25-second deadline. Rune’s `Sequence` animates the waiting marks. Reduce Motion keeps them still.

OpenCode’s versions are appended without duplicates. They carry the saved AI provenance flag and get a robot glyph. Versions from the earlier offline Suggest keep their Suggested label in drafts that have them. The writer chooses when to apply them.

**Lab** uses the same OpenCode client on an independent Rune `Latest` request. Each action supplies a review-specific prompt and captures the selected passage or draft. The reply contains exact quotes, optional replacements, and short reasons. Lab resolves the quotes against the snapshot, checks Unicode word boundaries, and rejects ambiguous or overlapping ranges. Proofreading and filler can supply edits. Trims accept deletions within the chosen level’s budget. Other checks highlight passages. The same `Preview` handles findings, click-to-keep, and a single Rune undo group on apply. Editing or replacing the draft, entering Focus, or dismissing the pending Lab surface cancels the request.

## Develop and verify

Run these commands from the project directory.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

The document tests cover range validation, Unicode, variant undo, and file round-tripping. Property-based tests under `pbt` submodules (`document`, `lab::ai`, `opencode`, and `store`) use [Ephyra](https://github.com/datadog-labs/ephyra) as part of `cargo test --locked`. Run deeper sweeps with `EPHYRA_TESTS=10000 cargo test --locked pbt`, replay a failing seed with `EPHYRA_REPLAY=<seed>:<iter>`, verify custom generators with `cargo test --locked __ephyra_check -- --ignored`, or collect instrumented coverage and HTML reports into `.ephyra/` via `ephyra test -- pbt` (`ephyra visualize` serves them locally). [Rune runtime tests](src/ui/tests.rs) use the desktop app builder with an isolated sample draft. They exercise Lab edits, Overflow drag, Focus, reduced motion, dialog dismissal, and the open and save flow.

Run `cargo test --locked opencode::tests -- --ignored` where the process can open loopback sockets to verify HTTP cancellation and the model startup retry against a fixture service.

### Model-based tests with Tear

[The test host](src/app/tear.rs) drives Write_Open commands from the Rust unit-test binary. `cargo test --locked` exercises short paths through all four models. For generated sequences, [the runner](scripts/tear.sh) installs the matching [Tear](https://github.com/anomalyco/tear) CLI under `target/tear-tools` on first use. Both the CLI and the development dependency use the revision in `Cargo.toml`.

```sh
./scripts/tear.sh
./scripts/tear.sh files --seed 42 --runs 200
./scripts/tear.sh --runs 1000 --max-steps 50 --keep-going --out target/tear-report.json
```

| Model | What Tear varies | What must hold |
| --- | --- | --- |
| [`files`](src/app/files/tear.rs) | Edits, Overflow notes, saves, opens, failed writes, recovery deadlines, confirmations, exit and restart | Clean drafts match disk. Older completions preserve new edits. A recovered draft has the right text and path. |
| [`ai`](src/app/tear/ai.rs) | Suggest, Lab, model tests and switches, valid and malformed replies, cancellation, retries, focus and document changes | Requests use the selected model. Cancelled replies stay discarded. AI text enters the draft only when the writer chooses a suggestion or applies a review. |
| [`history`](src/app/tear/history.rs) | Adding, cycling, reordering and removing versions, typing, native undo and redo, removal undo and redo | Text, UTF-8 ranges, selected wording and the original choice agree with a separate list of versions. New edits clear the removal redo history. |
| [`workspace`](src/app/tear/workspace.rs) | Moving text to and from Overflow, ghost marks, switching alternatives, keeping and applying Lab findings, reloading JSON | Notes, marked text and choice provenance survive shifts and reloads. Draft changes dismiss stale previews. |

File trials run the real worker in a temporary directory. Tear chooses when the UI processes each result in queue order. Restart drops the UI and pending acknowledgements after the worker finishes disk I/O. Separate [storage tests](src/store/tests.rs) interrupt child processes before and after the atomic rename.

The AI model supplies synthetic responses before service discovery and waits for Rune’s worker wake before polling. It can cancel a request while the provider is working or after the reply lands. Rune rendering and HTTP transport have their own tests above.

Tear shrinks a failure and prints a replay token. Keep the failing revision and model ID together with the token, since changing the available actions can change replay. Substitute the printed token for `TOKEN` and use the failing model’s name. The recording includes a standalone viewer in `target/tear-recording/index.html`.

```sh
./scripts/tear.sh files --replay TOKEN --twice --record target/tear-recording
./scripts/tear.sh ai --seed 91 --runs 1 --record target/tear-ai
```

To check the models themselves, run `./scripts/tear.sh --seed 314 --plant-bug`. This intentionally exits with code 1. Expect `stale-save-dirty`, `cancelled-token`, `removal-history` and `overflow-notes` failures. Replay a planted failure with `--plant-bug`, then omit that option to check the same sequence against normal behavior.

### Visual checks

Use Rune’s named scenes to inspect a change visually. The entry point uses Rune’s parsed arguments to initialize both named scenes and headless runs with sample state, independent of the user’s recovery file.

```sh
cargo run --locked -- --scene alternatives --size 1080x700 --scale 1 --chrome \
  --snap target/alternatives.png --tree target/alternatives.json
```

Other scenes are `blank`, `marks`, `focus`, `overflow`, `lab`, and `trim`. Use the same scene, size, and scale for before-and-after comparisons.

The README demo is recorded from these scenes with scripted input. Each chapter in [`scripts/record-demo.py`](scripts/record-demo.py) names its scene, pointer moves, clicks, and keys. Change a chapter there, then rerun the script to replace `assets/write-open-demo.mp4` and `assets/write-open-demo.gif`. It needs Pillow and ffmpeg.

```sh
python3 scripts/record-demo.py
```

Use the [bundle instructions](README.md#run-on-a-mac) to test opening a `.writeopen` file by double-clicking it in Finder. `./scripts/bundle-macos.sh --debug` produces the development bundle in `target/debug/`. The script applies a local ad hoc signature.
