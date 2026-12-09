# Keymap

The layout everything else is built around: **IJKL navigation** (one row up
from vim's HJKL, arrow-shaped), with `h` — freed from moving left — entering
insert mode. It mirrors the author's long-standing Neovim remap and applies
everywhere navigation appears: motions, window focus, list selection.

```
        i               ↑
      j k l    =    ←   ↓   →        h → insert mode (vim's i)
```

Uppercase `I J K L` keep their vim meanings where they had one (`J` joins,
`K` hovers); vim's `H`/`L` screen jumps don't exist. In operator-pending and
visual contexts `h` is a **left motion** again (`dh` deletes left), because
the insert remap is a normal-mode affair. There are no `i`-prefixed text
objects for the same reason — the inner-object prefix is **`n`** (#12).

The tables live in `src/config/keymap.rs` as data. Leader is **Space**.

## Normal mode

### Motions (all take counts; all work as operator targets)

| Keys | Motion |
|---|---|
| `i` `k` `j` `l`, arrows | up, down, left, right |
| `0` `^` `$`, Home/End | line start, first non-blank, line end |
| `w` `W` `b` `B` `e` `E` | word / WORD forward, back, end |
| `gg` `G` | first line, last line (count: `:N`-style goto) |
| `{` `}` | paragraph back / forward |
| `f`/`F`/`t`/`T` + char, `;` `,` | find on line, repeat, repeat reversed |
| `%` | jump to the matching bracket — the grammar's `()[]{}`, and `<>` where they bracket (Rust generics, HTML tags); without a grammar every bracket character counts; also an operator target (`d%`) |

### Operators & edits

| Keys | Action |
|---|---|
| `d` `c` `y` + motion | delete / change / yank (`dd` `cc` `yy` linewise; `2d3w` = six words) |
| `D` `C` `Y` | to end of line (`Y` = `y$`, nvim-style) |
| `x` `X` | delete char right / left |
| `r`+char | replace char(s) |
| `s` `S` | substitute char / line |
| `~` | toggle case |
| `J` / `gJ` | join lines (with / without a space at the seam) |
| `Ctrl+A` / `Ctrl+X` | increment / decrement the number under (or after) the cursor — decimal, `0x`/`$` hex, `0b`/`%` binary; keeps width and case, counts multiply (`5 Ctrl+A`) |
| `>>` `<<`, `>`/`<` + motion | shift lines right / left by a shiftwidth (`3>>`, `>%`, `>G`) — by a tab in a Makefile; one undo step, dot-repeatable |
| `p` `P` | paste the **yank** register after / before (char, line, or block) |
| `Space p` / `Space P` | paste the **cut** register after / before — the last delete of any shape |
| `gcc` | toggle line comment on the current line (`3gcc` for three lines) |
| `u` / `Ctrl+R` | undo / redo (insert session = one unit) |
| `.` | repeat last change (`3.` replaces the count) |

`gcc`/`gc` toggle: they comment when any target line is bare, uncomment when
all are commented. The token follows the language (`//` for Rust/JS, `#`
for YAML/TOML/Python/Nix/Bash); in assembly it comes from the file's
`asm:` modeline leader (`; asm: …` → `;`, `# asm: …` → `#`), so an
undeclared dialect is left alone.

### Text objects

After an operator (`d` `c` `y`) or in visual mode, `a` (around) or `n`
(inner — vim's `i`, which the layout can't spare) selects an object.

| Object | With `a` / `n` |
|---|---|
| `w` `W` | word / WORD (`daw`, `dnw`) |
| `p` | paragraph (linewise) |
| `(` `)` `b`, `{` `}` `B`, `[` `]`, `<` `>` | bracket pair — inner or including the brackets |
| `"` `'` `` ` `` | quoted string on the line |
| `f` | **function** — via tree-sitter (`daf` deletes it, `caf` rewrites it, `vaf` selects it); `nf` is the body. Rust functions; SystemVerilog functions and tasks |
| `c` | **class / type** — impl, struct, enum, union, trait, mod (`dac`, `vnc`, …); SystemVerilog module, interface, program, package, class, checker — `nc` is everything between the header and the `end…` keyword |

`a` is around (includes the brackets/quotes, or a word's trailing space);
`n` is inner. Counts extend words and paragraphs (`d2nw`). A bare `a`/`n`
outside this context keeps its normal meaning (append / next match). `f`/`c`
are **syntax-aware** (tree-sitter): the cursor can be anywhere inside the
function or type. Rust and SystemVerilog.

### Mode changes

| Keys | Action |
|---|---|
| `h` `H` | insert before cursor / at first non-blank |
| `a` `A` | append after cursor / at line end |
| `o` `O` | open line below / above |
| `R` | Replace (overtype) mode — typed chars replace those under the cursor; `Backspace` restores what it covered |
| `v` `V` `Ctrl+V` | visual char / line / block |
| `:` | command line |

### Preview (markdown, Rust, CSV)

| Keys | Action |
|---|---|
| `gp` | toggle the window between source and its projection: markdown as the reader sees it, Rust as the compiler sees it, CSV as the spreadsheet shows it |
| in preview: `i`/`k`, `Ctrl+D/U/F/B`, `g`/`G` | navigate the projection |
| in a table preview: `j`/`l`, `0`/`$` | scroll by column — one column left/right, first/last column; the gutter stays, a dim `‹` marks hidden columns |
| in preview: `Enter` | jump to the source at the mapped line |
| in preview: `h` | jump to the source **and start editing** (insert mode) |
| in preview: `Esc` | back to source view |
| in preview: `:q` | close the panel (the command line works from a preview) |

A preview window **follows** the window editing the same buffer — scroll or
type in the source and the projection tracks you live, its reading line
highlighted where your cursor is, on the same screen row as the cursor.
`Ctrl+W Alt+v` is the side-by-side writing setup in one chord (split,
project, stay); `Ctrl+W v` then `gp` gets there by hand. GFM tables render as aligned grids (`:---:` alignment
honored).

The **Rust projection** — the compiler's-eye view — is the file with
everything rust-analyzer knows written into it, highlighted as Rust: every
inferred type (`let n: usize`, closure parameters and return types), elided
lifetimes spelled out (`fn f<'items>(items: &'items [Item])`), parameter
names at call sites, chaining types as trailing comments, the `ref`/`&`
binding modes match ergonomics hide, `} // fn total` on long blocks, and
each diagnostic's full message under its line. Line numbers are the
source's. Annotations belong to a revision: edit the source and they drop
out until rust-analyzer has seen the new text, then return. Without a
server (not a cargo project) the projection is the numbered source.

The **CSV projection** — the spreadsheet's view, for `.csv` and `.tsv` —
is the file as a grid: one row per record, columns at their natural width
(at most half the pane each; a clipped cell ends in `…`), a bold header
over a `─┼─` rule, numeric columns right-aligned, every row numbered with
its source line. The header stays pinned while the body scrolls, and the
status line counts columns (`col 3/18`). Quoted fields, `""` escapes,
delimiters and newlines inside quotes are understood — a multi-line cell
shows on one row with `⏎` and jumps to its first line; the delimiter is
sniffed from the header line among `,` `;` tab `|` (a `.tsv` is always
tab); a UTF-8 byte-order mark and CRLF line ends are tolerated.

### Search

| Keys | Action |
|---|---|
| `/` `?` | incremental search forward / backward (Rust regex, smartcase) |
| `n` / `N` | next / previous match (wraps, follows direction) |
| `*` | whole-word search for the word under the cursor |
| `Esc` | calm match highlighting (`:noh` too) |
| `:s/pat/rep/[g]` | substitute — file scope, or selection scope from visual mode |

### Files, buffers, jumps

| Keys | Action |
|---|---|
| `Ctrl+P` | fuzzy file picker |
| `Space b` | buffers picker: `:ls`-style rows (`%` current, `#` alternate, `[+]` modified), preview of each buffer's own text; type to filter, `Enter` switches, `Ctrl+V`/`Ctrl+X` open in a split, `Ctrl+D` closes the selected buffer |
| `Space s` | symbol picker — fuzzy-jump to a function / struct / … in the current file |
| `Space g` | live grep — regex-search every line in the project, jump to the match |
| `Ctrl+^` / `Ctrl+6` | alternate buffer |
| `Ctrl+O` / `Ctrl+I` (`Tab`) | previous / next **buffer**, at the position it was left — the jumplist walked buffer to buffer, never position to position (`''` does that) |
| `m{a-z}` | set a mark at the cursor (per buffer) |
| `` `{a-z} `` / `'{a-z}` | jump to a mark — exact position / first non-blank of its line |
| `` `` `` / `''` | jump back to where the last jump started (toggles) |
| `gf` | open the file named under the cursor (current dir, then root; tries `.rs`) |

### Machine lens

`K` is the single "tell me about this" key. Files whose language has a
server — Rust, SystemVerilog — ask it (below); everywhere else the editor
answers from compiled-in knowledge. Any key dismisses the float.

| Context | `K` shows |
|---|---|
| a numeric literal, any file | all bases, signedness, lo/hi bytes, byte order |
| a 65C02/6502 instruction | one-line description + flags, opcode byte, addressing mode, length, cycles + penalties |
| visual selection of asm lines | cycle sum — penalties as ranges, unknowns counted, never guessed |

Assembly knowledge activates only when the file declares its dialect in a
**modeline** within the first five lines — `; asm: 65c02 acme` — with
whatever comment leader your assembler accepts (`;`, `#`, `//`, …).
`65c02` and `6502` (NMOS) carry separate timing tables; where history
disagrees the float shows both, and 65C02-only instructions are called
out in a `6502` file.

### Language servers

One client per server, started when a file of its language is first shown,
side by side when a repo holds both: **rust-analyzer** for Rust (the
outermost `Cargo.toml` is the project root) and **slang-server** for
SystemVerilog (`.sv`, `.svh`, `.v`, `.vh`; the root is the nearest `.slang/`
or `.git`, else the working folder — the server crawls it for the design's
other files, so no file list is needed). Each must be on PATH; a missing one
is reported once. The statusline shows `ra:` / `slang:` while a server
indexes. A method a server never advertised is never asked of it — the
message line says so instead.

| Keys | Action |
|---|---|
| `K` | hover (type + docs); any key dismisses |
| `gd` | goto definition |
| `gK` | line-scope hover: the line with all types spliced in, plus the call signature |
| `Space c a` | code actions menu |
| `Space c r` | references to the symbol under the cursor, as a **location list**: `path:line: text` rows with the name accented, project-relative, fuzzy-filterable, previewed on the line; `Enter` jumps (records the jumplist), `Ctrl+V`/`Ctrl+X` open in a split |
| `Space d d` | every diagnostic any server has published, all files, errors first — the same location list with the severity (`E`/`W`/`I`) accented |
| `Space c n` | rename the symbol under the cursor: the prompt opens pre-filled with its name (`Ctrl+U` clears it), `Enter` applies the server's edit across every file — opening buffers as needed, one undo step per file — and reports the count; `:wa` then writes them all |
| `Space r m` | expand macro (into a split) — rust-analyzer's own method, asked of no other server |
| `Space d h` | toggle end-of-line diagnostic text |

### Windows (`Ctrl+W` or `Space w`, then…)

| Key | Action |
|---|---|
| `i` `k` `j` `l`, arrows | focus window in that direction |
| `Ctrl+W` | cycle to next window |
| `Alt+i/k/j/l`, `Alt+arrows` | resize, tmux-style (push the border). On macOS Kitty composes Option+letter into a character unless kitty.conf has `macos_option_as_alt left`; Alt+arrows work regardless (nothing to compose) |
| `s` / `x` | horizontal split |
| `v` | vertical split |
| `S` / `X`, `V` | the same splits, **staying** in the current window |
| `Alt+s` / `Alt+x`, `Alt+v` | split, **project** the new window (as `gp` would), and stay — the side-by-side setup in one chord |
| `n` | horizontal split with a new empty buffer |
| `q` | close window (last one quits) |
| `o` | only — close all others |
| `=` | equalize sizes |
| `r` | rotate windows in their container |
| `Space` | flip container layout (side-by-side ↔ stacked) |
| `z` | zoom toggle (statusline shows `[Z]`) |

### Scrolling & misc

| Keys | Action |
|---|---|
| `Ctrl+D` / `Ctrl+U` | half page down / up |
| `Ctrl+F` / `Ctrl+B`, PgDn/PgUp | page down / up |
| `zz` `zt` `zb` | cursor to center / top / bottom |
| `ZZ` / `ZQ` | save-and-quit / force-quit |
| `gv` | reselect last visual selection |
| `Esc` | clear pending input |

## Visual mode

Motions extend the selection; `h` is a left motion here.

| Keys | Action |
|---|---|
| `d` / `x` | delete selection |
| `c` / `s` | change selection (block: type once, Esc replicates to every line) |
| `y` | yank (with flash) |
| `gc` | toggle line comments on the selected lines |
| `>` / `<` | shift the selected lines right / left |
| `~` | toggle case |
| `p` | replace selection with register — **never clobbers the register** |
| `o` / `O` | swap ends / swap block corners |
| `v` `V` `Ctrl+V` | switch kind (same kind exits) |
| `$` (block) | extend the block to the end of every row, however long |
| `Esc`, `Ctrl+C` | back to normal |

## Insert mode

| Keys | Action |
|---|---|
| `Esc`, `Ctrl+C`, `Ctrl+[` | back to normal |
| `Ctrl+N` / `Ctrl+P` | completion: open at the cursor, then cycle next / previous (from the file's language server: Rust, SystemVerilog) |
| with the popup open: `Enter` / `Tab` | accept the selected candidate |
| with the popup open: `Ctrl+E` | dismiss (keep typing); `Esc` dismisses and leaves insert |
| `Enter` | new line, copying the current indent |
| `Tab` | spaces to the next 4-column stop — a hard tab in a Makefile, whose recipes demand one |
| `Backspace` / `Del` | delete back / forward (joins lines at edges) |
| `Ctrl+W` | delete word back |
| `Ctrl+T` / `Ctrl+D` | indent / dedent the current line |
| `Ctrl+U` | delete to indent |
| arrows, Home/End | movement without leaving insert |

## Registers & system clipboard

Yanks (`y`) and cuts (`d`/`c`/`x`/`s`) live in **separate registers** — a
charwise delete never overwrites what you copied (#10). `p` pastes the
yank, `Space p` pastes the cut. The exception is by shape (#105): a
**linewise** delete — `dd`, `3dd`, `dj`, `d}`, `V…d` — is a cut, not a
discard, so it lands in *both*; `dd` then `p` moves the line, as your
hands expect. `cc`/`S` (a change) stays cut-only. Every yank also mirrors
to the **system clipboard** (OSC 52); deletes never do. Terminal paste (Cmd+V, bracketed)
inserts literally in insert mode, puts charwise in normal mode, and
replaces the selection in visual mode — never interpreted as keystrokes.

## Command line

`:w` `:q` `:q!` `:wq` `:x` `:wa` — with splits open, quit commands close the window
first; the last window checks *all* buffers for unsaved changes. `:bd`/`:bd!`
close the buffer. `:{number}` jumps to a line. `:w {path}` writes the buffer
to a path and binds it there (how a bare-launch scratch buffer gets a home).

**External changes (#80).** The editor watches the current file (about once
a second). If something else — an agent, treefmt — changes it while the
buffer is *clean*, the buffer **reloads itself** (undoable with `u`) and says
so. If the buffer has unsaved edits, it's **flagged `[!]`** and warned
instead, and a plain `:w` **refuses** rather than overwrite. Then:
`:e` reloads from disk (refuses if you have unsaved edits), `:e!` reloads and
drops them, `:w!` (also `:wq!` `:x!`) overwrites the disk version. There is
no `:e {path}` — files open through the picker.

## Keyboard layouts

The tables above are written for QWERTY and read by **physical key**: on a Colemak keyboard the same fingers do the same things — the navigation cluster reads `u n e i` on the caps, `Space ;` is `Space p`, `Ctrl+;` is `Ctrl+p`, `Shift+o` opens the command line. Typing is the exception: insert and replace mode, the command line and the picker's query, and the character after `f` `F` `t` `T` `r` take characters as the keyboard sends them.

The OS does not know which layout a QMK keyboard is in, so you tell the editor:

| Keys | Action |
|---|---|
| `Space k c` | the keyboard is Colemak now |
| `Space k q` | the keyboard is QWERTY now |
| `Space k k` | toggle |

The chord itself is read as sent, so it works from whichever keyboard you have just switched to (`Space e c` is what a Colemak keyboard sends for those physical keys). The statusline shows the layout (`󰬘` QWERTY, `󰬊` Colemak); the default at launch is QWERTY (`OPTIONS.keyboard`).

**Inside tmux.** kitty sends `Ctrl+;` as a bare `;` unless a program has switched it to the kitty keyboard protocol, and tmux never does — the chord dies in the terminal, and the editor cannot tell it from `;`. Three lines put it back:

```
# kitty.conf — say the chord in the form tmux reads (kitty's own protocol already does, in the editor's own window)
map ctrl+semicolon send_text normal,application \e[59;5u
# tmux.conf — relay the chords legacy encoding cannot carry, in the one form the editor reads
set -s extended-keys on
set -s extended-keys-format csi-u
```

The editor asks tmux for them with xterm's modifyOtherKeys mode 1, which changes no other key; the kitty window of a tmux-less editor needs none of this. Reload kitty's config, `tmux source-file` yours, restart the editor.

## Overlays

- **File picker** — type to filter; `Ctrl+I`/`Ctrl+K` or arrows select; `Enter` opens, `Ctrl+V`/`Ctrl+X` open in vertical/horizontal split; `Ctrl+Enter` creates the typed path (parents included); `Ctrl+U` clears; `Esc` closes. The list is as wide as its longest path needs, up to half the picker, so paths read whole (#114); the directory part is dimmed so the eye lands on the name, and a path that still won't fit keeps its first segment and its name — `grammars/…/tree_sitter/alloc.h`. A **preview pane** shows the selected file's head, syntax-highlighted (scroll-free — open it for more; binary/empty files are noted): beside the list on a wide terminal, underneath it on a narrow one.
- **Buffers** (`Space b`) — the same picker over the open buffers: `:ls`-style rows, a preview of each buffer's own text (unsaved edits included), fuzzy filtering; `Enter` switches, `Ctrl+V`/`Ctrl+X` open in a split, `Ctrl+D` closes the selected buffer (refused with a message when it has unsaved changes; the list stays open either way).
- **Symbol picker** (`Space s`) — the current file's definitions from tree-sitter (functions, structs, enums, traits, impls, …); type to fuzzy-filter (typing a kind like `fn` narrows to those), `Enter` jumps and records the jumplist. Rust (items), SystemVerilog (modules, interfaces, programs, packages, classes, checkers, functions, tasks, typedefs, parameters) justfiles (recipes, variables, aliases, modules) and Makefiles (targets, variables); conservative by design.

- **Live grep** (`Space g`) — regex-search every line across the project, in-process (the `ignore` walker + unei's own smartcase regex — no `rg` subprocess). Starts empty; from two characters on, each keystroke re-searches. Rows read `path:line: text` with the match accented; the preview shows the hit in context with its line washed. `Enter` opens the file at the match (records the jumplist), `Ctrl+V`/`Ctrl+X` into a split. Capped at 500 matches for responsiveness.
- **Code actions** — `i`/`k` select, `Enter` applies, `Esc`/`q` dismiss.
- **Hover float** — any key dismisses (`Esc`/`q`/`K` do nothing else).
