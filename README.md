# MotionDesk

A Chrome extension (Manifest V3) that re-themes the Zoho Desk agent app with
the Motion themes. Runtime is one stylesheet plus an 824-byte content script;
everything else happens at build time in Rust.

## Build

```powershell
cargo run -p motiondesk-build              # -> dist/ (unpacked extension)
cargo run -p motiondesk-build -- --watch   # rebuild on every change (dev build)
cargo run -p motiondesk-build -- --zip     # release build + MotionDesk-<version>.zip for the Web Store
cargo run -p motiondesk-build -- --strict  # treat contrast warnings / bad user themes as errors
```

On macOS/Linux the same commands work in Terminal (needs Rust from
<https://rustup.rs>). Either way, clone
[Motion-Shared](https://github.com/MaybeMotion/Motion-Shared) next to this
repo as `MotionShared/` (the build reads `../MotionShared/motion-theme`).

Each build prints the content script and stylesheet sizes, how many Zoho
variables were mapped, and any WCAG AA contrast warnings.

`--dev` and `--watch` builds add `dev-reload.js`: a service worker that reloads
the extension and refreshes open Zoho Desk tabs whenever a new build lands.
Dev builds also let the Zoho page (and only it) read the stylesheet and set
the stored setting through the dev worker, for automated checks. `--inert`
is a dev build that injects nothing: the "without MotionDesk" baseline for
performance comparisons. None of this is ever part of a `--zip` build. The
extension shows as "MotionDesk (dev)" / "(dev, inert)".

## Load it in Chrome

1. `chrome://extensions` → turn on **Developer mode**.
2. **Load unpacked** → choose `dist/`.
3. Open Zoho Desk, click the MotionDesk toolbar icon, pick a theme.

## How it works

Zoho Desk takes its colours from ~7,000 CSS custom properties (`--zdt_*`,
`--dot_*`, `--zd-*`) that it declares inside `@layer dot-variables.*`. The
build reads a snapshot of Zoho's own stylesheets (`zoho/css/`), resolves every
colour variable, works out its role from its name and colour (background, text,
border, accent, hover, selected ...) and points it at a Motion token
(`--md-bg`, `--md-text` ...). Our stylesheet is not in a layer, so it wins over
Zoho's layered declarations with zero specificity: no `!important`.

How the mapping decides, in order:

1. **Role-named variables** (`--zdt_list_hover_bg`, `--zd-text-primary`):
   role from the name (bg / text / border, hover / selected / popup ...) and
   the colour's lightness and hue (Zoho blue → accent, red → danger ...).
   Variables that exist only in Zoho's dark mode are read with dark rules.
2. **Palette variables** (`--zd_smoke64`, `--dot_white`): no role in the name,
   so the build checks how every Zoho rule uses them. Used only as a
   background → background role, and so on. Used both ways → left alone, and
   each rule that paints straight from it gets its own override instead.
3. **Per-variant component variables** (`--button_bg_color` differs per button
   type): left to Zoho; their targets are themed.
4. **Hard-coded colours**: Zoho's rich-text editor ships its CSS inside a
   script (`ZohoDeskEditor.js`); the build extracts it and re-themes every
   colour rule, falling back to Zoho's exact colour when MotionDesk is off.

Email bodies: dark themes show them inverted (as Zoho's own dark mode does)
with text/link colours pre-computed so they land exactly on the theme; light
themes show them as sent; "view in light background" is respected.

- `motiondesk.css` = Zoho variable mapping + `src/css/*.css` + one
  `[data-motion-theme="id"]{--md-*}` block per theme (~0.9 KB each).
  Switching theme only changes one attribute; nothing is loaded.
- `content.js` runs at `document_start` in every frame and sets
  `data-motion-theme`, `data-motion-anim` and `data-motion-compact` on `<html>`
  from a localStorage cache first (no flash of Zoho's colours), then from
  `chrome.storage.local`, and follows `storage.onChanged` live.
- Shades (hover, pressed, elevated, soft accent, shadows) are computed in Rust
  (`build-tool/src/tokens.rs`), not in the browser.

## Files

| Path | What it is |
|---|---|
| `motiondesk.toml` | Name, version, default theme, **Zoho hosts** (trim to your data centres) |
| `motiondesk.local.toml` | *Optional, git-ignored.* Extra hosts for your own portals, e.g. a custom domain whose agent app runs at `https://support.example.com/agent` → `"support.example.com"` |
| `selectors.toml` | The few element hooks the CSS needs, referenced as `@sel(section.name)` |
| `zoho-map.toml` | Manual corrections to the automatic variable mapping |
| `zoho/sources.txt` | Zoho stylesheet URLs the mapping is built from |
| `src/css/` | Hand-written CSS (motion, scrollbars, focus, scoped fixes) |
| `src/content.js`, `src/popup/`, `src/manifest.json` | Extension sources |
| `build-tool/` | `motiondesk-build` |

## Add a theme

Drop a Motion theme file into `%APPDATA%\Motion\themes\my-theme.toml`
(macOS: `~/Library/Application Support/Motion/themes/`) (same
format as `MotionShared/motion-theme/themes/*.toml`), rebuild, and reload the
extension. Built-in and user themes appear in the popup automatically. A theme
missing a token is skipped with a warning naming the field.

## After a Zoho Desk update

1. Something looks off → open DevTools on the element and check which
   `var(--...)` paints it.
2. **New/renamed Zoho variables** (most common): on the portal, run in the
   DevTools console

   ```js
   copy([...document.styleSheets].map(s => s.href).filter(h => h && h.includes('zohocdn.com')).join('\n'))
   ```

   visiting the ticket list, a ticket, contacts and reports first (Zoho loads
   CSS per module), paste the URLs into `zoho/sources.txt`, then
   `cargo run -p motiondesk-build -- --fetch-zoho`.
3. **A variable mapped to the wrong role**: pin it in `zoho-map.toml`
   (`"--zdt_some_var" = "text-muted"`).
   **An element Zoho paints with an inline `style=""`**: add a hook to
   `selectors.toml` and a one-line `!important` rule in
   `src/css/50-inline-fixes.css` (the only place `!important` is used, apart
   from the logo).
   **The editor changed**: update the `ZohoDeskEditor.js` URL (its version
   folder, e.g. `EV5.5.1`) in `zoho/sources.txt`.
4. **A structural hook moved**: fix the selector in `selectors.toml`. Unknown
   `@sel(...)` names fail the build, so typos can't ship.

Check which build a tab runs:
`getComputedStyle(document.documentElement).getPropertyValue('--md-build')`.

## Performance checklist

- [ ] Build report: `content.js` under 2048 B, stylesheet size noted.
- [ ] DevTools → Performance, reload the ticket list with the extension on and
      off (popup → "Zoho default" still loads the CSS, so for "off" use an
      `--inert` build or disable the extension): compare load, scripting,
      style recalc and long tasks. Take 6+ runs; Zoho loads are bimodal
      (cache/network), so compare medians.
- [ ] Scroll a long ticket list with the FPS meter on: steady frame rate.
- [ ] Switch themes from the popup: one style recalc, no layout, no long task.
- [ ] Console: no errors or warnings from `chrome-extension://`.

### Measured (test portal, Brave/Chromium, 1920×861 viewport, 2026-11-29)

| What | Without | With MotionDesk |
|---|---|---|
| Full page load, median of 6 (DCL / load / FCP / LCP, ms) | 459 / 558 / 694 / 1016 | 338 / 451 / 556 / 764 |
| Long-task time during load, median (ms) | 231 | 59 |

Both load columns are inside the run-to-run noise (each condition has a fast
~260 ms and a slow ~550 ms DCL cluster from Zoho's network/cache), so the
result is "no measurable difference", not "faster".

Isolated, on the live page (~1,000 elements):

| What | Cost |
|---|---|
| Parse the whole stylesheet (194 KB) | 1.6 ms |
| A full restyle (any root-level change) | 19.6 ms without, 19.5 ms with |
| A change to one of Zoho's own variables | 12.1 → 19.2 ms (our overrides re-resolve) |
| First application of a theme / a theme switch | ~28 ms / ~26 ms (one full restyle; inside the view transition, under the 50 ms long-task line) |
| Scrolling 300 rows: median frame | 5.9 ms both (display refresh) |
| Scrolling: frames over 33 ms (3 runs) | 64 without, 11 with (Zoho rasterising cloned rows; not caused by us) |
| Console messages from the extension | none |

## Motion

All motion lives in `src/css/60-motion.css` and only applies when **both** the
OS allows motion (`prefers-reduced-motion: no-preference`) **and** the popup's
Animations switch is on (`data-motion-anim="on"`). Off means the selectors
don't match at all: zero cost. Only `transform`, `opacity` and (for the theme
reveal) a mask are animated.

| Thing | Motion | Curve / time |
|---|---|---|
| Ticket rows | highlight pill fades + swells in, row lifts 2px, shadow fades in; selection cross-fades between rows | `--md-ease-pop` 280 ms / `--md-ease-out` 200 ms |
| Buttons | lift 1px on hover, press to 95% | `--md-ease-out` 200 / 140 ms |
| Dropdowns, menus, editor menus | fade + slide 12px + scale from 88%, growing out of the corner they're anchored to (`data-position`) | `--md-ease-pop` 280 ms |
| Tooltips | fade + 4px rise | `--md-ease-out` 200 ms |
| Side panels / backdrops / global search | slide 48px from the right / fade / drop 16px | pop 280 ms / out 200 ms |
| Theme switch | circular reveal from the toolbar corner, 90px feathered edge (View Transitions API); other styles in the popup, see below | `--md-ease-in-out` 720 ms |

`--md-ease-pop` is `cubic-bezier(0.33, 1.38, 0.65, 1.01)`, a least-squares fit
of Motion's `ease_out_back` (c1 = 1.20158): max error 0.0012, 5.3% overshoot
at t = 0.64. See `screenshots/ease-pop-fit.svg`.

Zoho removes menus from the page the instant they close, so closing can't be
animated without delaying Zoho's own code; MotionDesk doesn't do that.

## Popup

- Theme cards preview each theme in its own colours.
- **Accent**: the theme accents as swatches plus any colour. The popup derives
  hover / pressed / soft / focus-ring / readable text-on-accent (by WCAG
  contrast) / the pre-inverted email link colour, stores them with the
  setting, and the content script just applies them. Recomputed when the
  theme changes (light and dark themes derive differently).
- **Compact ticket list**: rows 70px → 52px (no content is clipped).
- **Animations** on/off; the OS reduced-motion setting always wins.

## Page transitions

`src/css/65-transitions.css`. Zoho mounts fresh containers when you switch
module or view or open a ticket; a keyframe plays on each as it arrives (no
script watches the page), with `animation-fill-mode: backwards` so nothing is
left behind afterwards.

| Popup → Transitions | List content (page load *and* every view switch) | Rows (classic + table view) | Opening a ticket |
|---|---|---|---|
| Slide (default) | rises 18px | wave, 32 ms apart | thread swipes in from the right, side panel follows |
| Fade | cross-fade | fade wave | cross-fade |
| Zoom | scales up from 96.5% | zoom wave | scales up |
| Circle | feathered iris from the nav corner | fade wave | feathered iris from the left edge |

The effect sits on the list's content area (Table View's table, or the classic
list inside its card), which Zoho rebuilds on every view switch as well as on
page load; the page frame around it only fades, so effects never stack.

Speed (Relaxed / Normal / Snappy) scales every duration through `--md-speed`.
The Circle iris animates `mask-size` of a soft radial gradient (gradients
themselves don't interpolate in Chrome); every mask property lives inside the
keyframes, so no mask remains once it finishes.

## Themes

39 themes: the 9 Motion built-ins, plus MotionDesk's own 30 in `themes/`
(same TOML format, parsed by `motion-theme`): Twilight, Volcano, Deep Sea,
Matcha, Neon, Espresso, Plum, Glacier, Copper, Lagoon, Carbon, Cherry,
Obsidian, Nebula, Sapphire, Ruby, Slate, Firefly (dark) and Paper, Citrus,
Mint, Lavender, Peach, Sky, Sand, Chalk, Linen, Rose, Seafoam, Porcelain
(light).
A file in `%APPDATA%\Motion\themes` with the same name overrides one.

## More popup options

- **Theme**: All / Dark / Light filter, **Surprise me** (random from the
  filter), **Theme of the day** (rotates daily through any / dark / light
  themes; the content script picks today's from the stored list).
- **Make your own**: choose a background and an accent; the popup derives a
  full Motion palette and every token with the same formulas as
  `tokens.rs` (checked: 1,160 tokens across all themes, 0 mismatches). It
  appears as "Yours ★" in the grid.
- **Font**: Zoho / Segoe / Bahnschrift / Sitka / Mono, applied to all of
  Zoho's text (`src/css/75-fonts.css`).

## Even more options (popup)

- **Transitions**: Slide, Fade, Zoom, Circle, **Wipe** (soft swipe from the
  left), **Wave** (a soft ocean-wave edge washes down from the top, drifting
  sideways), **Split** (opens from the centre), **Tilt** (3D tilt into place),
  **Spring** (bouncy pop-in), **Flip** (3D card flip from the side), **Drop**
  (falls into place with a bounce), **Swoop** (sweeps in from the right with a
  slight turn), **Unfold** (unfolds downwards, rows fold out one by one),
  **Glide** (slow diagonal drift) and **Random** (a different one each page
  load).
  Each style only sets which keyframes/curves the shared rules use
  (`--md-kf-*`, `--md-ease-*`), so adding one is a few lines in
  `src/css/65-transitions.css`.
- **Row hover**: Pill (default), Lift, Glow, Nudge, Outline, Line, Shine,
  **Gradient** (accent light from the left), **Neon** (glowing accent tube),
  **Spotlight** (a pool of accent light) and Plain (Zoho's own). In Table View
  every style also tints the hovered row's cells (`--md-hx`). The looks
  (tints, rings, bars, glows) show even with Animations off or macOS / Windows
  "Reduce motion" on; only the movement needs motion (`src/css/85-hover.css`).
- **Hover polish** (on by default): navigation items slide, module and ticket
  tabs rise, top bar icons pop, ticket cards lift, toolbar buttons press in,
  the + button glows, a row's quick-action icons pop, dropdown items slide
  in, status badges and avatars get an accent ring, ticket subjects turn the
  accent colour.
- **Theme change**: Circle (default, from the top right), Centre (circle from
  the middle), Fade, Wipe (left to right), Blinds (horizontal slats), Zoom
  (the new theme settles in from slightly larger) or Off (instant).
- **Density**: Roomy / Cozy (58px rows) / Compact (46px).
- **Corners**: Sharp / Zoho / Round / Pill for menus, buttons, cards, badges.

Atmosphere:

- **Ambient glow** strength: Off / Soft / Vivid / Intense. **Glow shape**:
  Corners, Aurora (bands across the top), Spotlight (top centre), Mesh (every
  corner), Horizon (rising from the bottom), Halo (round the edges), Split
  (left and right). **Glow colours**: Accent, Duo (accent + a neighbouring
  hue), Triad (three hues), Warm, Cool. All static backgrounds, painted once.
  The list toolbar and Table View's column headers turn translucent so the
  glow runs under them instead of stopping at their edge.
- **Texture**: None / Grain / Dots / Grid / Lines, layered over the glow.
- **Glass menus**: Off / Frost / Clear / Tint / Neon / Aurora. Dropdowns,
  menus, popovers, tooltips and side drawers turn to glass. Over Zoho's flat
  backgrounds a blur alone is invisible, so every style also has a sheen, a
  bright hairline edge and a top highlight.

Details:

- **Status badges**: Outline (Zoho) / Soft / Solid / Pill / Dot, each in the
  status's own colour. **Avatars**: Circle / Squircle / Square.
- **Row lines**: Lines / Zebra / None. **Scrollbars**: Zoho / Thin / Hidden.
- **Top bar accent**: Off / Line / Gradient / Glow.
- Selected text is tinted with the accent.
- Colour-coded picklist tags (Sub Category ...) keep your chosen colours but
  pick black or white text from each tag's own colour, so dark tags stay
  readable; Zoho's grey tags get a visible grey. Selected dropdown items use
  the accent's text colour.

Settings: **Randomise look** (keeps your theme), **Copy settings** / **Paste**
(move your setup to another computer as a line of text), **Reset**.
New look options live in `src/css/88-extras.css` and are stored as-is in the
popup (`PASS` in `popup.js`), so adding one needs no content-script change.

Read tickets (opened, nothing new) are greyed in every list view; new tickets
and tickets with a reply stay bright and bold. Zoho's own read-text variables
are pinned to `text-muted` in `zoho-map.toml` (Classic and Compact View name
their classes the other way round: there the read ticket has `unreadTxt`).

The popup stores the finished `data-motion-*` attributes (`attrs`), so the
content script applies whatever it's given; new options don't grow it.

## Known Zoho pitfalls

- Zoho's lists are virtualised: only ~20 rows exist in the DOM, and empty
  spacer divs hold the height of the rest. What keeps scrolling smooth:
  - `src/scroll.js` (a second, tiny content script, top frame only, run at
    document_idle) sets `data-motion-scrolled` on the element that scrolled
    (never `<html>`: a change there restyles the whole page) and clears it on
    a click or key press. Row entrance animations are skipped while it is set,
    so rows created by scrolling appear at once. It changes once per scroll
    session: an attribute flipped at every scroll start and end (tried, to
    switch hover off while scrolling) made scrolling about 2x slower.
  - Rows slide under a still pointer while scrolling, so the hover changes
    every frame. Hover effects must stay cheap: Table View's tint is one
    overlay (`::before`) fading in, not a background on every cell (repainting
    each row's cells cost ~20% of scroll speed).
  - The spacer divs (`table.spacer`) show faint skeleton rows (plain
    backgrounds, no mask), so a fast scroll shows a loading list instead of
    blank space while Zoho catches up.
- A `backdrop-filter` (or `isolation`, `filter` ...) on a container makes it a
  backdrop root and a stacking context: menus that open inside it (the list
  toolbar's Table View and saved-filter menus) can no longer blur the page
  behind them and end up under the table. Put blur on a `::before` layer of
  the element that needs it, never on a container that hosts menus.
- Never leave a `transform` (or `opacity` < 1, `filter` ...) on a Zoho
  container after an animation: it becomes a stacking context and traps the
  z-index of everything inside. Every animation uses fill-mode `backwards`,
  and the full-screen global search container is never animated (only its
  search bar), or its results paint under the ticket list.
- The theme switch skips the View Transition in a hidden tab (it can't render
  there, times out, and the change would be lost).
