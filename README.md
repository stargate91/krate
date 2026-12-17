# Krate

A fast, cross-platform desktop audio tag editor written in Rust. Built with `eframe`/`egui_extras` for a virtualized 60 FPS interface and `lofty` for broad format support, Krate is designed to stay responsive even when loading and editing libraries of 50,000+ tracks.

## Features

### Fast Library Handling
- **Non-blocking background worker**: Directory traversal (`walkdir`), parallel tag parsing (`rayon`), batch saves, file renames, and cover art loading run off the UI thread over `std::sync::mpsc` channels.
- **Virtualized table**: Powered by `egui_extras::TableBuilder` with customizable column order, visibility, widths, and multi-column sorting.
- **Memory-conscious cover art**: Embedded cover buffers are lazy-loaded only for selected tracks instead of retaining 50,000 album covers in RAM during initial scan.
- **Drag and drop**: Drop folders or audio files directly onto the window (`Shift` + drop appends to the current list).

### Tagging & Cover Art
- **Wide format support**: MP3 (ID3v2.3 or ID3v2.4), FLAC, Ogg Vorbis, Opus, M4A/MP4, AAC, WAV, AIFF, WavPack, MPC, and APE.
- **Multi-select `<keep>` editing**: Select multiple tracks to edit shared fields in one pass while preserving differing fields automatically.
- **Embedded cover art tools**: Preview, replace from disk, remove, or export front covers while keeping non-front artwork intact.
- **Visual diff & multi-step Undo/Redo**: Unsaved changes are highlighted per cell and per field with original-vs-new hover tooltips, full `Ctrl+Z` / `Ctrl+Y` history, and per-field or per-track revert.
- **Inline table editing**: Press `F2` or use the row context menu to edit cells directly inside the table.

### Pattern Engine, Batch Actions & Automation
- **Tag -> Filename & Filename -> Tag**: Live preview before renaming files or extracting tags, with automatic path sanitization and collision/overwrite detection (`%artist%`, `%title%`, `%album%`, `%albumartist%`, `%track%`, `%tracktotal%`, `%disc%`, `%disctotal%`, `%year%`, `%genre%`, `%comment%`, `%dummy%`).
- **Track Numbering Wizard**: Auto-number tracks (e.g. `01/12`) with configurable zero-padding and per-folder or per-disc counter resets.
- **Batch Actions & Saved Action Groups**: Title Case, UPPERCASE, lowercase, Sentence case, whitespace trimming/collapsing, regex find-and-replace, field formatting/copying, and reusable multi-step Action Groups persisted in settings.

### Online Lookup & Audio Preview
- **MusicBrainz & Cover Art Archive**: Search releases, download front cover art, manually align or offset local tracks against the release tracklist, and apply metadata in one batch (with built-in 1 req/s API rate limiting).
- **Built-in quick preview**: Play, pause, seek, and adjust volume directly from the status bar via `rodio` (or open files in the OS default media player).

## Architecture

```text
src/
  main.rs          Native entrypoint, CLI path arguments, eframe window & persistence setup
  lib.rs           Library exports for core, worker, and ui
  core/
    model.rs       Track, TagData, CoverEdit, <keep> aggregation, UndoHistory
    io.rs          lofty metadata/cover reading & writing (ID3v2.3/v2.4) and safe file renaming
    pattern.rs     Tag <-> Filename pattern compiler, sanitizer, and collision detector
    actions.rs     Track numbering wizard, batch transformations, and Action Groups
    filter.rs      Zero-allocation case-insensitive search parser and column comparator
    i18n.rs        Embedded JSON localization loader (locales/en.json)
    musicbrainz.rs Rate-limited MusicBrainz WS/2 and Cover Art Archive HTTP client
    player.rs      Optional rodio audio preview engine (feature: internal-player)
    settings.rs    Persisted UI theme, column layout, patterns, and Action Groups
  worker/
    mod.rs         Background thread pool orchestration over std::sync::mpsc
  ui/
    mod.rs         Application state, shortcuts, drag-and-drop overlay, theme styling
    icons.rs       Vector icon renderer via egui::Painter (zero bitmap/emoji dependencies)
    toolbar.rs     Menu bar and primary action toolbar
    editor.rs      Left tag editor panel with <keep> handling and cover art preview
    table.rs       Filter bar, virtualized table, inline edit, and context menu
    dialogs.rs     Live-preview modals for patterns, numbering, batch actions, MusicBrainz, columns
    status.rs      Counts, progress bar, and compact audio preview controls
```

## Filter Syntax & Shortcuts

### Filter Examples
Combine plain keywords with scoped field filters:

| Query | Matches |
| --- | --- |
| `artist:queen` | Tracks where Artist contains `queen` |
| `album:wall year:1979` | Tracks matching both Album and Year |
| `ext:flac cover:no` | FLAC files without embedded cover art |
| `modified:true` | Tracks with unsaved tag or cover changes |

### Keyboard Shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+O` | Open folder |
| `Ctrl+S` | Save all modified tracks |
| `Ctrl+Z` / `Ctrl+Y` | Undo / Redo edit history |
| `Ctrl+F` | Focus filter input |
| `Ctrl+A` | Select all visible rows |
| `F2` | Inline edit selected track cell |

## Building & Packaging

### Windows
```powershell
cargo build --release --locked
```
The output binary is `target\release\krate.exe`. An Inno Setup installer script is included at `packaging/windows/krate.iss`.

### Linux (Wayland & X11)
Install the system development libraries (Debian/Ubuntu):
```bash
sudo apt-get install -y pkg-config libssl-dev libasound2-dev libwayland-dev libxkbcommon-dev libgtk-3-dev libxcb-shape0-dev libxcb-xfixes0-dev
cargo build --release --locked
```

To build without the built-in `rodio` audio player (removing the `libasound2-dev` requirement on Linux while keeping external system-player playback):
```bash
cargo build --release --locked --no-default-features
```

A `.desktop` entry is provided at `packaging/linux/krate.desktop`, and automated Windows/Linux builds are configured in `.github/workflows/release.yml`.

## License

MIT
