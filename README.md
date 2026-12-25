# Krate

**A fast, cross-platform desktop audio tag editor engineered in Rust.**

Krate combines native GPU-accelerated rendering (`eframe`/`egui`), parallel background I/O (`rayon`), SQLite metadata caching (`rusqlite`), and deep compatibility with Mp3tag workflows, scripting, `.mta` action groups, `.mte` export templates, and `.src` Web Sources. No Electron runtime, no JVM, no bloat.

---

## Highlights

- **30+ audio and container formats:** Lossy, lossless, DSD, and container formats with format-aware read/write/remove tag family matrices and custom field mappings.
- **Zero-lag library scaling:** Built-in SQLite cache (`LibraryDb`) deduplicates cover art blobs, validates mtime/size signatures, and indexes 50,000+ tracks with instant natural-sorted table views and dynamic boolean filtering.
- **Full Mp3tag-style scripting engine:** Format strings, nested conditionals `[...]`, `$loop(...)` exports, regex helpers, Levenshtein `$distance`, date formatting, pseudo-random tokens, and tag-size inspection (`%_tag_size_prepended%`, `%_tag_size_appended%`, `%_tag_size_padding%`).
- **Complete converter & batch suite:** Live-previewed converters (`Tag -> Filename`, `Filename -> Tag`, `Filename -> Filename`, `Text file -> Tag`, `Tag -> Tag`) plus 19 composable Quick Actions and persistent `.mta` Action Groups.
- **Multi-provider online Tag Sources:** MusicBrainz + Cover Art Archive, Discogs (4 search modes + personal token support), Apple Music & iTunes Store (with country storefronts), Bandcamp, Deezer, AcoustID (`fpcalc`), GnuDB/Freedb, JSON Web Sources, and community `.src` scripts.
- **Cover art pipeline:** Multi-cover management (`Manage Embedded Covers`), integrated cover art panel inside Extended Tags (`Alt+T`), full-resolution lightbox preview, clipboard paste/copy, batch resize/re-encode with KB size budgets, and duplicate detection on export.
- **Built-in audio playback & localization:** Optional `rodio`-backed preview player (`internal-player` feature) and JSON-driven localization (English and Hungarian).

---

## Supported Formats & Tag Standards

| Category | Extensions | Tag Backends |
|---|---|---|
| **MPEG / Lossy** | `.mp3`, `.mp2`, `.mp1`, `.aac`, `.ogg`, `.oga`, `.opus`, `.spx` | ID3v2.3 / ID3v2.4 (UTF-8 / UTF-16 / ISO-8859-1), ID3v1 (192 genres + 30-char truncation warnings), APEv2, Vorbis Comments |
| **Lossless** | `.flac`, `.wav`, `.aiff`, `.aif`, `.aifc`, `.wv`, `.mpc`, `.ape` | Vorbis Comments, FLAC Pictures + 4 KB padding optimizer, RIFF INFO + ID3v2, AIFF text chunks + ID3v2, APEv2 |
| **APE Envelope Containers** | `.tak`, `.tta`, `.ofr`, `.ofs` | Dedicated APEv2 / ID3v1 / ID3v2 envelope reader and writer |
| **MP4 / Matroska / ASF** | `.m4a`, `.m4b`, `.m4p`, `.m4v`, `.mp4`, `.mka`, `.mkv`, `.webm`, `.wma`, `.asf` | MP4 iTunes atoms (`----` custom atoms), native Matroska/WebM EBML tags & chapter subsongs, native ASF/WMA attributes |
| **DSD** | `.dsf`, `.dff` | ID3v2 over DSDIFF / DSF |

### Low-Level Tag Capabilities

- Read, write, and strip per-family matrices (ID3v1, ID3v2, APEv2, Vorbis, MP4, ASF, Matroska, RIFF) with custom `FieldMappingRule` routing.
- Multi-language `COMM` and `USLT` frames, `WXXX` user URLs, `POPM` ratings, `SYLT` synced lyrics, and inspection/cleanup of raw frames (`UFID`, `PRIV`, `GEOB`).
- Optional modification timestamp preservation (`preserve_mtime`) and automatic ID3v2 language defaults.

---

## Workflow & Features

### 1. Converters (`Alt+1` - `Alt+5`)
- **Tag -> Filename (`Alt+1`):** Format-string file renaming and folder restructuring, zero-padding toggle, customizable illegal character replacement table (e.g. `:` -> ` -`), empty directory pruning, and companion file migration (`.jpg`, `.cue`, `.log`, `.m3u`).
- **Filename -> Tag (`Alt+2`):** Regex-compiled extraction across file stems and parent folder segments with `%dummy%` ignore tokens and custom field targets.
- **Filename -> Filename (`Alt+3`):** Positional `%1..%9` and named tag capture across paths and filenames, with custom character rules and companion file moves.
- **Text file -> Tag (`Alt+4`):** Line-by-line or filename-keyed import from `.txt` / `.csv` / `.tsv` / `.log` with automatic UTF-8 BOM, UTF-16LE/BE BOM, and Windows-1252 decoding.
- **Tag -> Tag (`Alt+5`):** Format value into any standard field, extended uppercase tag, `_FILENAME`, or `_DIRECTORY` with live 3-column diff preview.

### 2. Quick Actions (`Alt+Shift+6`) & Action Groups (`Alt+6`)
- **19 Quick Action types:** Adjust cover (dimension + format + KB budget + type filter), Case conversion (`Title Case` with custom delimiters and `$caps2` uppercase preservation, `UPPER`, `lowercase`, `Sentence case` with first-letter toggle), Convert codepage (25+ encodings, `system-ansi`, Asian codepages, and double-encoded UTF-8 recovery), Export (`.mte` presets + per-directory mode), Export cover to file (`Rename` / `Overwrite` / `Skip` + duplicate skipping), Format value, Generate playlists (`M3U8`/`M3U`/`PLS`, title template, natural sort), Guess values, Import cover from file (wildcard glob support + delete existing option), Import text file, Merge duplicate fields (with deduplication), Remove duplicate fields, Remove fields / Remove fields except (with `PICTURE` awareness), Replace, Replace with regular expression (`whole words`), Set cover properties (type, template description, source filter), Split field by separator, and Trim whitespace.
- **Action Groups:** Chain steps into reusable workflows, toggle individual steps, duplicate steps or groups, preview net field changes before execution, organize groups into submenus with `#` separators, and auto-sync `.mta` INI files in the config directory.

### 3. Extended Tags (`Alt+T`) & Auto-Numbering Wizard (`Ctrl+K`)
- **Extended Tags (`Alt+T`):** Two-pane inspector with `<keep>` preservation across multi-track selections, multiline field editor popup (with field rename), multi-value (`\\`) duplication, `<< Prev` / `>> Next` navigation without closing, and an integrated Cover Art panel (`Add`, `Replace`, `Paste`, `Remove`, `Export`, type/description editing).
- **Auto-Numbering Wizard (`Ctrl+K`):** Track and disc counters with folder/disc/field reset rules, total counts, auto-padding scaled to group size (e.g. `001` for 100+ tracks), and persistent defaults.

### 4. Online Tag Sources (`Ctrl+I`)
- **MusicBrainz:** Release/barcode/MBID lookup + Cover Art Archive (`250px` / `500px` / `1200px` / `Original`, multi-type).
- **Discogs:** Dedicated search modes for `Artist + Album`, `Artist + Title`, `Artist + Year`, and direct `Release ID`, plus Discogs role credits (`PRODUCER`, `REMIXER`, `MIXER`, `ENGINEER`).
- **Apple Music & iTunes Store:** Selectable country storefronts (`US`, `GB`, `DE`, `HU`, `JP`, and custom ISO-2 codes), high-res artwork up to `3000px`, and iTunes ID/advisory extraction.
- **Bandcamp & Deezer:** Bandcamp search (`YYYY` vs `YYYY-MM-DD`, `_0` original vs `_10` cover art, album + track results) and Deezer album/track/ISRC/UPC + `1000px` cover art.
- **Web Sources Engine:** Drop custom `.json` definitions or Mp3tag `.src` scripts (supporting `[Include]`, `[SearchBy]`, `[Settings]` UI controls, JSON/HTML parsing, and `Debug` / `DebugWriteInput`) into your `websources` folder.
- **Interactive Matching:** Duration-based and Levenshtein title-based track auto-alignment, manual gap insertion, server row reordering, hover diffs, and Cover-only lookup mode.

---

## Keyboard Shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+S` / `Ctrl+Shift+S` | Save modified tags / Force rewrite selected tracks |
| `Ctrl+O` / `Ctrl+N` | Open folder / Change directory |
| `Ctrl+Q` | Toggle Tag Panel |
| `Ctrl+F` / `F3` | Focus / Toggle Filter Bar |
| `Ctrl+Z` / `Ctrl+Y` | Undo / Redo (with tag + cover snapshots) |
| `Ctrl+Shift+C` / `X` / `V` | Copy / Cut / Paste tags and covers |
| `Alt+1` .. `Alt+5` | Tag-Filename, Filename-Tag, Filename-Filename, Text-Tag, Tag-Tag |
| `Alt+6` / `Alt+Shift+6` | Action Groups / Quick Action |
| `Alt+T` | Extended Tags view |
| `Ctrl+K` | Auto-Numbering Wizard |
| `Ctrl+E` / `Ctrl+Shift+P` | Metadata Export / Generate Playlists |
| `Ctrl+I` | Repeat last Online Tag Source |
| `Ctrl+Shift+O` | Options & full `.zip` config backup/restore |
| `Ctrl+1` .. `Ctrl+0` | Launch configured external tools |
| `Alt+Up` / `Alt+Down` / `Alt+PgDn` | Reorder tracks manually |

---

## CLI Switches & Single-Instance Mode

Krate supports portable mode, single-instance forwarding over local TCP IPC (`instance.port`), and Mp3tag-compatible CLI arguments:

```text
krate [OPTIONS] [PATHS...]
```

- `--portable` : Store settings, actions, export templates, web sources, and SQLite DB alongside the executable.
- `/add` or `--append` : Forward files or folders to the already-running instance and append them to the current list.
- `/fp:<dir>` or `--folder <dir>` : Load tracks from directory.
- `/fn:<file>` or `--file <file>` : Load specific audio file.

---

## Building from Source

### Prerequisites
- Rust toolchain (`edition = "2024"`, Rust 1.85+)
- C compiler/linker for bundled SQLite (`rusqlite`) and native TLS (`ureq`)

### Build & Run

```bash
# Run with default features (includes internal audio player via rodio)
cargo run --release --locked

# Build without internal audio player
cargo build --release --locked --no-default-features

# Run full test suite and linter
cargo test --locked
cargo clippy --all-targets
```

### Windows Installer

An Inno Setup script is included at `packaging/windows/krate.iss` for building `krate-setup-0.1.0-x64.exe` with Explorer context-menu integration (`Open in Krate`).

---

## Architecture Overview

```text
src/
  main.rs                 Entry point, CLI switches, single-instance TCP IPC
  core/
    model.rs              Track, TagData, CoverArt, UndoHistory, multi-value fields
    io.rs                 lofty backends, FLAC padding optimizer, ID3/RIFF/MP4/DSD
    ape_ext.rs            APEv2/ID3 envelope parser/writer for TAK, TTA, OptimFROG
    asf.rs / matroska.rs  Native ASF/WMA and Matroska/WebM EBML tag + chapter I/O
    pattern.rs            Format string evaluator, scripting engine, filename parsers
    actions.rs            19 batch actions, .mta INI codec, codepages, track numbering
    filter.rs             Dynamic boolean filter compiler and multi-column natural sort
    export.rs             $loop(...) template renderer, M3U/M3U8/PLS, CUE parser/writer
    library_db.rs         SQLite metadata & deduplicated cover cache
    musicbrainz.rs        MusicBrainz, Cover Art Archive, title/duration alignment
    discogs.rs            Discogs API client (4 search modes + credits)
    websources.rs         iTunes Store / Apple Music countries + JSON Web Sources
    deezer.rs             Deezer album/track search & release parser
    bandcamp.rs           Bandcamp HTML/Tralbum search & release parser
    src_script.rs         Mp3tag .src script interpreter ([Include], [Settings], Debug)
    acoustid.rs           AcoustID fingerprint (fpcalc) & GnuDB/Freedb TOC client
    settings.rs           AppSettings, TagConfig, FieldMappingRule, CLI arg parser
    zip_io.rs             Pure-Rust Stored ZIP archive codec for full config backup
    player.rs             Optional rodio audio preview playback
    i18n.rs               Compile-time checked localization keys (locales/en.json, hu.json)
  worker/
    mod.rs                Background thread worker (rayon scan/save/rename, HTTP, covers)
  ui/
    mod.rs                Main KrateApp state, shortcuts, drag-and-drop, layout
    toolbar.rs            Menu bar and icon toolbar
    table.rs              Dynamic sortable track table & context menu
    editor.rs             Tag Panel, live cover preview, lightbox & context menu
    dialogs/              Modular dialogs (patterns, batch, extended, numbering, covers, etc.)
```

---

## License

Licensed under the [MIT License](LICENSE).
