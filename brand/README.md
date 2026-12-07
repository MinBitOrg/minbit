# brand/ — the MinBit identity, in the repo

Agents cannot open the design system (a Claude artifact owned by the maintainer), so its source
files live here. This folder is the single source the site, and later the CLI banner, are checked
against.

| File | What | Copied from the design system |
|---|---|---|
| [`GUIDE.md`](GUIDE.md) | The brand guide: logo rules, voice, colour, type, space, imagery, motion | `project/README.md` |
| [`tokens.json`](tokens.json) | Colour, type, spacing and radius tokens (dark and light) | `project/tokens.json` |
| [`logo/`](logo/) | `i▪i` mark and lockup, on dark and on light, and the favicon | `project/assets/Logo/` |

Copied on 7 December 2026, byte for byte (sha256 of `tokens.json` starts `73ae1b33`).
Where `GUIDE.md` says `assets/Logo/`, read `brand/logo/`. It also lists more logo files than are here (stacked, wordmark, one-colour, avatar); only the
ones the site uses were copied. Ask the maintainer for the others.

Rules:

- Change the design system first, then copy the files here. Never edit these files by hand.
- Changes here are `needs-human:release`: they change how MinBit looks in public.
- `site/styles.css` mirrors `tokens.json`; `site/assets/logo/` mirrors `logo/`.
  `scripts/check-site.py` fails every PR where they drift (colour tokens and literals, logo bytes).
