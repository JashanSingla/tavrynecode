# Hero editor UI reference

This folder preserves the editor window used in the Tavryne Code hero so the same interface can be rebuilt in the native Rust/egui application.

It is a **reference, not a second implementation**. The marketing site remains the source of truth for the preview:

- Structure: `src/components/EditorWindow.tsx`
- Icons: `src/components/Icons.tsx`
- Styles: the editor block in `src/styles.css`
- Theme tokens: `THEMES[1]` (Obsidian) in `src/data.ts`

## Files

| File | Purpose |
| --- | --- |
| `hero-editor.png` | Full 1180 × 600 editor window at 1×, captured from the live component |
| `hero-editor.html` | Self-contained browser reference with the full CSS, markup, fonts, and inline SVG icons |
| `fonts/` | The four WOFF2 subsets used by the HTML reference, copied from `public/fonts/` |
| `tokens.json` | Machine-readable layout, colour, type, icon, and state tokens |
| `icons.svg` | SVG sprite containing the exact icons used in the editor chrome |
| `egui-reference.rs` | Non-compiled egui skeleton showing the panel order, metrics, theme, and icon strategy |

To view the HTML reference:

```bash
cd docs/hero-editor
python3 -m http.server 8099
# http://127.0.0.1:8099/hero-editor.html
```

## What this covers

Only the editor window. It does not cover the marketing nav, hero headline, page sections, buttons, or footer. Those are website chrome and should not be copied into the desktop app.

The preview is an authored demonstration of the real feature set. It is not a screenshot of the shipped application, and it does not claim to be pixel-identical to the current egui build. Use it as the visual target for the editor chrome described below.

## Window anatomy

```text
┌─ Frame 1180 × 618, 8px padding, 1px border, 8px radius ──────────────┐
│ ┌─ Editor 1162 × 600, 4px radius ──────────────────────────────────┐ │
│ │ Title bar 36px: lights · "main.rs — Tavryne Code" · NATIVE badge │ │
│ │ ┌──────┬───────────┬───────────────────────────────────────────┐ │ │
│ │ │ Rail │ Explorer  │ Main                                      │ │ │
│ │ │ 42px │ 172px     │ ┌─ Tabs 36px ───────────────────────────┐ │ │ │
│ │ │      │           │ │ main.rs ×  buffer.rs  theme.rs  +     │ │ │ │
│ │ │ Files│ EXPLORER  │ ├─ Breadcrumbs 29px ────────────────────┤ │ │ │
│ │ │ Search│ TAVRYNE  │ │ crates / tavryne / src / main.rs  Run │ │ │ │
│ │ │ Git  │  crates   │ ├─ Code area (flex) ────────────────────┤ │ │ │
│ │ │ Run  │   app     │ │ gutter 45px │ code 11.5/1.7 │ minimap│ │ │ │
│ │ │      │   buffer  │ │             │               │ 78px   │ │ │ │
│ │ │ ...  │   editor  │ │             │               │        │ │ │ │
│ │ │      │   ...     │ │             │               │        │ │ │ │
│ │ │ Gear │  main.rs M│ │             │               │        │ │ │ │
│ │ │      │ Cargo.toml│ └─────────────┴───────────────┴────────┘ │ │ │
│ │ └──────┴───────────┴───────────────────────────────────────────┘ │ │
│ │ Status bar 25px: main* · git main · 0 problems · Ln 7, Col 31 …  │ │
│ └──────────────────────────────────────────────────────────────────┘ │
└──────────────────────────────────────────────────────────────────────┘
```

## Component tree

```text
EditorWindow
├── TitleBar
│   ├── TrafficLights (3 × 9px circles, 7px gap)
│   ├── WindowTitle ("main.rs — Tavryne Code")
│   └── Badge ("NATIVE", 8px, pill)
├── Body
│   ├── ActivityRail (42px)
│   │   ├── Files (active)
│   │   ├── Search
│   │   ├── Git
│   │   ├── Run
│   │   ├── Spacer
│   │   └── Settings
│   ├── Explorer (172px)
│   │   ├── Header ("EXPLORER" + ellipsis)
│   │   └── Tree
│   │       ├── Root "TAVRYNE" (chevron open)
│   │       ├── Folder "crates" (open)
│   │       ├── Folders "app", "buffer", "editor", "syntax", "terminal", "theme", "ui"
│   │       ├── Folder "assets"
│   │       ├── File "main.rs" (modified, M)
│   │       └── File "Cargo.toml"
│   └── Main
│       ├── Tabs (36px)
│       │   ├── Active tab "main.rs" (dirty dot, close)
│       │   ├── "buffer.rs"
│       │   ├── "theme.rs"
│       │   └── "+"
│       ├── Breadcrumbs (29px)
│       │   ├── Path "crates / tavryne / src / main.rs"
│       │   └── Run action
│       ├── CodeArea
│       │   ├── Gutter (45px, right aligned)
│       │   ├── Code lines (JetBrains Mono 11.5px / 1.7)
│       │   ├── Minimap (78px, 26 bars, 55% opacity)
│       │   └── FindBar (optional overlay)
│       └── TerminalPanel (optional, hidden in the hero)
└── StatusBar
    ├── Left: "main*" · git branch · "0 problems"
    └── Right: "2 cursors" · "Ln 7, Col 31" · "UTF-8" · "Rust"
```

## Layout metrics

All values are CSS pixels in the reference. In egui, treat them as logical points and multiply by `ctx.pixels_per_point()` only when rasterising icons or measuring physical pixels.

| Element | Value |
| --- | --- |
| Frame outer width | 1180px max |
| Frame padding | 8px |
| Frame border | 1px solid `rgba(239,240,241,0.22)` |
| Frame radius | 8px |
| Frame background | `#0f1012` |
| Editor radius | 4px |
| Editor height | 600px |
| Title bar | 36px, padding 0 14px |
| Traffic light | 9px diameter, 7px gap |
| Badge | 8px text, padding 2px 6px, 999px radius |
| Activity rail | 42px wide, padding 9px 0 |
| Rail item | 30 × 30px, 4px radius, 16px icon |
| Explorer | 172px wide, padding 9px 0 |
| Explorer header | 8.5px text, padding 0 12px 8px |
| Tree row | 24px high, padding-left `10 + depth × 12`px |
| Tabs | 36px high, padding 0 12px, 10.5px text |
| Active tab marker | 2px inset top accent |
| Dirty dot | 5px circle |
| Breadcrumbs | 29px high, padding 0 14px, 9.5px text |
| Code gutter | 45px wide, padding-right 12px, 10.5px text |
| Code | 11.5px / 1.7 line-height |
| Code padding | 12px 0 |
| Minimap | 78px wide, padding 13px 9px, 3px gap |
| Minimap bar | 2px high, 55% opacity |
| Find overlay | top 10px, right 92px, padding 5px 7px, 3px radius |
| Terminal head | 29px high, padding 0 12px, 9px text |
| Terminal body | padding 8px 12px 10px, 10px / 1.7 |
| Status bar | 25px high, padding 0 12px, 8.5px text |
| Status item gap | 12px between groups, 4px inside an item |

## Colour tokens — Obsidian

The hero uses the Obsidian theme, not the page's safety-orange accent. Keep this distinction when porting: the page accent is `#ff4a1f`; the editor accent is warm amber `#ffb86b`.

| Token | Value | Use |
| --- | --- | --- |
| `bg` | `#0b0b0c` | Editor ground, active tab |
| `panel` | `#111113` | Title bar, rail, explorer, tabs, terminal |
| `panel2` | `#17171a` | Active rail item, find bar |
| `line` | `#26262b` | Dividers, inactive traffic lights |
| `text` | `#ece9e2` | Code, active labels |
| `muted` | `#85827a` | Inactive labels, gutter, status text |
| `keyword` | `#ffb86b` | `use`, `fn`, `let`, `mut`, `mod` |
| `string` | `#a8d08d` | String literals |
| `type` | `#d8c3a5` | Type names, modules |
| `number` | `#ff9f6b` | Numeric literals |
| `comment` | `#66635c` | Gutter numbers, path separators |
| `accent` | `#ffb86b` | Active markers, dirty dot, Run, prompt |
| `selection` | `rgba(255,184,107,0.16)` | Cursor block, find toggle |
| `cursor` | `#ffb86b` | Caret / cursor edge |
| `status` | `#090909` | Status bar |
| `green` | `#a8d08d` | "0 problems" |
| `red` | `#ff7a7a` | Error / stop states |

Contrast: `text` on `bg` is 16.3:1; `muted` on `panel` is 4.8:1; `comment` on `bg` is 3.4:1. The gutter and comments are deliberately quieter than body text. If the native build targets WCAG AA for code, raise `comment` to at least `#8a877f` and keep `muted` at or above its current value.

## Typography

The reference uses JetBrains Mono for every label inside the window, including chrome. That keeps the preview coherent and matches the code-first tone. The native app can keep its existing UI face for chrome, but the measurements below assume a monospace face.

| Role | Size | Weight | Line height | Letter spacing |
| --- | --- | --- | --- | --- |
| Window title | 10.5px | 400 | 1.6 | 0.01em |
| Badge | 8px | 400 | 1 | 0.12em, uppercase |
| Explorer header | 8.5px | 400 | 1.6 | 0.12em, uppercase |
| Tree root | 9px | 400 | 24px row | 0.1em, uppercase |
| Tree rows | 10.5px | 400 | 24px row | 0 |
| Tabs | 10.5px | 400 | 36px row | 0 |
| Breadcrumbs | 9.5px | 400 | 29px row | 0 |
| Code | 11.5px | 400 | 1.7 | 0 |
| Gutter | 10.5px | 400 | 1.7 | 0 |
| Minimap | 2px bars | — | — | — |
| Status bar | 8.5px | 400 | 25px row | 0 |
| Find bar | 9.5px | 400 | 1.6 | 0 |

If a UI face is used for chrome, keep the 10–11px sizes and the same row heights. Do not enlarge chrome text to 14–16px; the density is part of the interface.

## Icons

The hero uses seven inline SVG icons plus two text glyphs. All stroke icons share `viewBox="0 0 24 24"`, `fill="none"`, `stroke="currentColor"`, `stroke-width="1.7"`, `stroke-linecap="round"`, `stroke-linejoin="round"`.

| Icon | Size | Where | Notes |
| --- | --- | --- | --- |
| Files | 16px | Activity rail, active | Document with folded corner and two lines |
| Search | 16px | Activity rail; find bar at 12px | Circle + diagonal handle |
| Git | 16px | Activity rail; status bar at 11px | Three nodes and two connectors |
| Play | 16px | Activity rail; breadcrumb Run at 11px | Filled triangle |
| Settings | 16px | Activity rail, bottom | Gear |
| Chevron down | 11px | Explorer tree | Rotated −90° when closed, 0° when open |
| Terminal | 11px | Terminal tab (optional) | Rounded rectangle, prompt chevron, line |
| Close `×` | text | Active tab | 50% opacity |
| Plus `+` | text | Tab strip | 15px |

`icons.svg` contains the exact paths. For egui, either draw these paths with `egui::Shape::line` at the target size, or rasterise the sprite at 2× and upload it as a texture. Do not substitute a different icon family; the line weight and silhouettes are part of the reference.

## States and behaviour

### Activity rail

- Inactive: `muted` icon, transparent background.
- Hover: `text` icon, `panel2` background.
- Active: `text` icon, `panel2` background, 2px inset accent bar on the left edge.
- Keyboard: each item is focusable; `Enter`/`Space` activates the view.

### Explorer

- Root and file rows: label in `text`; the root is 9px uppercase, files 10.5px.
- Folder rows: label in `muted` whether the folder is open or closed.
- Open folders: chevron at 0°. Closed folders: chevron at −90°.
- File rows: 7 × 9px outline file glyph, then the name.
- Modified file: `M` in `accent` at the right edge, 9px.
- Hover: row background `rgba(236,233,226,0.04)`.
- Selection: `panel2` background plus a 2px accent left edge, matching the rail.

### Tabs

- Inactive: `panel` background, `muted` text.
- Active: `bg` background, `text` text, 2px inset accent on the top edge.
- Dirty file: 5px accent dot before the name.
- Close: `×` at 50% opacity, full opacity on hover.
- The tab strip clips overflow; it does not wrap. A real implementation should allow horizontal scrolling when tabs exceed the width.

### Code area

- Gutter numbers are right-aligned in `comment`, never selectable.
- Code is `pre`-like: no wrapping, horizontal scroll in the real app.
- Cursor blocks in the reference use `selection` background with a 1px `cursor` left edge. A native editor should draw a 2px caret and a proper selection rectangle.
- The reference shows multiple cursor blocks (`buf`, `lang`, `text`, `path`, `theme`) to demonstrate multi-cursor support. They are illustrative, not a real selection model.
- Find overlay sits above the code at top 10px, right 92px (the minimap width plus 14px). It shows a query, a match count, and three toggles: `Aa`, `.*`, `ab`.

### Minimap

- 78px wide, 26 bars.
- Bars are 2px high with 3px gaps, widths between 28% and 90%.
- Bar tones: `line` for default, `keyword` for key lines, `string` for strings, `muted` for dim lines.
- 55% opacity over the editor ground.
- A real minimap should derive bar widths and tones from the document, and draw a viewport rectangle.

### Status bar

- Left: dirty state (`main*` in accent), git branch with 11px Git icon, `0 problems` in green.
- Right: cursor count, line/column, encoding, language.
- Height 25px; text 8.5px; groups separated by 12px.
- Keep the status bar visually quieter than the code. It is a readout, not a toolbar.

### Terminal panel (optional)

The hero hides the terminal panel (`showTerminal={false}`), but the component supports it:

- Head 29px with `terminal`, `problems`, `output`; active tab has a 1px bottom accent line.
- Body 10px / 1.7 with a `$` prompt in accent and a blinking caret.
- The panel sits below the code area, above the status bar.
- In the app, make it resizable and remember its height per session.

## Responsive behaviour in the preview

These rules exist so the marketing page can show the editor on small screens. They are not a recommendation for the desktop app, which should use resizable panels instead.

| Width | Behaviour |
| --- | --- |
| ≤ 820px | Hide activity rail, explorer, and minimap; reduce code to 11px; move find bar to right 10px |
| ≤ 620px | Title bar 30px; tabs 30px; hide inactive tabs; breadcrumbs 25px; code 9.5px / 1.75; status bar 22px; hide cursor count and line/column |
| ≤ 390px | Same as above; the editor is 330px tall in the hero |

For the native app, keep the rail and explorer visible by default at desktop widths, allow the explorer to collapse, and let the user resize the explorer, terminal, and split panes.

## Recreating this in Rust/egui

`egui-reference.rs` is a starting point, not production code. It uses the same panel order and metrics as the reference.

### Panel order

```rust
TopBottomPanel::top("titlebar").exact_height(36.0);      // full width
TopBottomPanel::bottom("statusbar").exact_height(25.0);  // full width
SidePanel::left("activity_rail").exact_width(42.0);
SidePanel::left("explorer").exact_width(172.0).resizable(true);
TopBottomPanel::top("tabs").exact_height(36.0);          // main column
TopBottomPanel::top("breadcrumbs").exact_height(29.0);   // main column
TopBottomPanel::bottom("terminal").resizable(true);      // main column, optional
SidePanel::right("minimap").exact_width(78.0);           // code area only
CentralPanel;                                            // code area
```

Order matters. Add the full-width title bar and status bar first, then the rail and explorer, then the main-column top panels, the terminal, and finally the minimap. The status bar has to be added before the side panels so it spans the full width; the minimap has to be added after the terminal so it covers only the code area. In egui, top and bottom panels stack in the order they are added, and side panels consume the remaining full height.

### Theme

Map the Obsidian tokens to `egui::Color32`. Keep the theme in the app's theme layer, not in the UI widget code. The product already supports TOML themes; this reference should become one more `EditorTheme` value, not a hard-coded palette.

### Code rendering

- Build one `egui::text::LayoutJob` per visible line, or one galley for the visible range.
- Use `TextFormat { font_id: FontId::monospace(11.5), color, .. }` for each token.
- Set `line_height` to `11.5 * 1.7 = 19.55` points.
- Draw the gutter as a separate right-aligned column with `FontId::monospace(10.5)` and the `comment` colour.
- Clip the code area with `ui.set_clip_rect`.
- Do not allocate a widget per character. Use galleys and a scroll offset.

### Icons

egui does not render SVG natively. Choose one:

1. **Shape drawing** — draw each path with `egui::Shape::line` at the target size. Best for crisp 16px icons and theme colouring.
2. **Rasterised texture** — render `icons.svg` at 2× or 3× with `resvg`/`usvg`, upload as an `egui::TextureHandle`, and draw with `Image`. Simpler, but less crisp when the UI scale changes.
3. **Font icons** — only if the app already ships an icon font; do not add one just for these seven icons.

Keep the 1.7px stroke weight at 24px viewBox; at 16px display size it reads as ~1.13 physical px, which is the intended hairline look.

### State boundaries

The UI layer should own:

- active activity view
- explorer open/closed and scroll offset
- open tabs, active tab, dirty flags
- cursor and selection
- code scroll offset
- minimap viewport
- terminal visibility and height
- focus and hover state

The engine crates should own the buffer, rope, syntax tokens, file system, terminal process, formatter, and theme data. The UI should read from them; it should not import engine internals into widget code, and the engine crates should not import egui. This matches the product's architecture rule: dependencies point down, rendering never leaks into the engines.

### Accessibility

- Every rail item, tab, tree row, and status action must be keyboard reachable.
- Give icon-only controls accessible names.
- Keep focus rings visible against both dark and light themes.
- Respect the OS reduced-motion setting for caret blink and any panel animation.
- Do not rely on colour alone for modified files, errors, or the active tab; pair colour with a marker (`M`, dot, underline).

## Porting checklist

- [ ] Title bar with traffic lights, centred title, and NATIVE badge
- [ ] Activity rail with Files, Search, Git, Run, Settings and active left bar
- [ ] Explorer with root, folders, files, modified marker, and 24px rows
- [ ] Tab strip with active top bar, dirty dot, close, and add
- [ ] Breadcrumbs with path and Run action
- [ ] Gutter, code tokens, cursor blocks, and horizontal clipping
- [ ] Minimap with 26 bars and 55% opacity
- [ ] Status bar with dirty state, branch, problems, cursor, position, encoding, language
- [ ] Optional terminal panel with tabs, prompt, and caret
- [ ] Obsidian palette and JetBrains Mono metrics
- [ ] Seven stroke icons at the correct sizes and weights
- [ ] Keyboard focus and accessible names
- [ ] Resizable explorer, terminal, and split panes in the native app

When the native implementation diverges, update this folder and the preview together. The reference is only useful if it stays honest.
