# Twome

Twome (pronounced *tome*) is a file-first writing app built with Rust, GPUI, and Ely. Open any folder of Markdown files as a vault. Twome saves edits to files in that folder.

## Run

On Linux, the default build targets Wayland and uses a working graphics driver and the Wayland and xkbcommon development libraries. For X11, enable the `x11` Cargo feature and install the XCB and xkbcommon-x11 development libraries.

```sh
cargo run --locked
cargo run --locked -- "/path/to/writing folder"
```

The library remembers opened vaults. **Continue** opens the most recent vault and restores the last file and typing position, including the active chapter of a manuscript. Back and forward navigation also restore the cursor for each file. Twome centers the restored cursor line in the writing pane. **Remove from library** forgets a vault and its recent list while leaving the folder on disk. Open a vault to see its recent documents and create as many texts, manuscripts, outlines, and wikis as you need. Use the refresh button to pick up outside changes.

## Write and organize

- **Text.** Open a document and start typing. Twome autosaves as you write and reveals Markdown punctuation on the active line. One Enter begins a paragraph, two insert a centered scene break, and three move the rest of a standalone text into a sibling Markdown file.
- **Manuscript.** Create or attach chapter files and write in place in one continuous scroll. A single Enter starts a paragraph, two insert a `***` page break, and three open a chapter choice. Choose **Next chapter** (Left arrow) to open the next linked chapter or start its planned outline entry. Choose **New chapter** (Right arrow) to split at the caret and insert a sibling in the outline or manuscript list. Shift+Enter inserts a single newline. Backspace immediately after an Enter shortcut restores the previous caret and reverses the break. After creating a chapter this way, Backspace rejoins the split text and removes the generated chapter if it is still safe to undo. After jumping to an existing chapter with prose, Backspace returns to the previous caret. Press Backspace in an empty chapter to unlink it while keeping its Markdown draft.
- **Outline.** Edit titles and notes inline. An outline row's title also names its primary chapter in the manuscript. Enter saves a title and opens a new sibling, Alt+Enter starts a child, and Ctrl+Enter opens the note. In a note, Shift+Enter inserts a newline, and Enter saves. Click away to cancel an edit. Hover a row for actions including drag, attach, and remove. Removing a section also removes its subsections from the outline. Linked document files stay in the vault. Row numbers use Roman numerals at the top, ordinary numbers for children, and dotted numbers for deeper levels. A linked row’s word count opens its chapter. Use the pen icon to edit the underlying Markdown directly.
- **Wiki.** A wiki has a category tree, overview, and editable entries. Sidebar search supports abbreviations across category names, entry titles, aliases, and tags. New wikis live in `Wikis/<name>/`. Existing folders named `Wiki/` are recognized. Drag the divider to resize the category sidebar. A category can store a description and default facts for new entries. Entry facts are Markdown header lines such as `- **Age** : 17` and appear in the infobox, where you can edit a value, follow its wiki link, or remove the field. Aliases appear as editable chips in the entry header. Wiki prose is rendered as Markdown. Click a block to edit its source in place and use Esc to return to formatted text. Twome also indexes inline `#tags`. **Linked from**, **Mentions**, and **Links to** expand individually. Hover a reference and click its card to open the entry. Ctrl-click also opens it while writing. Use `[[Entry Name]]`, `[[Entry Name|display text]]`, or relative Markdown links for explicit links.
- **Split view.** Open another pane with **Split**, or Ctrl-click an internal link to open it beside the current document (Command-click on macOS). Drag the divider to adjust the pane widths. Each pane has its own back and forward history. Click the vault name to return to a single vault home panel.

**Ctrl+Z** and **Ctrl+Shift+Z** undo and redo text edits, Enter breaks, and chapter changes in the active pane. In a wiki article, you can undo prose edits after pressing Esc or moving to a different block. On macOS, use Command for undo and redo.

Open the **Command panel** with **Ctrl+Space** or the toolbar search button. Search for a file by title or path, or run actions such as **New text**, **Refresh vault from disk**, and **Settings**. Click the terminal icon or start the query with `>` to show only commands. Click a result or use **↑/↓** and **Enter**. Try `sttngs` for **Settings** or `nw txt` for **New text**.

Use **Ctrl+Enter**, **Ctrl-click**, or a file result’s **Open beside** button to open it in the other pane. On macOS, use Command for the modified actions. When a split is already active, a regular file open lets you choose **Left** or **Right** with the mouse or arrow keys.

Use **Ctrl+N** to create a text, **Ctrl+O** for a vault folder path, **Ctrl+S** to save, and **Ctrl+K** to insert a local link while editing. On macOS, use Command for those four shortcuts. Mouse-wheel steps ease through the writing pane, and trackpad gestures use their native pixel deltas. The creation panels can set a vault-relative folder and include starter Markdown for texts, chapters, outlines, and wiki entries. A new manuscript can link to an existing outline, and new wikis and categories can start with a description.

Open **Files** from the vault home or use **Browse files** in the Command panel. Browse real vault folders and switch between name and date-modified sorting. **New folder** accepts a vault-relative path such as `Books/Sangu`. Select files across folders and use **Move selected**, or use **Move file to folder** for the open document. Twome updates links that would break or change targets after the move. Convert compiled BYOK manuscripts to links before moving them.

Move the pointer to either edge of a manuscript pane to slide open its chapter panel at that height. Click a chapter to jump to it, or drag its grip to change the reading order. The panel also contains the chapter, outline, and Markdown controls. If a chapter link breaks, click its missing entry to choose a replacement. Each manuscript saves its own chapter order, even with no outline. Twome saves the effective chapter list the first time you open an existing linked manuscript.

```markdown
<!-- twome: manuscript -->
<!-- twome: chapter list -->

outline = [[./Sangu Outline.md]]

## Chapters

- [[./Drafts/The Crossing.md]]
- [[./Drafts/The Harbour.md]]
```

**Link outline** associates chapters with uniquely matching outline rows. Use **Assign outline row** in **Chapters** to set or change an association. **Apply outline order** reorders matched chapters in the current manuscript. **Import chapters from outline** adds files already linked from unused outline rows. **Duplicate manuscript with chapters** creates a sibling manuscript and a folder of independent chapter copies that share the same outline. Links between copied chapters point to the copies, and links to research and other documents retain their targets.

Double-click the title at the top of any open Markdown document to rename it in place. You can also double-click a chapter heading inside a manuscript. The title is saved inside the Markdown, and the filename remains a stable link target. Chapter renames also update linked outline rows and manuscript labels.

Outline rows are Markdown list items. A row may have a chapter link, indented notes, and child rows.

```markdown
- The crossing [[Chapter One]]
  Establish the route before the storm.
  - Return to the harbour [[Chapter Two]]
```

Twome can recognize a BYOK export when its compiled manuscript matches the numbered snapshots and the original chapters can be identified unambiguously. It opens the original files for editing and hides the snapshots from the vault list. **Convert to links** replaces the compiled Markdown with a Twome manuscript. Existing snapshot files stay on disk. Legacy wiki UUID links resolve by the exported link label when it identifies a wiki entry.

## Theme Twome

Twome starts with a dark theme. **Settings** changes the base theme, palette, font family, font size, line height, writing width, and default wiki sidebar width. The `writing_font` family also applies to the interface. Writing font size applies to document content across texts, manuscripts, outlines, and wikis. On Linux, it uses `$XDG_CONFIG_HOME/twome/config.toml` with `~/.config` as the default config home. The optional `theme.toml` next to [config.toml](config/config.toml) overrides matching keys. Palette, font, and layout changes reload while the app runs.

For Noctalia, install the [palette template](config/noctalia.toml.in) and register it in Noctalia's theme configuration.

```sh
config_home="${XDG_CONFIG_HOME:-$HOME/.config}"
install -Dm644 config/noctalia.toml.in "$config_home/noctalia/templates/twome.toml"
```

```toml
[theme.templates.user.twome]
input_path = "$XDG_CONFIG_HOME/noctalia/templates/twome.toml"
output_path = "$XDG_CONFIG_HOME/twome/theme.toml"
```

Run the automated checks with `cargo test --locked`.
