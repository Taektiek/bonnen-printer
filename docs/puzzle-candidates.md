# Nikoli-like puzzle candidates for bonnen-printer

Analysis of ~50 additional puzzles that could be added to the `+ Puzzels` menu,
next to the existing Sudoku, Suguru and Nonogram. For every candidate:

- **Generator** — feasibility of an efficient seeded generator with (where relevant)
  a unique-solution check, following the existing pattern in `src/puzzles/`
  (SplitMix-style RNG, `OnceLock` cache, `count_solutions` backtracking).
- **Print** — how well the puzzle renders on the Star SP300 dot-matrix printer.
- **Fit** — overall score out of 10.

## Shared constraints and infrastructure

Everything below assumes the pipeline that already exists for the three current
puzzles:

- **Printer limits.** 35 columns at 7×9 half-dot (44 at 5×9 two-pulse), printable
  width ≈ 315 half-dots per line. Bit-images go out as `ESC K` (≤ 200 dots) or
  `ESC L` (≤ 400 half-dots) bands. In practice a grid bitmap up to ~300 px wide
  fits: the 9×9 Sudoku at 26 px/cell is ~254 px. Grids up to 10×10–12×12 are
  comfortable at 20–26 px/cell.
- **Rendering.** Rust `image` crate → black/white PNG → dither (Bayer/FS/Atkinson)
  → `ESC K`/`ESC L`. Digits are drawn with the built-in 5×7 dot-matrix glyphs
  (`font5x7::glyph_columns_msb_top`) at scale 1–2. Extra symbols (stars, arrows,
  dots) can be 5×7 custom glyphs via `ESC %` or small pixel art in the bitmap.
- **Generators.** Seeded RNG struct + per-puzzle cache + optional solution-counting
  solver. Sudoku and Suguru already prove unique-solution generation is cheap;
  Nonogram shows "generate pattern, skip uniqueness" is also acceptable.

**Scoring rubric.** Generator: Easy / Medium / Hard. Print: Excellent / Good /
Medium / Poor. Fit combines both plus thematic fit with the existing menu:
10 = trivial to add and pixel-perfect on the printer, 1 = not worth it.

## Summary table (sorted by fit)

| Fit | Puzzle | Category | Generator | Print |
|----:|--------|----------|-----------|-------|
| 9 | Kakuro | Number grid | Medium | Excellent |
| 9 | Hitori | Number grid | Easy | Excellent |
| 9 | Nurikabe | Shading | Medium | Excellent |
| 9 | Killer Sudoku | Sudoku family | Easy–Med | Excellent |
| 9 | Word search | Word/classic | Easy | Excellent |
| 9 | Bingo card | Word/classic | Easy | Excellent |
| 8 | Minesweeper | Number grid | Easy | Excellent |
| 8 | Hakyuu (Ripple Effect) | Number grid | Medium | Excellent |
| 8 | Skyscrapers | Number grid | Medium | Excellent |
| 8 | Kuromasu | Number grid | Medium | Excellent |
| 8 | LITS | Shading | Med–Hard | Excellent |
| 8 | Fillomino | Region division | Medium | Excellent |
| 8 | Shikaku | Region division | Medium | Excellent |
| 8 | Even/Odd Sudoku | Sudoku family | Easy | Excellent |
| 8 | Diagonal Sudoku | Sudoku family | Easy | Excellent |
| 8 | Anti-Knight Sudoku | Sudoku family | Easy | Excellent |
| 8 | Boggle | Word/classic | Easy | Excellent |
| 8 | Mastermind | Word/classic | Easy | Excellent |
| 7 | Kropki | Number grid | Medium | Good |
| 7 | Futoshiki | Number grid | Medium | Good |
| 7 | Heyawake | Shading | Med–Hard | Excellent |
| 7 | Tapa | Shading | Med–Hard | Excellent |
| 7 | Mochikoro | Shading | Medium | Excellent |
| 7 | Aqre | Shading | Medium | Excellent |
| 7 | Cave (Bag) | Shading | Medium | Good |
| 7 | Spiral Galaxies | Region division | Medium | Excellent |
| 7 | Slitherlink | Loop | Medium | Good |
| 7 | Country Road | Loop | Medium | Good |
| 7 | Jigsaw Sudoku | Sudoku family | Medium | Good |
| 7 | Windoku | Sudoku family | Easy | Good |
| 7 | Thermo Sudoku | Sudoku family | Easy | Good |
| 7 | Consecutive Sudoku | Sudoku family | Easy | Good |
| 7 | Numberlink | Connection | Medium | Good |
| 7 | Bridges (Hashiwokakero) | Connection | Medium | Good |
| 7 | Star Battle | Placement | Medium | Good |
| 7 | Tents | Placement | Medium | Good |
| 7 | Battleship | Placement | Medium | Good |
| 6 | Nanro | Number grid | Med–Hard | Good |
| 6 | Stostone | Shading | Medium | Excellent |
| 6 | Araf | Region division | Medium | Excellent |
| 6 | Five Cells | Region division | Medium | Excellent |
| 6 | Masyu | Loop | Hard–Med | Good |
| 6 | Yajilin | Loop | Hard–Med | Medium |
| 6 | Detour | Loop | Medium | Good |
| 6 | Arrow Sudoku | Sudoku family | Easy | Medium |
| 6 | Word Sudoku | Sudoku family | Medium | Good |
| 6 | Crossword | Word/classic | Hard | Good |
| 5 | Sashigane | Region division | Hard | Medium |
| 5 | Maxi Loop | Loop | Hard | Medium |
| 5 | Statue Park | Placement | Hard | Good |

---

## A. Number-in-grid puzzles

### A1. Kakuro — 9/10
Crossword-style sums: each white run must contain distinct digits summing to the
clue. **Generator:** medium — backtracking fill of a 10×10 grid with sum
constraints, clues derived from runs, uniqueness via a fast sum solver (same
`count_solutions` pattern as Sudoku). **Print:** excellent — bitmap grid with
small digits in cell corners via the 5×7 glyphs; ~250 px wide at 10×10.

### A2. Hitori — 9/10
Shade cells so no unshaded number repeats in any row/column. **Generator:** easy
— fill each row/column with 1..n, randomly duplicate values, verify uniqueness
with a small solver. Cheapest unique-solution generator on this list. **Print:**
excellent — plain number grid plus solid black cells.

### A3. Minesweeper — 8/10
Classic mine grid with adjacency counts. **Generator:** easy — random mine
placement at tuned density; optional unique-solvability check or skip it like
Nonogram does. **Print:** excellent — number grid, mine as asterisk custom glyph
via `ESC %`.

### A4. Hakyuu (Ripple Effect) — 8/10
Numbers indicate the size of their connected equal-number group; identical groups
may not touch. **Generator:** medium — place connected groups of equal size with
8-neighborhood separation; uniqueness via propagation solver. **Print:**
excellent — pure number grid, zero new rendering code.

### A5. Skyscrapers — 8/10
Perimeter clues give the number of visible "buildings" (cell values as heights)
from that side. **Generator:** medium — random Latin-style fill, derive perimeter
clues, uniqueness check. **Print:** excellent — clues print as ordinary text
around a bitmap grid of digits; ideal receipt look.

### A6. Kuromasu — 8/10
Shade cells so no 2×2 is fully shaded and all unshaded cells stay connected;
numbers cannot be shaded and count adjacent shaded cells. **Generator:** medium —
random shading with repair + connectivity check + solver. **Print:** excellent —
solid black cells plus digits.

### A7. Kropki — 7/10
Dots between adjacent cells: white dot = ratio 2, black dot = consecutive
numbers. **Generator:** medium — solved Latin grid + derive all valid dots, then
remove dots while keeping uniqueness. **Print:** good — dots are single pixels at
cell borders in the bitmap; legible if cell ≥ 18 px.

### A8. Futoshiki — 7/10
Latin square with `<`/`>` inequality signs between some cells. **Generator:**
medium — solved grid plus inequalities consistent with it, uniqueness check.
**Print:** good — inequality signs drawn as 3–5 px pixel chevrons inside the
bitmap; readable at 9×9, cramped at 10×10.

### A9. Nanro — 6/10
Numbered cells define runs: each number n means a connected run of n cells
containing it, and runs of the same size may not touch. **Generator:** medium-hard
— place runs then verify with a solver. **Print:** good — number grid, similar to
Hakyuu but with thicker run borders.

## B. Shading / island puzzles

### B1. Nurikabe — 9/10
Islands of white cells, each containing one number equal to its size; the black
sea must be connected and contain no 2×2. **Generator:** medium — scatter islands,
flood the sea, check the three rules + uniqueness with a solver. **Print:**
excellent — the most "receipt-native" puzzle there is.

### B2. LITS — 8/10
Shade tetrominoes, one per region, so no 2×2 shaded block forms. **Generator:**
medium-hard — random tetromino tiling → region assignment → solver for
uniqueness. **Print:** excellent — the simplest bitmap of all candidates, no
digits needed.

### B3. Heyawake — 7/10
Rooms with numbers count shaded cells in that room; shaded cells may not be
adjacent and unshaded cells must stay connected. **Generator:** medium-hard —
room partition + shading + solver. **Print:** excellent — room borders as
bitmap lines (same border-drawing code as Killer Sudoku), black cells solid.

### B4. Tapa — 7/10
Shade cells so no 2×2 is shaded, shaded cells stay connected, and each number
equals the lengths of the consecutive shaded groups around it. **Generator:**
medium-hard — shading + solver. **Print:** excellent — digits in cells, black
cells solid.

### B5. Mochikoro — 7/10
Shade cells so each region contains exactly one shaded cell and no 2×2 shaded
block forms. **Generator:** medium — region partition + one-shade placement +
checks. **Print:** excellent.

### B6. Aqre — 7/10
"Reverse Nurikabe": shade cells so every unshaded island contains exactly one
number equal to its size; shaded cells may not form 2×2 and unshaded islands may
not touch. **Generator:** medium — nearly identical machinery to Nurikabe.
**Print:** excellent.

### B7. Cave (Bag) — 7/10
Shade cells to form a single connected cave; numbers count visible unshaded
cells horizontally/vertically from that cell. **Generator:** medium — carve a
cave, derive counts, uniqueness check. **Print:** good — black cells plus digits;
the "cave" look needs slightly thicker borders to read well.

### B8. Stostone — 6/10
Shade cells so every shaded group contains exactly one number equal to the
group size. **Generator:** medium — group placement + solver. **Print:**
excellent — solid black groups with one digit each.

## C. Region-division puzzles

### C1. Fillomino — 8/10
Divide the grid into connected regions whose size equals the number inside.
**Generator:** medium — random flood partition into sized regions, uniqueness via
region solver. **Print:** excellent — region borders as bitmap lines, digits in
cells.

### C2. Shikaku — 8/10
Divide the grid into rectangles, each containing one number and with area equal
to it. **Generator:** medium — number placement + rectangle partition + solver.
**Print:** excellent — crisp rectangle borders on dot-matrix.

### C3. Spiral Galaxies (Tentai Show) — 7/10
Divide the grid into regions that are rotationally symmetric around the given
circle. **Generator:** medium — grow symmetric regions around dots, uniqueness
check. **Print:** excellent — dots plus region borders; very visual on a receipt.

### C4. Araf — 6/10
Divide into rectangles that each contain exactly two numbers, with area strictly
between them. **Generator:** medium — like Shikaku plus pair constraints. **Print:**
excellent — same rendering as Shikaku.

### C5. Five Cells — 6/10
Divide the grid into 5-cell regions (pentomino shapes), each containing one
number. **Generator:** medium — pentomino tiling + solver. **Print:** excellent.

### C6. Sashigane — 5/10
Draw right-angle line segments so the grid is divided into regions shaped like
the L-tetromino, each containing one number. **Generator:** hard — one of the
hardest Nikoli generators to make unique. **Print:** medium — dense line art at
dot resolution.

## D. Loop puzzles

### D1. Slitherlink — 7/10
Draw one closed loop along grid edges; numbers give the loop-edge count per
vertex. **Generator:** medium — random simple loop → derive vertex degrees;
uniqueness optional. **Print:** good — clues at intersections need a combined
number+grid bitmap; the solution loop is chunky 1-dot lines but readable.

### D2. Country Road — 7/10
Draw one loop through all white cells, never making a 2×2 of white, crossing
black cells. **Generator:** medium — loop generation with the 2×2 constraint.
**Print:** good — loop as bitmap lines over a black/white cell grid.

### D3. Masyu — 6/10
One loop through black/white pearls: white = straight with cells both sides in
the loop, black = turn with loop cells in the two adjacent corners. **Generator:**
hard-medium — loop generation plus pearl placement plus a loop solver for
uniqueness; the most expensive generator on this list. **Print:** good — pearls
are small rings/dots in the bitmap, very printable.

### D4. Yajilin — 6/10
Draw a loop, shade some cells, clue cells give the number of shaded cells in the
arrow direction. **Generator:** hard-medium — combined loop + shading solver.
**Print:** medium — arrow glyphs don't exist in the 5×7 font; tiny pixel arrows
or letter codes degrade legibility.

### D5. Detour (MichiShirube) — 6/10
Draw a single non-intersecting path through every cell; numbers indicate the
order in which the path visits them. **Generator:** medium — random Hamiltonian
path → assign ordered numbers to a subset. **Print:** good — numbered grid, path
as bitmap lines for the solution print.

### D6. Maxi Loop — 5/10
Draw the longest possible loop through all numbered cells in order. **Generator:**
hard — optimization-flavored, uniqueness not even well-defined; better as
"generate a valid long loop" like Nonogram. **Print:** medium — same loop
rendering as Slitherlink.

## E. Sudoku family (reuses the existing Sudoku generator)

All of these start from the existing `generate_sudoku` solved grid and add one
constraint layer, so generators are cheap; rendering reuses the 9×9 bitmap with
extra marks.

### E1. Killer Sudoku — 9/10
Cages with sums. **Generator:** easy-medium — existing Sudoku + random cage
partition with consistent sums. **Print:** excellent — extend the Sudoku renderer's
thick/thin border code to cage borders; sum as tiny digit in the cage corner.
Highest code reuse on the entire list.

### E2. Even/Odd Sudoku — 8/10
Shaded cells must contain even digits. **Generator:** easy — pick a solved grid,
mark even cells, verify uniqueness. **Print:** excellent — shading in the
bitmap.

### E3. Diagonal Sudoku — 8/10
Both main diagonals also contain 1–9. **Generator:** easy — rejection-sample
solved grids that satisfy the diagonal constraint. **Print:** excellent —
draw the two diagonals as bold lines in the bitmap.

### E4. Anti-Knight Sudoku — 8/10
No equal digits a knight's move apart. **Generator:** easy — rejection-sample
solved grids. **Print:** excellent — no extra art needed for the puzzle itself.

### E5. Jigsaw Sudoku — 7/10
Irregular regions instead of 3×3 boxes. **Generator:** medium — generate random
connected 9-cell regions (flood growth) + Latin solver. **Print:** good — region
borders as thick bitmap lines, like Killer cages.

### E6. Windoku — 7/10
Four extra 3×3 windows also contain 1–9. **Generator:** easy — rejection-sample.
**Print:** good — extra window borders in the bitmap.

### E7. Thermo Sudoku — 7/10
Thermometer shapes: digits strictly increase from bulb to tip. **Generator:**
easy — place a few random thermometers on a solved grid, verify uniqueness.
**Print:** good — thermometers as filled bulb + line in the bitmap.

### E8. Consecutive Sudoku — 7/10
White dots between cells mark consecutive digits. **Generator:** easy — derive
dots from a solved grid, drop dots while unique. **Print:** good — dots as single
pixels at cell borders (same as Kropki).

### E9. Arrow Sudoku — 6/10
Digits on an arrow sum to the circled digit. **Generator:** easy-medium — place
arrows on a solved grid. **Print:** medium — arrow lines in bitmap are chunky;
works at 9×9 with 26 px cells.

### E10. Word Sudoku — 6/10
Rows/columns contain letters spelling words instead of 1–9. **Generator:** medium
— needs a small word list and a word-Latin solver. **Print:** good — letters are
native glyphs.

## F. Connection puzzles

### F1. Numberlink — 7/10
Connect each pair of equal numbers with a path; paths fill the grid without
crossing. **Generator:** medium — random non-crossing path set between paired
endpoints. **Print:** good — endpoints as digits, paths as bitmap lines.

### F2. Bridges (Hashiwokakero) — 7/10
Connect islands with 1 or 2 bridges so each island's bridge count matches its
number and all islands are connected. **Generator:** medium — place islands,
solve bridge counts, uniqueness check. **Print:** good — islands as filled
circles with digit, bridges as double/single bitmap lines.

## G. Placement puzzles

### G1. Star Battle — 7/10
Place N stars per row, column and region; stars may not touch, even diagonally.
**Generator:** medium — random stars + region partition + solver. **Print:**
good — region borders as bitmap lines, star as asterisk custom glyph or bitmap.

### G2. Tents — 7/10
Each tree has exactly one orthogonally adjacent tent; tents may not touch.
**Generator:** medium — tree scatter + perfect matching + solver. **Print:** good
— tree and tent as tiny 5×5 bitmap icons; charming but small at 10×10.

### G3. Battleship — 7/10
Place the fleet in the grid; row/column counts match ship segments, ships may not
touch. **Generator:** medium — random fleet placement, derive counts, solver.
**Print:** good — water grid with ship cells filled; ship shapes read well.

### G4. Statue Park — 5/10
Place tetrominoes in the grid without touching, covering the shaded "statue"
cells. **Generator:** hard — exact-cover solver for generation + uniqueness.
**Print:** good — tetrominoes as filled bitmap cells.

## H. Word & classic (bonus, not Nikoli but ideal for a receipt printer)

### H1. Word search — 9/10
Hide words in a letter grid. **Generator:** easy — place words with random
overlap, fill rest with random letters. **Print:** excellent — pure text grid,
native 5×9 font, zero bitmap needed.

### H2. Bingo card — 9/10
Random 5×5 card from the standard bingo ranges. **Generator:** easy — seeded
sampling. **Print:** excellent — trivial text table; the most "kassabon" thing
possible.

### H3. Boggle — 8/10
Find words in a 4×4 letter grid. **Generator:** easy — random letters; optionally
seed with planted words. **Print:** excellent — text grid.

### H4. Mastermind — 8/10
Code-breaking rows: guess + feedback pegs. **Generator:** easy — random code.
**Print:** excellent — colored pegs as filled dots/blocks; prints beautifully.

### H5. Crossword — 6/10
Mini crossword with NL clues. **Generator:** hard — needs a Dutch word list and
a fill solver; the only candidate with a real external data dependency. **Print:**
good — black/white grid with clue numbers.

---

## Recommendations

- **Start here (9s):** Killer Sudoku (max reuse of Sudoku code), Hitori (cheapest
  unique generator), Kakuro, Nurikabe, plus the trivial word/classic prints
  (word search, bingo) as instant wins for the receipt use-case.
- **Next wave (8s):** Minesweeper, Hakyuu, Skyscrapers, Kuromasu, LITS, Fillomino,
  Shikaku, and the easy Sudoku variants (Even/Odd, Diagonal, Anti-Knight) — all
  reuse the bitmap-grid + 5×7-glyph pipeline almost unchanged.
- **Avoid or deprioritize:** Sashigane, Maxi Loop, Statue Park (hard generators),
  Yajilin (arrow glyphs), Crossword (external wordlist), and anything needing
  grids above ~12×12 (exceeds the ~315-dot printable width at readable cell sizes).

## Implementation status

Live status of the phased plan below (last updated: Phase 2 wrap-up).

| Item | Status | Notes |
|------|--------|-------|
| Phase 1 infra (registry, `PuzzleDef`, picker, Puzzels tab, one-click print) | done | `61da82f`..`1ab76de` |
| Phase 1 puzzles: Sudoku, Suguru, Nonogram, Hitori, Nurikabe, Shikaku, Word search | done | all in menu, 34 tests green |
| Live search in the puzzle picker | done | `afc41da`, filters on label/blurb/category per keystroke |
| Phase 2: Bingo | done | `857b311`, text-rendered 5×5 B-I-N-G-O card |
| Phase 2: Kakuro, Killer Sudoku, Star Battle | deferred | draft modules live in `wip/puzzles/` (`kakuro.rs`, `killer_sudoku.rs`, `star_battle.rs`) — outside `src/`, so they are **never compiled** and not wired into the registry. Their uniqueness-via-brute-force-solution-counting generators are too slow in debug builds and/or yield non-unique puzzles. Rework before wiring: move back into `src/puzzles/`, build from a known solution with a constraint-propagating solver, add a few givens where allowed (Killer Sudoku), and prove uniqueness in a test before committing. |
| Phase 3: LITS, Slitherlink, Bridges, Minesweeper | pending | Minesweeper is unique by construction (mines placed first, numbers derived) — best next candidate |
| Phase 4: Country Road, Fillomino, Tents, Sudoku variants | pending | |
| Phase 5: Hakyuu, Skyscrapers, Mastermind, uniform options, README | pending | |

## Suggested implementation order

Build the puzzles in five phases. Each phase deliberately mixes puzzle types, so
every phase ships something visibly different on the receipt and the menu never
feels like "more of the same". Phase 1 also builds the shared grid renderer that
all later bitmap puzzles reuse.

### Phase overview

| Phase | Theme | Puzzles | Types shipped | Exit criteria |
|-------|-------|---------|---------------|----------------|
| 1 | Foundation + first mix | Hitori, Nurikabe, Shikaku, Word search | number grid, shading, region, text | shared `GridRenderer` + `Rng`; 4 puzzles in menu; tests green |
| 2 | Grids & cages | Kakuro, Killer Sudoku, Star Battle, Bingo | number grid, sudoku, placement, text | corner digits + cage borders in renderer; tests green |
| 3 | Shading, loops & links | LITS, Slitherlink, Bridges, Minesweeper | shading, loop, connection, number grid | intersection digits + bridge strokes; tests green |
| 4 | More shapes | Country Road, Fillomino, Tents, Even/Odd + Diagonal + Anti-Knight Sudoku | loop, region, placement, sudoku variants | icon cells (tree/tent); tests green |
| 5 | Polish & wrap-up | Hakyuu, Skyscrapers, Mastermind + uniform options | number grid, classic, meta | all puzzles support hide-in-preview/fixed-seed; README + screenshots updated |

### Phase 1 — Foundation + first mix

| Puzzle | Type | Fit | Notes |
|--------|------|----:|-------|
| Shared infra | — | — | `puzzles/rng.rs` (seeded Rng), `puzzles/grid.rs` (`GridRenderer`: lines, fills, digits, `to_png`), `PuzzleOptions` in `model.rs`, `emit_bitmap_block` in `compiler.rs` |
| Hitori | number grid | 9 | cheapest unique-solution generator; digits + filled cells only |
| Nurikabe | shading | 9 | most receipt-native print; filled cells + digits |
| Shikaku | region | 8 | introduces thick border lines in the renderer |
| Word search | text | 9 | proves non-bitmap puzzles work; plain 5×9 text grid + word list |

**Done when:** `cargo test` passes (each puzzle: fixed-seed generate → validate → unique → compile → simulate → ink), and all four appear in `+ Puzzels ▾` and print in the Virtuele SP300 testmodus.

### Phase 2 — Grids & cages

| Puzzle | Type | Fit | Notes |
|--------|------|----:|-------|
| Kakuro | number grid | 9 | needs corner-sum digits → extend `GridRenderer` with `corner_digit` |
| Killer Sudoku | sudoku | 9 | reuses `generate_sudoku`; needs cage borders + tiny sum digits |
| Star Battle | placement | 7 | region borders + star glyph (bitmap or `ESC %`) |
| Bingo | text | 9 | trivial 5×5 text table; instant receipt win |

**Done when:** tests green, menu shows 8 puzzles total, each printable in testmodus.

### Phase 3 — Shading, loops & links

| Puzzle | Type | Fit | Notes |
|--------|------|----:|-------|
| LITS | shading | 8 | simplest bitmap (no digits), but generator needs a region solver |
| Slitherlink | loop | 7 | clues at grid intersections → intersection-digit rendering |
| Bridges | connection | 7 | island circles + single/double bridge strokes in bitmap |
| Minesweeper | number grid | 8 | mine as asterisk glyph via `ESC %` |

**Done when:** tests green, 12 puzzles in menu.

### Phase 4 — More shapes

| Puzzle | Type | Fit | Notes |
|--------|------|----:|-------|
| Country Road | loop | 7 | loop lines over black/white cells |
| Fillomino | region | 8 | region borders + digits, same renderer as Shikaku |
| Tents | placement | 7 | tree/tent as small bitmap icons in cells |
| Even/Odd + Diagonal + Anti-Knight Sudoku | sudoku variants | 8 | one module, all reuse `generate_sudoku` + rejection sampling |

**Done when:** tests green, 16 puzzles in menu.

### Phase 5 — Polish & wrap-up

| Item | Notes |
|------|-------|
| Hakyuu, Skyscrapers, Mastermind | last three quick wins (number grid ×2, classic ×1) → 19 puzzles total |
| Uniform options | hide-in-preview / print-solution / fixed-seed + regenerate-on-print for ALL puzzle blocks (currently Sudoku-only) |
| Tests | one generate→validate→unique→compile→simulate test per puzzle in `puzzles/mod.rs` |
| Docs | update README feature list, mark puzzles done here, refresh `docs/screenshots/` |

**Done when:** full `cargo test` suite green, README updated, every puzzle in the menu manually printed once in the virtual test printer.
