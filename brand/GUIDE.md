MinBit is an open-source, self-building AI agent workspace. Two products share this identity: **MinBit Workspace** (the agents and the Rust core) and **MinBit Portal** (the stack configurator). The tagline is **bit by bit**.

## Who MinBit is

MinBit is the workshop, not the model. It is where agents build software in small, visible steps and a person approves what ships. Four ideas carry the whole identity:

- **One bit at a time.** Progress is shown as a single small thing being placed, never as a finished monument. Show the step, the diff, the next item.
- **Two hands, one bit.** Every piece of work passes between an agent and a person, or between two agents. The logo is that handoff.
- **Glass box.** Name the model, the cost and who approved. Nothing is implied or hidden behind a friendly face.
- **Vendor-neutral.** MinBit runs on any model. It never borrows a model maker's colours, shapes or tone, and its mark is never a letter.

Personality: technical, minimal, trustworthy, a little playful in terminal idiom. A calm colleague who shows their work.

## Logo

The mark is `i▪i`: two figures with a lit bit between them. Each figure is a lower-case i — a body with one block arriving on top — and they are the two i's of m**i**nb**i**t. Read together, the three shapes sketch an m.

Files are in `assets/Logo/`.

| Use | File |
| --- | --- |
| Default, wherever the name must be read | `minbit-lockup-on-dark.svg`, `minbit-lockup-on-light.svg` |
| Tight or square spaces, already-named contexts | `minbit-mark-on-dark.svg`, `minbit-mark-on-light.svg` |
| Narrow columns, centred layouts, stickers | `minbit-stacked-on-dark.svg`, `minbit-stacked-on-light.svg` |
| Next to a product name set in type | `minbit-wordmark-on-dark.svg`, `minbit-wordmark-on-light.svg` |
| One-colour print, engraving, stamps | `minbit-mark-mono-on-dark.svg`, `minbit-mark-mono-on-light.svg` |
| Browser tabs and anything under 32px | `minbit-favicon.svg` |
| GitHub org, social and app avatars | `minbit-avatar.svg` |

Rules:

- Use `-on-dark` files on `bg`, `surface` and `surface-raised` in the dark theme and `-on-light` files in the light theme. The ink is baked into each SVG; never recolour a logo with CSS.
- The mark sits on a 10 × 9 grid: each figure is 2 wide, with a 2 × 2 head, a 1-unit gap and a 2 × 6 body; the bit is 2 × 2, centred between the figures and centred on the bodies. Never redraw it by eye.
- Only the bit takes `bit`. Figures take `ink`. In the wordmark only the dot of the second i takes `bit`. Never light a second element.
- Clear space is one square (2 grid units, the width of a figure) on every side of the mark, lockup or stacked logo.
- Minimum sizes: mark 20px wide, lockup 16px tall, stacked 48px tall. Below that use `minbit-favicon.svg`, drawn at one device pixel per unit for 16px and two for 32px.
- Scale the mark to whole multiples of 10px wide so every square lands on the pixel grid.
- Write **MinBit** in running text and **minbit** in the wordmark, in commands and in package names. Products are "MinBit Workspace" and "MinBit Portal": the wordmark followed by the product name in the `label` style. Never "Minbit", "MINBIT" or "Min Bit".
- Do not rotate, outline, round, stretch, add shadows or gradients, move the bit off centre in a static logo, add a third figure, or place the logo on photographs or on `bit`, `teal`, `amber` or `coral` fills.

### In a terminal

The banner is the mark on its own grid: two block characters per square, half-blocks for the gap and the bit. Print the bit in `bit` (`\x1b[38;2;63;224;138m`) and everything else in the terminal's default foreground.

```
██      ██
▄▄      ▄▄
██  ▄▄  ██   minbit
██  ▀▀  ██   bit by bit
▀▀      ▀▀
```

Inline, the mark is three characters: `i▪i`, or `i.i` where only ASCII is safe (logs, CI, non-UTF-8).

Print the banner once, on interactive start-up only. Never print it in piped output, `--json` mode or logs.

### In motion

The bit is the only thing that ever moves, and it moves in steps, never with easing.

- **Working:** the bit steps left, centre, right, centre between the figures — one square per step, 4 steps per second. In a terminal the same loop is the spinner: `i▪  i`, `i ▪ i`, `i  ▪i`, `i ▪ i`.
- **Done:** the bit returns to centre and stays. A static logo always shows the bit at centre.
- **Building in:** on first load the pieces appear in reading order — left body, left head, bit, right body, right head — 80ms apart.
- Honour `prefers-reduced-motion` and non-interactive terminals by showing the static mark.

## Voice

- Technical, plain and calm. Say what happened, then what to do: "Run paused. 2 items need your review."
- Lower-case for commands, flags, package names and the wordmark; sentence case for everything else. No title case, no exclamation marks.
- Address the reader as "you". The agents are "agents", never "bots", "AI employees" or anything with a personality.
- One small joke per surface at most, and only in terminal idiom: an `exit 0`, "bit by bit", a spinner that hands off. Never in errors.
- No emoji. Status is a word in brackets — `[ok]`, `[run]`, `[warn]`, `[fail]`, `[review]` — plus its colour.
- Be exact about trust: name the model, the cost and who approved. "Merged by agent after CI" and "Released by you" are different sentences.

## Colour

Dark is the primary theme; light is a full counterpart. Build every screen in dark first.

- Ground: `bg` for the page, `surface` for cards and code blocks, `surface-raised` for hover rows, inputs and popovers. Separate them with a 1px `border` hairline, not a shadow. The system has no shadows.
- Text: `ink` for copy and headings, `ink-muted` for secondary text and code comments.
- `bit` is the only brand colour. Spend it on one thing per view: the primary button (text in `on-bit`), a link, a success state, the bit in the logo. If two things on screen are `bit`, one of them is wrong.
- Signals: `teal` for info and running, `amber` for warnings and paused, `coral` for errors, destructive actions and anything flagged for human review. A signal colour always travels with its bracketed word; never tell states apart by colour alone.
- Controls are outlined in `border-strong`. The focus ring is 2px solid `bit` with a 2px offset on every surface.
- No gradients, glows, banding, transparency effects or tinted backgrounds. Colours are flat fields.

## Type

Two families, both open source and loaded from Google Fonts: **JetBrains Mono** (`--font-mono`) and **IBM Plex Sans** (`--font-sans`).

- Mono carries the identity: `display`, `heading-1`, `heading-2`, `heading-3`, `label` and `code`. Use it for every heading, label, button, number, ID, command and log line.
- Sans is for reading: `body-lg`, `body` and `small`. Use it for paragraphs, descriptions and help text, and nowhere else.
- Set `label` in upper case; set everything else as written. Never letterspace body text or track headings wider than the tokens.
- Numbers are always mono so columns align. Right-align numeric columns.
- Weights in use are 400, 500, 600 and 700. No italics; emphasise with `ink` against `ink-muted`, or with `code`.

## Space, corners and layout

- Everything sits on a 4px grid (`space-1`). Step through `space-2`, `space-3`, `space-4`, `space-6`, `space-8`, `space-12`, `space-16`; do not invent values between them.
- Corners are nearly square. `radius-md` is the default for buttons, cards and code blocks; `radius-sm` for badges, inputs and the favicon tile; `radius-lg` only for dialogs. The logo and block art take `radius-none`. Nothing is ever a pill or a circle.
- Prefer dense, left-aligned layouts with a visible structure: tables, key–value rows, logs. Centre nothing but empty states.
- Borders do the work shadows usually do. One 1px `border` between regions; `border-strong` only on things you can operate.

## Imagery and icons

- The system ships no icon set. Use the bracketed status words and plain text labels first; where a glyph is unavoidable, use box-drawing and block characters from the mono face (`█ ▄ ▀ ─ │ └ ▸ ✓ ✗`).
- Illustration is block art built from the logo's own parts: `ink` squares and 2 × 6 bars on the same grid, at most one `bit` square, `radius-none`. No photographs, no 3D, no robots, no faces.
