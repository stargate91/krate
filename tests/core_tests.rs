use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use krate::core::actions::{
    BatchAction, CaseMode, FieldTarget, NumberingOptions, apply_action_group, apply_batch_action,
    apply_track_numbering, default_action_groups, preview_batch_action, preview_track_numbering,
    to_sentence_case, to_title_case, trim_spaces,
};
use krate::core::filter::{SortSpec, compare_tracks, matches_filter};
use krate::core::i18n::Locale;
use krate::core::io::{
    is_supported_audio, read_cover_from_disk, read_track, rename_track_file, save_track,
};
use krate::core::model::{
    AudioProperties, CoverArt, CoverEdit, FieldKey, HistoryEntry, HistoryPayload, MultiFieldValue,
    TagData, Track, TrackSnapshot, UndoHistory, aggregate_field,
};
use krate::core::pattern::{
    FilenameParser, format_filename, format_tag_template, preview_filename_to_tag,
    preview_tag_to_filename,
};
use krate::core::settings::ColumnId;
use krate::worker::{WorkerCommand, WorkerEvent, WorkerHandle};

fn make_track(id: u64, file_name: &str, title: &str, artist: &str, album: &str) -> Track {
    let tags = TagData {
        title: title.to_string(),
        artist: artist.to_string(),
        album: album.to_string(),
        ..Default::default()
    };
    Track {
        id,
        path: Path::new("/music").join(file_name),
        file_name: file_name.to_string(),
        original_tags: tags.clone(),
        current_tags: tags,
        original_has_cover: false,
        cover_edit: CoverEdit::Unchanged { has_cover: false },
        properties: AudioProperties {
            duration_secs: 185,
            bitrate_kbps: Some(320),
            sample_rate_hz: Some(44100),
            channels: Some(2),
            format_name: "FLAC".to_string(),
        },
        file_size_bytes: 1024,
        last_error: None,
    }
}

/// Builds a minimal valid FLAC file (4-byte "fLaC" + 4-byte STREAMINFO header + 34-byte STREAMINFO).
fn write_minimal_flac(path: &Path) {
    let mut bytes = Vec::with_capacity(42);
    bytes.extend_from_slice(b"fLaC");
    // Last-metadata-block flag (0x80) | STREAMINFO (0x00), length = 34 (0x000022)
    bytes.extend_from_slice(&[0x80, 0x00, 0x00, 0x22]);
    // STREAMINFO (34 bytes): min/max block size 4096, min/max frame 0, 44100 Hz, 2ch, 16-bit, 44100 samples
    let mut streaminfo = [0u8; 34];
    streaminfo[0..2].copy_from_slice(&4096u16.to_be_bytes());
    streaminfo[2..4].copy_from_slice(&4096u16.to_be_bytes());
    // Sample rate 44100 (20 bits) | channels-1=1 (3 bits) | bps-1=15 (5 bits) | total samples=44100 (36 bits)
    // Byte 10..18 packed:
    // 44100 = 0x0AC44 -> bits: 0000_1010_1100_0100_0100
    // + (1 << 12) + (15 << 7) ... easiest: pack u64
    let packed: u64 = (44100u64 << 44) | (1u64 << 41) | (15u64 << 36) | 44100u64;
    streaminfo[10..18].copy_from_slice(&packed.to_be_bytes());
    bytes.extend_from_slice(&streaminfo);
    fs::write(path, bytes).expect("write minimal flac");
}

fn minimal_1x1_png() -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(1, 1, image::Rgba([255, 0, 0, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png)
        .expect("encode 1x1 png");
    out.into_inner()
}

#[test]
fn test_supported_extensions() {
    assert!(is_supported_audio(Path::new("song.mp3")));
    assert!(is_supported_audio(Path::new("song.FLAC")));
    assert!(is_supported_audio(Path::new("song.opus")));
    assert!(!is_supported_audio(Path::new("cover.jpg")));
    assert!(!is_supported_audio(Path::new("readme.txt")));
}

#[test]
fn test_multi_select_keep_logic_and_revert() {
    let mut t1 = make_track(1, "01.flac", "Song A", "Artist X", "Album Z");
    let t2 = make_track(2, "02.flac", "Song B", "Artist X", "Album Z");

    assert_eq!(
        aggregate_field([&t1, &t2].into_iter(), FieldKey::Artist),
        MultiFieldValue::Same("Artist X".to_string())
    );
    assert_eq!(
        aggregate_field([&t1, &t2].into_iter(), FieldKey::Title),
        MultiFieldValue::Keep
    );

    assert!(!t1.is_dirty());
    t1.current_tags.title = "Edited Song A".to_string();
    assert!(t1.is_dirty());
    assert!(t1.is_field_dirty(FieldKey::Title));
    assert_eq!(t1.diffs().len(), 1);
    assert_eq!(t1.diffs()[0].old_value, "Song A");
    assert_eq!(t1.diffs()[0].new_value, "Edited Song A");

    t1.revert_field(FieldKey::Title);
    assert!(!t1.is_dirty());
    assert_eq!(t1.current_tags.title, "Song A");
}

#[test]
fn test_tag_to_filename_and_filename_to_tag() {
    let mut t = make_track(1, "raw.mp3", "Bohemian: Rhapsody?", "Queen", "A Night at the Opera");
    t.current_tags.track = "1".to_string();

    let formatted = format_filename(&t, "%track% - %artist% - %title%", true).unwrap();
    assert_eq!(formatted, "01 - Queen - Bohemian_ Rhapsody_.mp3");

    let previews = preview_tag_to_filename(&[&t], "%track% - %title%", true);
    assert_eq!(previews.len(), 1);
    assert!(previews[0].changed);

    let parser = FilenameParser::compile("%track% - %artist% - %title%").unwrap();
    let parsed = parser.parse_stem("03 - Pink Floyd - Time").unwrap();
    assert_eq!(
        parsed,
        vec![
            (FieldKey::Track, "3".to_string()),
            (FieldKey::Artist, "Pink Floyd".to_string()),
            (FieldKey::Title, "Time".to_string()),
        ]
    );

    let t_file = make_track(2, "07 - Daft Punk - Around the World.flac", "", "", "");
    let f2t = preview_filename_to_tag(&[&t_file], "%track% - %artist% - %title%").unwrap();
    assert!(f2t[0].matched);
    assert_eq!(f2t[0].updates[1].2, "Daft Punk");
    assert_eq!(f2t[0].updates[2].2, "Around the World");
}

#[test]
fn test_track_numbering_wizard() {
    let mut t1 = make_track(1, "a.mp3", "A", "Art", "Alb");
    let mut t2 = make_track(2, "b.mp3", "B", "Art", "Alb");
    t1.path = Path::new("/album1/a.mp3").to_path_buf();
    t2.path = Path::new("/album1/b.mp3").to_path_buf();

    let opts = NumberingOptions {
        start_at: 1,
        zero_pad: 2,
        save_total: true,
        reset_per_folder: true,
        reset_per_disc: false,
    };

    let preview = preview_track_numbering(&[&t1, &t2], &opts);
    assert_eq!(preview[0].new_track, "01");
    assert_eq!(preview[0].new_total, "02");
    assert_eq!(preview[1].new_track, "02");

    let mut refs = [&mut t1, &mut t2];
    apply_track_numbering(&mut refs, &opts);
    assert_eq!(t1.current_tags.formatted_track(), "01/02");
    assert_eq!(t2.current_tags.formatted_track(), "02/02");
}

#[test]
fn test_batch_actions() {
    assert_eq!(to_title_case("hello world (don't stop)"), "Hello World (Don't Stop)");
    assert_eq!(to_sentence_case("HELLO. WORLD!"), "Hello. World!");
    assert_eq!(trim_spaces("  too   many   spaces  ", true), "too many spaces");

    let mut tracks = vec![make_track(
        1,
        "1.flac",
        "  my   song (feat. Guest) ",
        "the   band",
        "album",
    )];
    let mut selected = HashSet::new();
    selected.insert(1);

    let trim_act = BatchAction::TrimWhitespace {
        target: FieldTarget::AllTextFields,
        collapse_inner: true,
    };
    let changed = apply_batch_action(&mut tracks, &selected, &trim_act).unwrap();
    assert_eq!(changed, 2);
    assert_eq!(tracks[0].current_tags.title, "my song (feat. Guest)");
    assert_eq!(tracks[0].current_tags.artist, "the band");

    let regex_act = BatchAction::RegexReplace {
        target: FieldTarget::Single(FieldKey::Title),
        pattern: r"\s*\(feat\..*\)".to_string(),
        replacement: String::new(),
        case_insensitive: true,
    };
    let preview = preview_batch_action(&[&tracks[0]], &regex_act).unwrap();
    assert_eq!(preview[0].new_value, "my song");
    apply_batch_action(&mut tracks, &selected, &regex_act).unwrap();
    assert_eq!(tracks[0].current_tags.title, "my song");

    let case_act = BatchAction::ChangeCase {
        target: FieldTarget::Single(FieldKey::Title),
        mode: CaseMode::TitleCase,
    };
    apply_batch_action(&mut tracks, &selected, &case_act).unwrap();
    assert_eq!(tracks[0].current_tags.title, "My Song");

    let fmt_act = BatchAction::FormatField {
        target: FieldKey::AlbumArtist,
        template: "%artist%".to_string(),
        pad_track: true,
    };
    apply_batch_action(&mut tracks, &selected, &fmt_act).unwrap();
    assert_eq!(tracks[0].current_tags.album_artist, "the band");
}

#[test]
fn test_filter_and_sort() {
    let mut t1 = make_track(1, "02.flac", "Beta", "Queen", "Works");
    t1.original_tags.track = "10".to_string();
    t1.current_tags.track = "10".to_string();
    let mut t2 = make_track(2, "01.flac", "Alpha", "Pink Floyd", "Wall");
    t2.original_tags.track = "2".to_string();
    t2.current_tags.track = "2".to_string();
    t2.current_tags.title = "Alpha Edited".to_string();

    assert!(!t1.is_dirty());
    assert!(t2.is_dirty());
    assert!(matches_filter(&t1, "artist:queen", false));
    assert!(!matches_filter(&t1, "artist:queen", true));
    assert!(matches_filter(&t2, "modified:true ext:flac", false));

    let sort = SortSpec {
        column: ColumnId::Track,
        ascending: true,
    };
    assert_eq!(compare_tracks(&t2, &t1, sort), std::cmp::Ordering::Less);
}

#[test]
fn test_lofty_flac_tag_and_cover_roundtrip_plus_worker() {
    let dir = tempfile::tempdir().expect("tempdir");
    let flac_path = dir.path().join("01 - Test.flac");
    write_minimal_flac(&flac_path);

    let mut track = read_track(&flac_path, 1).expect("read minimal flac");
    track.current_tags.title = "Krate Test Title".to_string();
    track.current_tags.artist = "Krate Artist".to_string();
    track.current_tags.album = "Krate Album".to_string();
    track.current_tags.year = "2026-06-15".to_string();
    track.current_tags.composer = "Composer Name".to_string();
    track.current_tags.track = "1".to_string();
    track.current_tags.track_total = "12".to_string();
    track.current_tags.genre = "Electronic".to_string();
    track.cover_edit = CoverEdit::Modified(Some(CoverArt::from_bytes(
        "image/png",
        minimal_1x1_png(),
    )));

    save_track(&track).expect("save flac tags and cover");

    let reloaded = read_track(&flac_path, 1).expect("re-read flac");
    assert_eq!(reloaded.current_tags.title, "Krate Test Title");
    assert_eq!(reloaded.current_tags.artist, "Krate Artist");
    assert_eq!(reloaded.current_tags.album, "Krate Album");
    assert_eq!(reloaded.current_tags.year, "2026-06-15");
    assert_eq!(reloaded.current_tags.composer, "Composer Name");
    assert_eq!(reloaded.current_tags.track, "1");
    assert_eq!(reloaded.current_tags.track_total, "12");
    assert_eq!(reloaded.current_tags.genre, "Electronic");
    assert!(reloaded.original_has_cover);

    let cover = read_cover_from_disk(&flac_path)
        .expect("read cover")
        .expect("cover present");
    assert_eq!(cover.width, Some(1));
    assert_eq!(cover.height, Some(1));

    // Rename file on disk
    let renamed = rename_track_file(&flac_path, "01 - Krate Artist - Krate Test Title.flac")
        .expect("rename track");
    assert!(renamed.exists());
    assert!(!flac_path.exists());

    // Case-only rename test (works on Windows/case-insensitive FS too)
    let case_renamed = rename_track_file(&renamed, "01 - KRATE ARTIST - Krate Test Title.flac")
        .expect("case-only rename");
    assert!(case_renamed.exists());

    // Verify background worker scans the folder cleanly
    let worker = WorkerHandle::spawn(Arc::new(|| {}));
    worker.send(WorkerCommand::ScanPaths {
        paths: vec![dir.path().to_path_buf()],
        append: false,
    });

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut loaded_tracks = Vec::new();
    let mut finished = false;
    while Instant::now() < deadline {
        if let Some(ev) = worker.try_recv() {
            match ev {
                WorkerEvent::ScanBatch { tracks, .. } => loaded_tracks.extend(tracks),
                WorkerEvent::ScanFinished { .. } => {
                    finished = true;
                    break;
                }
                _ => {}
            }
        } else {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    assert!(finished, "worker should finish scanning");
    assert_eq!(loaded_tracks.len(), 1);
    assert_eq!(loaded_tracks[0].current_tags.title, "Krate Test Title");
}

#[test]
fn test_undo_history_coalescing_and_action_groups() {
    let mut t = make_track(1, "song.flac", "  hello   world (feat. X) ", "the band", "");
    let before1 = vec![TrackSnapshot::from_track(&t)];
    t.current_tags.title = "A".to_string();
    let after1 = vec![TrackSnapshot::from_track(&t)];

    let mut history = UndoHistory::default();
    history.push(HistoryEntry {
        label: "Cím szerkesztése".to_string(),
        payload: HistoryPayload::Tags {
            before: before1.clone(),
            after: after1,
        },
        coalesce_tag: Some((1, FieldKey::Title)),
    });

    // Second edit on same (track, field) should coalesce into 1 undo step
    let before2 = vec![TrackSnapshot::from_track(&t)];
    t.current_tags.title = "AB".to_string();
    let after2 = vec![TrackSnapshot::from_track(&t)];
    history.push(HistoryEntry {
        label: "Cím szerkesztése".to_string(),
        payload: HistoryPayload::Tags {
            before: before2,
            after: after2,
        },
        coalesce_tag: Some((1, FieldKey::Title)),
    });

    let popped = history.pop_undo().expect("undo entry");
    match popped.payload {
        HistoryPayload::Tags { before, after } => {
            assert_eq!(before[0].tags.title, "  hello   world (feat. X) ");
            assert_eq!(after[0].tags.title, "AB");
        }
        _ => panic!("expected tags payload"),
    }
    assert!(!history.can_undo());
    assert!(history.can_redo());

    // Action group test
    let mut tracks = vec![make_track(
        1,
        "1.flac",
        "  hello   world (feat. guest) ",
        "  the   artist ",
        "album",
    )];
    let mut sel = HashSet::new();
    sel.insert(1);
    let groups = default_action_groups();
    apply_action_group(&mut tracks, &sel, &groups[0]).unwrap();
    assert_eq!(tracks[0].current_tags.title, "Hello World (Feat. Guest)");
    assert_eq!(tracks[0].current_tags.album_artist, "the artist");
}

#[test]
fn test_tag_to_filename_collision_and_unicode_filter() {
    let dir = tempfile::tempdir().expect("tempdir");
    let p1 = dir.path().join("a.flac");
    let p2 = dir.path().join("b.flac");
    let existing = dir.path().join("01 - Same - Title.flac");
    fs::write(&p1, b"").unwrap();
    fs::write(&p2, b"").unwrap();
    fs::write(&existing, b"").unwrap();

    let mut t1 = make_track(1, "a.flac", "Title", "Same", "Alb");
    t1.path = p1;
    t1.current_tags.track = "1".to_string();

    let mut t2 = make_track(2, "b.flac", "Title", "Same", "Alb");
    t2.path = p2;
    t2.current_tags.track = "1".to_string();

    let previews = preview_tag_to_filename(&[&t1, &t2], "%track% - %artist% - %title%", true);
    assert!(previews[0].error.is_some());
    assert!(previews[1].error.is_some());

    // Existing file on disk collision for single track
    let single = preview_tag_to_filename(&[&t1], "%track% - %artist% - %title%", true);
    assert!(single[0].error.as_deref().unwrap().contains("exists"));

    // Unicode case-insensitive filter
    let u = make_track(3, "c.flac", "Árvíztűrő Tükörfúrógép", "Kispál", "Album");
    assert!(matches_filter(&u, "árvíztűrő artist:kispál", false));
}

#[test]
fn test_subfolder_filename_to_tag_and_pattern_functions() {
    let mut t = make_track(1, "03 - Song.flac", "Song", "The Band", "My Album");
    t.path = Path::new("/music/The Band/My Album/03 - Song.flac").to_path_buf();
    t.current_tags.track = "3".to_string();

    let parser = FilenameParser::compile("%artist%/%album%/%track% - %title%").unwrap();
    let parsed = parser.parse_path(&t.path, &t.file_name).unwrap();
    assert_eq!(
        parsed,
        vec![
            (FieldKey::Artist, "The Band".to_string()),
            (FieldKey::Album, "My Album".to_string()),
            (FieldKey::Track, "3".to_string()),
            (FieldKey::Title, "Song".to_string()),
        ]
    );

    let out = format_tag_template(
        &t.current_tags,
        "$num(%track%, 3) - $upper($if(%albumartist%,%albumartist%,%artist%)) - $lower(%title%)",
        false,
    );
    assert_eq!(out, "003 - THE BAND - song");
}

#[test]
fn test_50k_tracks_filter_and_sort_scale() {
    let tracks: Vec<Track> = (0..50_000u64)
        .map(|i| {
            let mut tr = make_track(
                i + 1,
                &format!("{:05}.flac", 50_000 - i),
                &format!("Track Title {i}"),
                if i % 100 == 0 { "Queen" } else { "Other Artist" },
                "Collection",
            );
            tr.original_tags.track = ((i % 20) + 1).to_string();
            tr.current_tags.track = tr.original_tags.track.clone();
            tr
        })
        .collect();

    let start = Instant::now();
    let mut filtered: Vec<usize> = tracks
        .iter()
        .enumerate()
        .filter(|(_, t)| matches_filter(t, "artist:queen", false))
        .map(|(idx, _)| idx)
        .collect();
    assert_eq!(filtered.len(), 500);

    let sort = SortSpec {
        column: ColumnId::FileName,
        ascending: true,
    };
    filtered.sort_by(|&a, &b| compare_tracks(&tracks[a], &tracks[b], sort));
    assert!(start.elapsed() < Duration::from_secs(2));
}

#[test]
fn test_locales_en_json_deserializes() {
    let s = Locale::En.strings();
    assert!(!s.menu_file.is_empty());
    assert_eq!(s.field_label(FieldKey::Title), "Title");
    assert_eq!(s.column_label(ColumnId::FileName), "Filename");

    let raw = include_str!("../locales/en.json");
    let parsed = Locale::validate_json(raw).expect("locales/en.json must deserialize cleanly");
    assert_eq!(parsed.btn_save, "Save");
}

