<!-- Made from docs/flux.flux by Tavryne Code (tavrynecode --flux-to-md docs/flux.flux docs/flux.md). Edit docs/flux.flux, not this file. -->

# Flux documents

A `.flux` file is a text document: everything Markdown writes, plus blocks for what
Markdown hands to HTML or doesn't have at all. Tavryne Code opens it drawn, and turns it into
GitHub Markdown when it has to be read on GitHub (Tavryne Code's own `README.md` is made
from `README.flux` this way).

- [Why another format](#why-another-format)
- [How it stays light](#how-it-stays-light)
- [Text](#text)
- [Tables](#tables)
- [Images, GIFs and video](#images-gifs-and-video)
- [Flowcharts](#flowcharts)
- [Callouts, details and columns](#callouts-details-and-columns)
- [Languages](#languages)
- [The page's look](#the-pages-look)
- [On GitHub](#on-github)

## Why another format

Markdown is good at paragraphs and lists. Everything else (an image's width, a picture
for dark themes, a collapsible section, a callout, a flowchart, two images side by side)
means writing HTML inside it, and HTML is harder to read, to write and to keep in shape,
for people and for AI models alike. Flux gives each of those a one-line directive.

| | Markdown | Flux |
| --- | --- | --- |
| Text, headings, lists, code, links | yes | the same syntax |
| Tables | pipe tables | pipe tables, or `@table` with alignment and column widths |
| Image width, alignment, dark-theme version | HTML | `@image ... width= align= dark=` |
| Images side by side | HTML | `@gallery` |
| Video | a link | `@video` with a poster; Tavryne Code plays it in the system's player |
| Flowcharts | Mermaid on GitHub only | `@flow`, drawn by Tavryne Code; Mermaid on GitHub |
| Callouts | GitHub's `> [!NOTE]` | `@note`, `@tip`, `@warn`, `@danger` |
| Collapsible sections | HTML `<details>` | `@details` |
| Columns | no | `@columns` ... `@col` ... `@end` |
| Table of contents | by hand | `@toc` |
| Keys, badges, colored text | HTML or no | `{kbd Ctrl+S}`, `{badge New}`, `{color=#d0a070 text}` |
| One file, several languages | no | `@en`, `@id`, `@all` sections |
| Look of the page | the viewer's | `@style accent= width= size= font=` |

## How it stays light

- **One pass, nothing copied.** Each block keeps where its text is in the file (16 bytes a
  block); bold, links and keys are worked out only for the blocks being drawn.
- **Only what is on screen is drawn.** Every table row and list item is a block of its
  own, and the window holds the blocks in small groups (a heading starts one), laying out
  only the groups in view.
- **First screen at once.** A document over 256 KB shows its first 32 KB straight away;
  the rest is read on another thread and takes its place.
- **Large text kept packed.** Over 1 MB, the text is kept DEFLATE-packed in 64 KB frames,
  and drawing unpacks only the frames on screen (six stay unpacked).
- **No second copy.** The editor behind **Source** is filled the first time Source is
  shown, so a document over 2 MB opens without an editor holding its text too.

Measured with `cargo test --release --bin tavrynecode million_lines -- --ignored --nocapture`
on an AMD Ryzen 5 7535HS, for a document of 1,300,003 lines (31.8 MB: headings, lists, a
200,000-row table, paragraphs):

| Step | Time | Memory |
| --- | ---: | ---: |
| First part (31 KB, 1,264 blocks), drawn at once | 0.083 ms | |
| The whole document read | 49 ms (647 MB/s) | 900,001 blocks, 14.4 MB |
| ... and its text packed | 102 ms in all, off screen | 31.8 MB of text kept in 2.3 MB |
| Bold, links and keys for one screen (40 blocks) | 0.04 ms | |

Opened in Tavryne Code (release build, fresh profile, three runs each):

| Document | Window on screen | Task Manager, 9 s after launch | Memory reserved |
| --- | ---: | ---: | ---: |
| This page | 0.28 to 0.30 s | 5.0 MB | 47.6 MB |
| The 1,300,003-line document, with a `@toc` | 0.28 to 0.29 s | 16 MB | 81.5 MB |
| No document (for comparison) | 0.26 to 0.30 s | 6.3 to 6.9 MB | 51.3 to 51.9 MB |

> [!NOTE]
> **What this does not promise**
> The packed text above is a repetitive test document; ordinary text packs about three to
> four times. The source view is an ordinary editor, so opening Source on a very large
> document holds the whole text again. "Memory reserved" is what the process has claimed
> (Windows' private bytes); Task Manager shows the part of it in RAM.

## Text

Paragraphs, headings and lists are written as in Markdown.

Inline: **bold** `**bold**`, *italic* `*italic*`, `code` with backquotes, ~~struck~~
`~~struck~~`, **highlighted** `==highlighted==`, [a link](https://github.com/JashanSingla/tavrynecode)
`[a link](url)` (a bare `https://...` is a link too), a key <kbd>Ctrl+Shift+P</kbd>
`{kbd Ctrl+Shift+P}`, a badge `New` `{badge New}` and colored text
`{color=#5fd38d colored text}`. A backslash keeps a character as it is: `\*`.

Lines starting with `//` are comments: they never show.

## Tables

A pipe table works as on GitHub; the line under the header sets the alignment.

`@table` needs no pipes at the ends and takes options:

`align=` takes `l`, `c` or `r` per column, `widths=` relative widths, and
`header=none` makes the first row an ordinary one. A table can have any number of rows:
Tavryne Code draws only those on screen.

## Images, GIFs and video

- `width=` in pixels or as a share of the page (`60%`); `align=right` floats it right.
- `dark=` is shown instead when the theme is dark (on GitHub too, through `<picture>`).
- `link=` is what a click opens; `caption=` goes under it, and `caption-id=` is the
  Indonesian one where it differs.
- A GIF plays in Tavryne Code as it is. Images from the web aren't fetched: the document
  stays offline, and shows a link instead.
- `@video` shows the poster with a play button; a click plays the video in the system's
  player (Tavryne Code has no video decoder, which keeps it at 16 MB). On GitHub it is the
  poster linked to the video.

Two or more images side by side:

## Flowcharts

- Nodes: `id[Box]`, `id(Rounded)`, `id([Pill])`, `id{Decision}`, `id((Circle))`. A node
  is declared the first time it has a label; after that its id is enough.
- Edges: `a -> b`, with a label `a -yes-> b`, dashed `a ..> b`; they chain:
  `a -> b -> c`.
- `style id fill=#hex text=#hex border=#hex` colors one node.
- `@flow right` lays it out from left to right instead of top to bottom.
- Tavryne Code lays it out by itself in layers, and edges that go back up (loops) run along
  the side. On GitHub it becomes a Mermaid flowchart, which GitHub draws.

## Callouts, details and columns

> [!TIP]
> **Keep it short**
> `@note`, `@tip`, `@warn` and `@danger` each have their color and icon. The text after the
> directive is the title.

<details><summary>What happens on GitHub</summary>

`@details` becomes `<details><summary>`, and callouts become GitHub's alerts
(`> [!NOTE]`, `> [!TIP]`, `> [!WARNING]`, `> [!CAUTION]`).

</details>

**Columns** sit side by side on a wide window and one under the other on a narrow one.


On GitHub, which has no columns, they come one after the other.

## Languages

One file can hold the same text in several languages. Tavryne Code shows the sections for
its interface language (Settings > Language); `@all` goes back to text for everyone.

```flux
@en
Tavryne Code starts in 0.22 s.
@id
Tavryne Code terbuka dalam 0,22 detik.
@all
```

`changelog.flux`, the release notes Tavryne Code shows after an update, uses this with
`@release DATE` and `@title en: ...` / `@title id: ...`.

## The page's look

```flux
@style accent=#d0a070 width=880 size=15 font="Segoe UI"
```

`accent` colors links, list bullets and the title's underline; `width` is the text
column in pixels; `size` the text size; `font` the typeface. Anything not set follows
the Tavryne Code theme.

## On GitHub

GitHub only draws a few formats as documents (Markdown, reStructuredText, AsciiDoc, Org
and some older ones). A Flux README therefore comes with the `README.md` made from it:

```text
tavrynecode --flux-to-md README.flux README.md
tavrynecode --flux-to-md README.flux README.md --check
```

The second line changes nothing and fails when `README.md` is out of date; Tavryne Code's
tests run the same check, so the two can't drift apart. In Tavryne Code, **Save as Markdown**
above a Flux document does the same for the file you have open.

Add `--lang id` to write the Indonesian sections instead (Tavryne Code's own README ships as
`README.md` and `README.id.md`). English is the default, because that is what a first-time
reader on GitHub needs.

> [!WARNING]
> **The .flux name on GitHub**
> GitHub's language list (Linguist) already has a language called FLUX using `.flux`,
> so GitHub labels these files with it. This repository's `.gitattributes` marks `.flux`
> as Markdown instead. Linguist only adds a format once it is used widely (at least 2,000
> files in a year across many repositories), so Flux can't be listed there yet.
