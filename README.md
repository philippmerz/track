# Track

A small native diagramming app written in Rust with [`eframe`](https://github.com/emilk/egui/tree/main/crates/eframe) / `egui`.

Track is a flat, high-contrast wireframe canvas in a consistent dark mode. Everything sits on true black (`#000000`): white wireframe lines, labels and controls, grey drafting-grid markers, and monospaced technical chrome. Signal orange is reserved for the places that genuinely need an accent — selection, connector handles, the active document button, and drag previews. Each box has an editable label and an optional plain-text document attached to it.

## Run

```sh
cargo run --release
```

Requires Rust 1.95 or newer (edition 2024) and a working graphics driver. Rendering uses `wgpu`: Metal on macOS, and Vulkan / DX12 / GL fallbacks on other platforms.

On Linux, install the usual windowing development packages first, for example on Ubuntu:

```sh
sudo apt-get install libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev \
  libx11-dev libxcb1-dev libxcb-render0-dev libxcb-shape0-dev \
  libxcb-xfixes0-dev libgl1-mesa-dev libegl1-mesa-dev
```

## Interactions

| Action | Result |
| --- | --- |
| Double-click empty canvas | Creates a new box at the pointer and highlights it. |
| Hover a box | Reveals a small orange **+** circle embedded in the box's right outline. |
| Drag from the **+** circle | Draws a directed orthogonal arrow (dashed while free, solid while hovering a valid target); drop it on another box to connect them. |
| Click a box | Highlights it with an orange outline and corner brackets. The highlighted box has two square buttons above it. |
| Type while one box is highlighted | Edits the box's label. `Backspace`, `Enter`, paste and multi-line labels are supported. |
| Document button above box | Opens a sidebar with an editable plain-text document for that box. |
| **×** button above box | Deletes the box together with every arrow touching it. |
| Drag a box | Moves it (and all arrows update). |
| Drag on empty canvas | Rubber-band selection with a flat orange tint and outline. Every box it touches is highlighted with an orange border; no action buttons are shown. |
| Drag any highlighted box in a multi-selection | Moves the whole highlighted group together. |
| `Delete` / `Backspace` with multiple boxes highlighted | Deletes all highlighted boxes and their adjacent arrows. |
| Click one box of a multi-selection without moving | Collapses the selection to that single box. |
| `Shift` + drag on empty canvas | Adds the rubber-band selection to the current selection. |
| `Esc` | Clears the selection, or cancels an in-progress arrow drag. |
| Scroll / pinch | Scroll pans the canvas; `Cmd`/`Ctrl` + scroll or pinch zooms around the pointer. |
| `Cmd`/`Ctrl` + `0` | Resets pan and zoom. |
| `Space` + drag / middle-mouse drag | Pans the canvas. |

`Delete` is intentionally reserved for multi-selection: while a single box is highlighted, `Delete` does not eat the box because your keystrokes are editing the label.

## Development

```sh
cargo test                  # model + headless UI interaction tests
cargo clippy --all-targets  # lints
cargo fmt --all             # formatting
```

The tests combine model/geometry unit tests with headless UI tests that drive the real app through synthetic pointer and keyboard input, covering double-click creation, typing, edge dragging, document editing, action buttons, rubber-band selection, group dragging and deletion.

### Project layout

- `src/main.rs` — native window setup and the programmatically drawn app icon.
- `src/model.rs` — the diagram model (`Node`, `Edge`, `Diagram`) and model tests.
- `src/theme.rs` — palette, typography, embedded fonts, egui style setup and small wireframe icons.
- `src/canvas.rs` — pure canvas rendering and geometry: node text layout, orthogonal edge routing, drafting grid and empty state.
- `src/app.rs` — `TrackApp` state, frame orchestration, geometry and hit-testing.
- `src/app/chrome.rs` — top bar and document sidebar.
- `src/app/interaction.rs` — pointer and keyboard handling, including the interaction state transitions.
- `src/app/render.rs` — canvas paint pipeline, hover resolution and cursor state.
- `src/app/tests.rs` — headless UI interaction tests for `TrackApp`.
- `assets/fonts/` — Inter and JetBrains Mono static fonts (SIL Open Font License; see `Inter-LICENSE.txt` and `JetBrainsMono-OFL.txt`).

The board is kept in memory for the running session.
