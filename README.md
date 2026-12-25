# Krate

A fast, cross-platform desktop audio tag editor written in Rust. Built with `eframe`/`egui_extras` for a virtualized 60 FPS interface and `lofty` for broad format support, Krate is designed to stay responsive even when loading and editing libraries of 50,000+ tracks.

## Features

### Fast Library Handling
- **Non-blocking background worker**: Directory traversal (`walkdir`), parallel tag parsing (`rayon`), batch saves, file renames, and cover art loading run off the UI thread over `std::sync::mpsc` channels.
- **Virtualized table**: Powered by `egui_extras::TableBuilder` with customizable column order, visibility, widths, and multi-column sorting.
- **Memory-conscious cover art**: Embedded cover buffers are lazy-loaded only for selected tracks instead of retaining 50,000 album covers in RAM during initial scan.
- **Drag and drop**: Drop folders or audio files directly onto the window (`Shift` + drop appends to the current list).

### Tagging, Extended Fields & Cover Art
- **Wide format support**: MP3 (ID3v2.3 or ID3v2.4), FLAC, Ogg Vorbis, Opus, M4A/M4B/M4P/MP4, AAC, WAV, AIFF, WavPack, MPC, and APE.
- **Multi-select `<keep>` editing**: Select multiple tracks to edit shared fields in one pass while preserving differing fields automatically.
- **Extended Tags (`Alt+T`) & multi-value (`\\`) fields**: View, add, edit, or remove non-standard metadata frames (`ISRC`, `PUBLISHER`, `CATALOGNUMBER`, `MOOD`, `REPLAYGAIN_*`, custom Vorbis/APEv2/ID3 tags), multi-value fields separated by `\\`, and embedded `UNSYNCEDLYRICS`.
- **Multi-picture cover art & clipboard**: Browse multiple embedded covers per track, switch `CoverKind` types (`Front`, `Back`, `Media`, `Leaflet`, etc.), Copy/Paste covers via the OS clipboard, drop image files directly onto the cover frame, or run batch cover import/export/resize actions.
- **Visual diff & multi-step Undo/Redo**: Unsaved changes are highlighted per cell and per field with original-vs-new hover tooltips, full `Ctrl+Z` / `Ctrl+Y` history, and per-field or per-track revert.
- **Inline table editing & file operations**: Press `F2` or use the row context menu to edit cells inline, copy/move audio files, strip all tags, or delete files from disk.

### Scripting, Converters & Automation
- **Full Mp3tag-style scripting engine**: Use string, math, logic, and info functions (`$if`, `$if2`, `$replace`, `$regexp`, `$caps`, `$caps2`, `$caps3`, `$trim`, `$left`, `$right`, `$mid`, `$len`, `$strstr`, `$pad`, `$num`, `$add`, `$sub`, `$eql`, `$grtr`, `$meta`, `$meta_sep`, `%_filename%`, `%_directory%`, `%_extension%`, `%_bitrate%`, `%_covers%`, `%_tag%`).
- **5 Converters**: `Tag -> Filename` (`Alt+1`, with empty parent folder cleanup), `Filename -> Tag` (`Alt+2`), `Filename -> Filename` (`Alt+3`), `Text file -> Tag` (`Alt+4`), and `Tag -> Tag` (`Alt+5`).
- **Track Numbering Wizard (`Ctrl+K`)**: Auto-number tracks (e.g. `01/12`) with configurable zero-padding and per-folder or per-disc counter resets.
- **Batch Actions & Saved Action Groups**: Title/Upper/Lower/Sentence case, space trimming/collapsing, plain Replace, Regex replace, Format Value, Guess Values, Split/Merge/Deduplicate/Remove Fields cleanup, Cover Batch Actions, and reusable Action Groups.
- **Playlists & Metadata Export (`Ctrl+E`)**: Generate `.m3u8`, `.m3u`, and `.pls` playlists (relative or absolute paths), or export metadata to CSV, JSON, HTML, TXT, XML, or custom scripting templates.

### Online Tag Sources & Audio Preview
- **MusicBrainz & Discogs (`Ctrl+I`)**: Search releases across MusicBrainz (with Cover Art Archive) and Discogs (with optional personal token), align local tracks by duration, and choose individual fields to import via per-field checkboxes.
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
Combine plain keywords with boolean operators (`AND`, `OR`, `NOT`, `(...)`) and field predicates:

| Query | Matches |
| --- | --- |
| `artist HAS queen` | Tracks where Artist contains `queen` |
| `(ext IS flac OR ext IS mp3) AND year>1980` | FLAC or MP3 tracks after 1980 |
| `title MATCHES ^0\d AND %_covers% PRESENT` | Regex title match on tracks with embedded cover art |
| `modified:true` | Tracks with unsaved tag or cover changes |

### Keyboard Shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+O` / `F5` | Open folder / Refresh workspace |
| `Ctrl+S` | Save all modified tracks |
| `Ctrl+Z` / `Ctrl+Y` | Undo / Redo edit history |
| `Ctrl+F` | Focus filter input |
| `Ctrl+A` | Select all visible rows |
| `Alt+T` | Extended Tags & Lyrics editor |
| `Alt+1` .. `Alt+5` | Converters (`Tag -> File`, `File -> Tag`, `File -> File`, `Text -> Tag`, `Tag -> Tag`) |
| `Ctrl+K` / `Ctrl+E` / `Ctrl+I` | Track Numbering / Export & Playlist / Online Tag Sources |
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
