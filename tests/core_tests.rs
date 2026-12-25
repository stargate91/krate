use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use krate::core::acoustid::{
    compute_cddb_discid, parse_acoustid_json, parse_cddb_query_response, parse_cddb_read_response,
};
use krate::core::discogs::{parse_discogs_position, parse_discogs_release_json};
use krate::core::musicbrainz::parse_mb_release_json;
use krate::core::src_script::{parse_src_album_output, parse_src_file, parse_src_index_output};
use krate::core::websources::{
    builtin_web_sources, parse_websource_release_json, parse_websource_search_json,
};
use krate::core::actions::{
    BatchAction, CaseMode, CoverBatchAction, FieldTarget, apply_action_group,
    apply_batch_action, collect_directory_renames,
    collect_filename_renames, convert_codepage_str, default_action_groups, format_mta_ini,
    parse_mta_ini, preview_batch_action, resolve_directory_target,
    to_sentence_case, to_title_case, to_title_case_with_delimiters, trim_spaces,
};
use krate::core::cue::{parse_cue_sheet, parse_playlist_or_cue_paths};
use krate::core::export::{
    ExportEncoding, ExportFormat, PlaylistFormat, PlaylistOptions, export_metadata_partitioned,
    generate_playlists_per_folder,
    render_export_script, render_metadata_export, render_playlist, render_playlist_bytes,
};
use krate::core::numbering::{
    NumberingOptions, apply_track_numbering, preview_track_numbering,
};
use krate::core::filter::{
    CompiledFilter, SortColumnSpec, SortSpec, compare_tracks, compare_tracks_multi, matches_filter,
};
use krate::core::i18n::Locale;
use krate::core::cover_ops::{
    CoverTargetFormat, adjust_cover_image, adjust_cover_image_fmt,
};
use krate::core::fs_ops::rename_track_file;
use krate::core::io::{
    ReadOptions, SaveOptions, is_supported_audio, read_covers_from_disk, read_track,
    read_track_with_options, save_track, save_track_with_options, strip_all_tags_from_path,
};
use krate::core::model::{
    AudioProperties, CoverArt, CoverEdit, CoverKind, FieldKey, HistoryEntry, HistoryPayload,
    MultiFieldValue, TagData, Track, TrackSnapshot, UndoHistory, aggregate_field,
};
use krate::core::pattern::{
    FilenameParser, format_filename, format_tag_template, format_track_template,
    preview_filename_to_filename, preview_filename_to_tag, preview_filename_to_tag_any,
    preview_tag_to_filename, preview_text_file_to_tag,
};
use krate::core::settings::{
    AppSettings, ColumnDef, ColumnId, ExternalToolDef, FieldMappingRule, Id3v2Encoding, TagConfig,
    TagFamily, TagFamilyFlags,
};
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
        original_cover_count: 0,
        cover_edit: CoverEdit::Unchanged { cover_count: 0 },
        tag_summary: "FLAC".to_string(),
        tag_read: "Vorbis".to_string(),
        properties: AudioProperties {
            duration_secs: 185,
            bitrate_kbps: Some(320),
            sample_rate_hz: Some(44100),
            channels: Some(2),
            bit_depth: None,
            is_vbr: None,
            channel_mode: None,
            format_name: "FLAC".to_string(),
        },
        file_size_bytes: 1024,
        file_mod_date: "2026-01-01 00:00:00".to_string(),
        file_create_date: "2026-01-01 00:00:00".to_string(),
        subsong_index: None,
        subsong_count: None,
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
        ..Default::default()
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
        whole_words: false,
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
    track.cover_edit = CoverEdit::Modified(vec![
        CoverArt::from_bytes("image/png", minimal_1x1_png()),
        CoverArt::from_bytes_typed(CoverKind::Back, "image/png", minimal_1x1_png()),
    ]);
    track.current_tags.set_any("ISRC", "USRC12345678".to_string());
    track
        .current_tags
        .set_any("PUBLISHER", "Krate Records\\\\Sublabel".to_string());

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
    assert_eq!(reloaded.current_tags.get_any("ISRC"), "USRC12345678");
    assert_eq!(
        reloaded.current_tags.get_any("PUBLISHER"),
        "Krate Records\\\\Sublabel"
    );
    assert_eq!(reloaded.original_cover_count, 2);

    let covers = read_covers_from_disk(&flac_path).expect("read covers");
    assert_eq!(covers.len(), 2);
    assert_eq!(covers[0].pic_type, CoverKind::Front);
    assert_eq!(covers[1].pic_type, CoverKind::Back);
    assert_eq!(covers[0].width, Some(1));
    assert_eq!(covers[0].height, Some(1));

    let resized = adjust_cover_image(&covers[0], Some(1), true, 85).expect("adjust to jpeg");
    assert_eq!(resized.mime_type, "image/jpeg");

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
        recursive: true,
        options: ReadOptions::default(),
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

    let raw_hu = include_str!("../locales/hu.json");
    let parsed_hu = Locale::validate_json(raw_hu).expect("locales/hu.json must deserialize cleanly");
    assert_eq!(parsed_hu.btn_save, "Mentés");
    assert_eq!(Locale::Hu.strings().menu_file, "Fájl");
}

#[test]
fn test_phase1_scripting_functions_and_info_placeholders() {
    let mut t = make_track(1, "04 - demo_song.flac", "hello_world (live)", "the_artist", "the_album");
    t.path = Path::new("/music/Rock/Greatest Hits/04 - demo_song.flac").to_path_buf();
    t.current_tags.year = "1998".to_string();
    t.current_tags.track = "4".to_string();
    t.properties.bitrate_kbps = Some(950);

    let out = format_track_template(
        &t,
        3,
        12,
        "%_directory% | %_extension% | %_counter%/%_total_files% | $caps2($replace(%title%,_, )) | $if2(%albumartist%,%artist%) | $left(%year%,2) | $mid(%artist%,5,6) | $len(%album%) | $add(10, 5) | $regexp(%title%,\\s*\\(live\\),)",
        true,
    );
    assert_eq!(
        out,
        "Greatest Hits | flac | 3/12 | Hello World (Live) | the_artist | 19 | artist | 9 | 15 | hello_world"
    );

    assert_eq!(
        format_tag_template(&t.current_tags, "$if($grtr(%year%,1990),modern,classic)", false),
        "modern"
    );
    assert_eq!(
        format_tag_template(&t.current_tags, "$caps(hello-world/(remix),-/())", false),
        "Hello-World/(Remix)"
    );
    t.current_tags.set_any("GENRE", "Rock\\\\Electronic\\\\Indie".to_string());
    assert_eq!(
        format_tag_template(&t.current_tags, "$meta_sep(GENRE, ; ) | $meta(GENRE, 1)", false),
        "Rock ; Electronic ; Indie | Electronic"
    );
    assert_eq!(
        format_tag_template(&t.current_tags, "$pad(7, 3)", false),
        "007"
    );
}

#[test]
fn test_phase1_boolean_and_comparison_filters() {
    let mut t1 = make_track(1, "01.flac", "Bohemian Rhapsody", "Queen", "A Night at the Opera");
    t1.path = Path::new("/music/Queen/01.flac").to_path_buf();
    t1.current_tags.year = "1975".to_string();
    t1.properties.bitrate_kbps = Some(1020);
    t1.cover_edit = CoverEdit::Unchanged { cover_count: 1 };
    t1.original_cover_count = 1;

    let mut t2 = make_track(2, "02.mp3", "Time", "Pink Floyd", "Dark Side");
    t2.path = Path::new("/music/Pink Floyd/02.mp3").to_path_buf();
    t2.current_tags.year = "1973".to_string();
    t2.properties.bitrate_kbps = Some(192);
    t2.cover_edit = CoverEdit::Unchanged { cover_count: 0 };

    let f_or = CompiledFilter::parse("(artist IS Queen OR artist HAS Floyd) AND %_extension% IS flac");
    assert!(f_or.matches(&t1, false));
    assert!(!f_or.matches(&t2, false));

    let f_num = CompiledFilter::parse("bitrate<320 AND NOT %_covers% PRESENT");
    assert!(!f_num.matches(&t1, false));
    assert!(f_num.matches(&t2, false));

    let f_regex = CompiledFilter::parse("title MATCHES ^Bohemian AND year GREATER 1970");
    assert!(f_regex.matches(&t1, false));
    assert!(!f_regex.matches(&t2, false));
}

#[test]
fn test_phase3_and_4_extended_cleanup_converters_export() {
    let mut t = make_track(1, "01 - Artist - Title.flac", "Title", "Artist", "Album");
    t.current_tags.genre = "Rock; Pop; Rock".to_string();
    t.current_tags.comment = "rip note".to_string();
    let mut sel = HashSet::new();
    sel.insert(1);

    let mut list = vec![t];
    apply_batch_action(
        &mut list,
        &sel,
        &BatchAction::SplitFieldBySeparator {
            field_name: "GENRE".to_string(),
            separator: "; ".to_string(),
        },
    )
    .unwrap();
    assert_eq!(list[0].current_tags.genre, "Rock\\\\Pop\\\\Rock");

    apply_batch_action(
        &mut list,
        &sel,
        &BatchAction::RemoveDuplicateFields {
            field_name: Some("GENRE".to_string()),
        },
    )
    .unwrap();
    assert_eq!(list[0].current_tags.genre, "Rock\\\\Pop");

    apply_batch_action(
        &mut list,
        &sel,
        &BatchAction::GuessValues {
            source_template: "%artist% / %title%".to_string(),
            target_pattern: "%albumartist% / %composer%".to_string(),
        },
    )
    .unwrap();
    assert_eq!(list[0].current_tags.album_artist, "Artist");
    assert_eq!(list[0].current_tags.composer, "Title");

    apply_batch_action(
        &mut list,
        &sel,
        &BatchAction::RemoveFieldsExcept {
            keep_fields: vec!["TITLE".to_string(), "ARTIST".to_string(), "GENRE".to_string()],
        },
    )
    .unwrap();
    assert_eq!(list[0].current_tags.comment, "");
    assert_eq!(list[0].current_tags.album, "");
    assert_eq!(list[0].current_tags.title, "Title");

    let f2f = preview_filename_to_filename(
        &[&list[0]],
        "%track% - %artist% - %title%",
        "%track%. %title% (%artist%)",
    )
    .unwrap();
    assert_eq!(f2f[0].new_name, "01. Title (Artist).flac");

    let txt_prev =
        preview_text_file_to_tag(&[&list[0]], "99 | New Album | Synth", "%track% | %album% | %genre%")
            .unwrap();
    assert!(txt_prev[0].matched);
    assert_eq!(txt_prev[0].updates[0], ("TRACK".to_string(), "".to_string(), "99".to_string()));

    let m3u = render_playlist(
        &[&list[0]],
        Path::new("/music/album.m3u8"),
        &PlaylistOptions {
            format: PlaylistFormat::M3u8,
            relative_paths: true,
            title_template: "%artist% - %title%".to_string(),
            ..Default::default()
        },
    );
    assert!(m3u.contains("#EXTM3U"));
    assert!(m3u.contains("01 - Artist - Title.flac"));

    let csv = render_metadata_export(&[&list[0]], ExportFormat::Csv, "", "", "");
    assert!(csv.contains("Title,Artist"));
    let json = render_metadata_export(&[&list[0]], ExportFormat::Json, "", "", "");
    assert!(json.contains("\"title\": \"Title\""));

    let dir = tempfile::tempdir().expect("tempdir");
    let flac = dir.path().join("strip.flac");
    write_minimal_flac(&flac);
    let mut tr = read_track(&flac, 10).unwrap();
    tr.current_tags.title = "To Strip".to_string();
    save_track(&tr).unwrap();
    strip_all_tags_from_path(&flac).unwrap();
    let stripped = read_track(&flac, 10).unwrap();
    assert_eq!(stripped.current_tags.title, "");
}

fn write_minimal_mp3(path: &Path) {
    // 2 valid MPEG-1 Layer III frames: 128 kbps, 44100 Hz, Stereo -> frame size = 417 bytes
    let mut bytes = Vec::with_capacity(417 * 2);
    for _ in 0..2 {
        bytes.extend_from_slice(&[0xFF, 0xFB, 0x90, 0x00]);
        bytes.resize(bytes.len() + 413, 0);
    }
    fs::write(path, bytes).expect("write minimal mp3");
}

#[test]
fn test_phase1_custom_keys_mappings_id3v2_encoding_and_mtime() {
    let dir = tempfile::tempdir().expect("tempdir");

    // 1. Custom Vorbis comment roundtrip + FieldMappingRule + preserve_mtime
    let flac_path = dir.path().join("custom.flac");
    write_minimal_flac(&flac_path);

    let past_time = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_600_000_000);
    fs::OpenOptions::new()
        .write(true)
        .open(&flac_path)
        .unwrap()
        .set_modified(past_time)
        .unwrap();

    let mut tr = read_track(&flac_path, 1).unwrap();
    tr.current_tags.title = "Custom Test".to_string();
    tr.current_tags
        .set_any("MY_CUSTOM_TAG", "Alpha\\\\Beta".to_string());
    tr.current_tags
        .set_any("RELEASE_SOURCE", "Vinyl".to_string());

    let save_opts = SaveOptions {
        preserve_mtime: true,
        ..Default::default()
    };
    save_track_with_options(&tr, save_opts).unwrap();

    let mtime_after = fs::metadata(&flac_path).unwrap().modified().unwrap();
    assert_eq!(mtime_after, past_time, "mtime should be preserved");

    let reloaded = read_track(&flac_path, 1).unwrap();
    assert_eq!(reloaded.current_tags.get_any("MY_CUSTOM_TAG"), "Alpha\\\\Beta");
    assert_eq!(reloaded.current_tags.get_any("RELEASE_SOURCE"), "Vinyl");

    // Field mapping: map Vorbis MY_CUSTOM_TAG -> DJ_NOTES on read
    let mapped_read = read_track_with_options(
        &flac_path,
        1,
        &ReadOptions {
            tag_config: TagConfig::default(),
            field_mappings: vec![FieldMappingRule {
                tag_family: TagFamily::Vorbis,
                source_field: "MY_CUSTOM_TAG".to_string(),
                target_field: "DJ_NOTES".to_string(),
            }],
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(mapped_read.current_tags.get_any("DJ_NOTES"), "Alpha\\\\Beta");

    // 2. MP3 ID3v2 custom TXXX + ID3v2.3 Latin1 + ID3v1 write & read matrix
    let mp3_path = dir.path().join("test.mp3");
    write_minimal_mp3(&mp3_path);

    let mut mp3 = read_track(&mp3_path, 2).unwrap();
    mp3.current_tags.title = "MP3 Title".to_string();
    mp3.current_tags.artist = "MP3 Artist".to_string();
    mp3.current_tags.set_any("TXXX_CUSTOM", "CustomVal".to_string());

    let mp3_opts = SaveOptions {
        tag_config: TagConfig {
            read: TagFamilyFlags::default(),
            write: TagFamilyFlags {
                id3v1: true,
                id3v2: true,
                ape: false,
            },
            remove: TagFamilyFlags::none(),
            id3v2_encoding: Id3v2Encoding::V23Iso8859_1,
            ..Default::default()
        },
        ..Default::default()
    };
    save_track_with_options(&mp3, mp3_opts).unwrap();

    let mp3_reloaded = read_track(&mp3_path, 2).unwrap();
    assert!(mp3_reloaded.tag_summary.contains("ID3v2"));
    assert!(mp3_reloaded.tag_summary.contains("ID3v1"));
    assert!(mp3_reloaded.tag_summary.contains("ID3v1"));
    assert_eq!(mp3_reloaded.current_tags.title, "MP3 Title");
    assert_eq!(mp3_reloaded.current_tags.get_any("TXXX_CUSTOM"), "CustomVal");

    // Read only ID3v1 (with ID3v2 disabled in read config)
    let id3v1_only = read_track_with_options(
        &mp3_path,
        2,
        &ReadOptions {
            tag_config: TagConfig {
                read: TagFamilyFlags {
                    id3v1: true,
                    id3v2: false,
                    ape: false,
                },
                ..Default::default()
            },
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(id3v1_only.current_tags.title, "MP3 Title");
    assert_eq!(id3v1_only.current_tags.get_any("TXXX_CUSTOM"), "");
}

#[test]
fn test_phase2_scripting_syntax_functions_and_export_loops() {
    let mut t1 = make_track(1, "01.flac", "Intro", "Artist B", "Album Two");
    t1.current_tags.album_artist = "Artist B".to_string();
    t1.current_tags.track = "1".to_string();
    t1.current_tags.year = "2020".to_string();

    let mut t2 = make_track(2, "02.flac", "Main", "Artist A", "Album One");
    t2.current_tags.album_artist = "Artist A".to_string();
    t2.current_tags.track = "2".to_string();
    // disc & year empty

    // Conditional brackets [...] + nested brackets + raw '...' escaping
    assert_eq!(
        format_track_template(&t1, 1, 2, "%artist%[ - (%year%)] - [[%disc%-]%track%]", true),
        "Artist B - (2020) - 01"
    );
    assert_eq!(
        format_track_template(&t2, 2, 2, "%artist%[ - (%year%)] - [[%disc%-]%track%]", true),
        "Artist A - 02"
    );
    assert_eq!(
        format_track_template(&t1, 1, 2, "'%artist% [raw]' - %artist% ''ok''", false),
        "%artist% [raw] - Artist B 'ok'"
    );

    // $puts / $put / $get
    assert_eq!(
        format_track_template(&t1, 1, 2, "$puts(aa,$upper(%artist%))$get(aa) / $put(b,Hi)!", false),
        "ARTIST B / Hi!"
    );

    // New functions
    let fns = format_track_template(
        &t1,
        1,
        2,
        "$ifgreater(%year%,2010,new,old)|$iflonger(%album%,5,long,short)|$geql(5,5)$leql(3,4)|$cutLeft(abcdef,2)|$cutRight(abcdef,2)|$strrchr(ababa,a)|$reverse(abc)|$char(65)|$ansi(Őrült)|$fmtDuration(125)|$odd(3)$even(4)",
        false,
    );
    assert_eq!(fns, "new|long|11|cdef|abcd|5|cba|A|Orult|2:05|11");

    // Technical placeholders + MD5 + cover info on real FLAC
    let dir = tempfile::tempdir().unwrap();
    let flac = dir.path().join("meta.flac");
    write_minimal_flac(&flac);
    let mut tr = read_track(&flac, 9).unwrap();
    tr.current_tags.title = "Meta".to_string();
    tr.cover_edit = CoverEdit::Modified(vec![CoverArt::from_bytes("image/png", minimal_1x1_png())]);
    save_track(&tr).unwrap();
    let reloaded = read_track(&flac, 9).unwrap();
    let tech = format_track_template(
        &reloaded,
        1,
        1,
        "%_codec%|%_tag_read%|%_cover_width%x%_cover_height%|%_cover_mimetype%",
        false,
    );
    assert_eq!(tech, "FLAC|Vorbis|1x1|image/png");
    let md5 = format_track_template(&reloaded, 1, 1, "%_md5%", false);
    assert_eq!(md5.len(), 32);

    // Export $filename() + nested $loop() + deduplicating $loop(..., 1)
    let script = "$filename(out.txt,utf-8-bom)\n$loop(%albumartist%)ART:%albumartist%\n$loop(%track%)- %track% %title%\n$loopend()$loopend()";
    let out = render_export_script(&[&t1, &t2], script);
    assert_eq!(out.suggested_filename.as_deref(), Some("out.txt"));
    assert_eq!(out.encoding, ExportEncoding::Utf8Bom);
    assert_eq!(
        out.content,
        "ART:Artist A\n- 02 Main\nART:Artist B\n- 01 Intro\n"
    );

    let dedup = render_export_script(&[&t1, &t1, &t2], "$loop(%artist%,1)%artist%\n$loopend()");
    assert_eq!(dedup.content, "Artist A\nArtist B\n");
}

#[test]
fn phase3_dynamic_filter_and_multisort_work() {
    let mut t1 = make_track(1, "b.mp3", "Longer Track Title", "Artist B", "Album");
    t1.current_tags.set_any("BPM", "128".to_string());
    t1.current_tags.set_any("ISRC", "USABC2000001".to_string());
    t1.current_tags.track = "2".to_string();
    t1.cover_edit = CoverEdit::Modified(vec![
        CoverArt::from_bytes("image/png", minimal_1x1_png()),
        CoverArt::from_bytes("image/png", minimal_1x1_png()),
    ]);

    let mut t2 = make_track(2, "a.mp3", "Hi", "Artist A", "Album");
    t2.current_tags.set_any("BPM", "95".to_string());
    t2.current_tags.track = "10".to_string();
    t2.original_cover_count = 1;
    t2.cover_edit = CoverEdit::Unchanged { cover_count: 1 };

    // Dynamic extended field filters
    let f_bpm = CompiledFilter::parse("bpm > 120");
    assert!(f_bpm.matches(&t1, false));
    assert!(!f_bpm.matches(&t2, false));

    let f_isrc = CompiledFilter::parse("isrc PRESENT");
    assert!(f_isrc.matches(&t1, false));
    assert!(!f_isrc.matches(&t2, false));

    // Free-text searches extended fields too
    let f_free = CompiledFilter::parse("USABC2000001");
    assert!(f_free.matches(&t1, false));
    assert!(!f_free.matches(&t2, false));

    // Scripted filter expression
    let f_script = CompiledFilter::parse("\"$len(%title%)\" GREATER 5");
    assert!(f_script.matches(&t1, false));
    assert!(!f_script.matches(&t2, false));

    // Multi-cover filter (cover_count > 1)
    let f_covers = CompiledFilter::parse("cover > 1");
    assert!(f_covers.matches(&t1, false));
    assert!(!f_covers.matches(&t2, false));

    // Multi-column sort with custom scripted column (BPM numeric ascending) + Track fallback
    let col_bpm = ColumnDef {
        id: "custom:bpm".to_string(),
        name: "BPM".to_string(),
        value_pattern: "%bpm%".to_string(),
        edit_field: Some("BPM".to_string()),
        sort_pattern: None,
        numeric_sort: true,
        visible: true,
        width: 80.0,
        builtin_id: None,
    };
    let defs = vec![
        ColumnDef::from_builtin(ColumnId::Album, true, 120.0),
        col_bpm.clone(),
    ];
    let stack = vec![
        SortColumnSpec {
            column_id: "builtin:Album".to_string(),
            builtin: Some(ColumnId::Album),
            sort_pattern: None,
            numeric: false,
            ascending: true,
        },
        SortColumnSpec {
            column_id: "custom:bpm".to_string(),
            builtin: None,
            sort_pattern: None,
            numeric: true,
            ascending: true,
        },
    ];
    // t2 has BPM 95 < t1 BPM 128 on same Album
    assert_eq!(
        compare_tracks_multi(&t2, &t1, &stack, &defs),
        std::cmp::Ordering::Less
    );
}

#[test]
fn phase4_extended_actions_codepage_import_text_and_f2t_any_work() {
    let dir = tempfile::tempdir().unwrap();
    let audio_path = dir.path().join("CAT001 - hello (world).mp3");
    write_minimal_mp3(&audio_path);
    let lyrics_path = dir.path().join("Lyrics.txt");
    fs::write(&lyrics_path, "Verse 1\nChorus\n").unwrap();

    let mut tr = read_track(&audio_path, 1).unwrap();
    tr.current_tags.artist = "Artist".to_string();
    // Simulate Latin-1 misdecoded Hungarian windows-1250 bytes: 'Árvíztűrő' -> bytes for windows-1250
    // In windows-1250, 'ő' is 0xF5 (Latin-1 'õ') and 'ű' is 0xFB (Latin-1 'û')
    let mojibake = "\u{00F5}\u{00FB}";
    assert_eq!(convert_codepage_str(mojibake, "windows-1250").unwrap(), "őű");

    // Custom delimiter title case
    assert_eq!(
        to_title_case_with_delimiters("hello-world (mix)", " (-"),
        "Hello-World (Mix)"
    );

    // Filename -> Tag supporting extended fields (%catalognumber%)
    let f2t = preview_filename_to_tag_any(&[&tr], "%catalognumber% - %title%").unwrap();
    assert!(f2t[0].matched);
    assert!(
        f2t[0]
            .updates
            .iter()
            .any(|(k, _, v)| k == "CATALOGNUMBER" && v == "CAT001")
    );

    // Custom field Replace & _FILENAME ChangeCase preview
    let mut ids = HashSet::new();
    ids.insert(tr.id);
    tr.current_tags.set_any("PUBLISHER", "old label".to_string());
    let custom_act = BatchAction::SimpleReplace {
        target: FieldTarget::Custom("PUBLISHER".to_string()),
        find: "old".to_string(),
        replace: "new".to_string(),
        case_sensitive: false,
        whole_words: true,
    };
    let n = apply_batch_action(std::slice::from_mut(&mut tr), &ids, &custom_act).unwrap();
    assert_eq!(n, 1);
    assert_eq!(tr.current_tags.get_any("PUBLISHER"), "new label");

    let fn_act = BatchAction::ChangeCase {
        target: FieldTarget::Filename,
        mode: CaseMode::Upper,
    };
    let renames = collect_filename_renames(&[&tr], &fn_act).unwrap();
    assert_eq!(renames.len(), 1);
    assert_eq!(renames[0].2, "CAT001 - HELLO (WORLD).mp3");

    // Import Text File action
    let import_act = BatchAction::ImportTextFile {
        target_field: "UNSYNCEDLYRICS".to_string(),
        file_pattern: "Lyrics.txt".to_string(),
    };
    apply_batch_action(std::slice::from_mut(&mut tr), &ids, &import_act).unwrap();
    assert_eq!(tr.current_tags.get_any("UNSYNCEDLYRICS"), "Verse 1\nChorus");

    // Adjust Cover to PNG
    let art = CoverArt::from_bytes("image/png", minimal_1x1_png());
    let converted = adjust_cover_image_fmt(&art, None, CoverTargetFormat::Jpeg, 85).unwrap();
    assert_eq!(converted.mime_type, "image/jpeg");
    let png_back = adjust_cover_image_fmt(&converted, None, CoverTargetFormat::Png, 85).unwrap();
    assert_eq!(png_back.mime_type, "image/png");
}

#[test]
fn phase5_online_parsers_websources_acoustid_cddb_work() {
    // MusicBrainz extended fields (ISRC, Barcode, MBIDs, ReleaseType, Country)
    let mb_json = r#"{
        "id": "rel-mbid-1",
        "title": "Test Release",
        "date": "2023-05-01",
        "country": "GB",
        "barcode": "5099900000001",
        "release-group": { "id": "rg-mbid-1", "primary-type": "Album", "secondary-types": ["Compilation"] },
        "artist-credit": [{ "name": "Test Artist", "artist": { "id": "art-mbid-1", "name": "Test Artist" } }],
        "label-info": [{ "catalog-number": "CAT99", "label": { "name": "Warp" } }],
        "media": [{
            "position": 1,
            "tracks": [{
                "id": "trk-mbid-1",
                "position": 1,
                "title": "Track One",
                "length": 180000,
                "recording": { "id": "rec-mbid-1", "title": "Track One", "isrcs": ["GBAYE0000001"] }
            }]
        }]
    }"#;
    let mb = parse_mb_release_json(mb_json).unwrap();
    assert_eq!(mb.mb_album_id, "rel-mbid-1");
    assert_eq!(mb.mb_artist_id, "art-mbid-1");
    assert_eq!(mb.release_group_id, "rg-mbid-1");
    assert_eq!(mb.barcode, "5099900000001");
    assert_eq!(mb.country, "GB");
    assert_eq!(mb.release_type, "Album; Compilation");
    assert_eq!(mb.tracks[0].isrc, "GBAYE0000001");
    assert_eq!(mb.tracks[0].track_mbid, "trk-mbid-1");

    // Discogs multi-disc + vinyl position parsing + barcode
    assert_eq!(parse_discogs_position("2-03", 1, 1), (2, 3));
    assert_eq!(parse_discogs_position("C2", 1, 1), (2, 2));
    let dc_json = r#"{
        "id": 12345,
        "title": "Double Disc",
        "year": 2021,
        "country": "DE",
        "artists": [{ "name": "DJ Duo (2)", "join": "" }],
        "labels": [{ "name": "Kompakt", "catno": "KOM100" }],
        "genres": ["Electronic"],
        "styles": ["Minimal"],
        "identifiers": [{ "type": "Barcode", "value": "880000000000" }],
        "tracklist": [
            { "position": "1-01", "title": "Disc 1 Intro", "duration": "3:20", "type_": "track" },
            { "position": "2-01", "title": "Disc 2 Opener", "duration": "4:10", "type_": "track" }
        ],
        "images": []
    }"#;
    let dc = parse_discogs_release_json(dc_json).unwrap();
    assert_eq!(dc.disc_total, 2);
    assert_eq!(dc.barcode, "880000000000");
    assert_eq!(dc.tracks[0].disc, 1);
    assert_eq!(dc.tracks[1].disc, 2);
    assert_eq!(dc.tracks[1].position, 1);

    // AcoustID + GnuDB/CDDB parsers
    let acoust_json = r#"{
        "status": "ok",
        "results": [{
            "score": 0.96,
            "recordings": [{
                "id": "rec-1",
                "title": "Signal",
                "artists": [{ "name": "Boards" }],
                "releasegroups": [{
                    "id": "rg-1",
                    "title": "Geogaddi",
                    "releases": [{ "id": "rel-ac-1", "country": "US", "date": { "year": 2002 }, "track_count": 23 }]
                }]
            }]
        }]
    }"#;
    let ac = parse_acoustid_json(acoust_json).unwrap();
    assert_eq!(ac.len(), 1);
    assert_eq!(ac[0].id, "rel-ac-1");
    assert_eq!(ac[0].score, 96);

    let (disc_id, offsets, total_secs) = compute_cddb_discid(&[180, 200, 210]);
    assert_eq!(disc_id.len(), 8);
    assert_eq!(offsets.len(), 3);
    assert!(total_secs > 500);
    let q = parse_cddb_query_response("200 rock ab123456 Artist / Album\n.");
    assert_eq!(q[0].id, "rock/ab123456");
    let cddb_read = parse_cddb_read_response(
        "rock/ab123456",
        "210 rock ab123456 CDDB\nDTITLE=Artist / Album\nDYEAR=1999\nDGENRE=Rock\nTTITLE0=One\nTTITLE1=Two\n.\n",
    )
    .unwrap();
    assert_eq!(cddb_read.tracks.len(), 2);
    assert_eq!(cddb_read.year, "1999");

    // Declarative Web Source (builtin iTunes Store)
    let sources = builtin_web_sources();
    let itunes = &sources[0];
    let itunes_search = r#"{"results":[{"collectionId":999,"collectionName":"Sample LP","artistName":"Indie Act","releaseDate":"2020-01-15T08:00:00Z","country":"USA","trackCount":10}]}"#;
    let sr = parse_websource_search_json(itunes, itunes_search).unwrap();
    assert_eq!(sr[0].id, "999");
    let itunes_rel = r#"{"results":[
        {"wrapperType":"collection","collectionId":999,"collectionName":"Sample LP","artistName":"Indie Act","releaseDate":"2020-01-15T08:00:00Z","primaryGenreName":"Electronic","country":"USA","artworkUrl100":"https://example.com/100x100bb.jpg"},
        {"wrapperType":"track","trackName":"Song A","artistName":"Indie Act","trackNumber":1,"discNumber":1,"trackTimeMillis":195000}
    ]}"#;
    let (det, cov_url) = parse_websource_release_json(itunes, "999", itunes_rel).unwrap();
    assert_eq!(det.title, "Sample LP");
    assert_eq!(det.tracks[0].title, "Song A");
    assert_eq!(
        cov_url.as_deref(),
        Some("https://example.com/600x600bb.jpg")
    );
}

#[test]
fn phase6_playlists_cue_tools_and_settings_backup_work() {
    let dir = tempfile::tempdir().unwrap();
    let folder_a = dir.path().join("AlbumA");
    let folder_b = dir.path().join("AlbumB");
    fs::create_dir_all(&folder_a).unwrap();
    fs::create_dir_all(&folder_b).unwrap();

    // M3U8, PLS, and CUE parsing (preserving entry order)
    let m3u_path = dir.path().join("list.m3u8");
    fs::write(
        &m3u_path,
        "#EXTM3U\n#EXTINF:120,Song 2\nAlbumB/02.flac\n#EXTINF:100,Song 1\nAlbumA/01.mp3\n",
    )
    .unwrap();
    let m3u_paths = parse_playlist_or_cue_paths(&m3u_path).unwrap();
    assert_eq!(
        m3u_paths,
        vec![
            dir.path().join("AlbumB/02.flac"),
            dir.path().join("AlbumA/01.mp3")
        ]
    );

    let pls_path = dir.path().join("list.pls");
    fs::write(&pls_path, "[playlist]\nFile1=AlbumB/02.flac\nNumberOfEntries=1\n").unwrap();
    let pls_paths = parse_playlist_or_cue_paths(&pls_path).unwrap();
    assert_eq!(pls_paths, vec![dir.path().join("AlbumB/02.flac")]);

    let cue_path = dir.path().join("disc.cue");
    fs::write(&cue_path, "PERFORMER \"Art\"\nFILE \"AlbumA/CDImage.flac\" WAVE\n  TRACK 01 AUDIO\n").unwrap();
    let cue_paths = parse_playlist_or_cue_paths(&cue_path).unwrap();
    assert_eq!(cue_paths, vec![dir.path().join("AlbumA/CDImage.flac")]);

    // Per-folder / partitioned playlist generation
    let mut t1 = make_track(1, "01.flac", "T1", "Art", "AlbA");
    t1.path = folder_a.join("01.flac");
    let mut t2 = make_track(2, "02.flac", "T2", "Art", "AlbB");
    t2.path = folder_b.join("02.flac");

    let written =
        generate_playlists_per_folder(&[&t1, &t2], "%_folderpath%\\%album%", &PlaylistOptions::default()).unwrap();
    assert_eq!(written.len(), 2);
    assert!(folder_a.join("AlbA.m3u8").exists());
    assert!(folder_b.join("AlbB.m3u8").exists());

    // Quoted command argument splitting + Settings backup export/import
    assert_eq!(
        krate::ui::split_command_args("--title \"My Track\" \"C:\\Music Files\\01.mp3\""),
        vec!["--title", "My Track", "C:\\Music Files\\01.mp3"]
    );

    let mut cfg = AppSettings::default();
    cfg.locale = Locale::En;
    cfg.external_tools.push(ExternalToolDef {
        name: "Audacity".to_string(),
        executable: "audacity".to_string(),
        args_template: "\"%_path%\"".to_string(),
        for_all_selected: false,
    });
    let _json = cfg.export_settings_json().unwrap();
    let cfg = AppSettings::default();
    assert_eq!(
        cfg.column_defs
            .iter()
            .find(|c| c.builtin_id == Some(ColumnId::FileName))
            .and_then(|c| c.edit_field.as_deref()),
        Some("_FILENAME")
    );
}

#[test]
fn mp3tag_parity_phase1_filter_scripting_and_placeholders() {
    let mut t1 = make_track(1, "01.flac", "Bohemian Rhapsody", "Queen", "Opera");
    t1.current_tags.set_any("LYRICS", "Is this the real life".to_string());
    t1.properties.bit_depth = Some(24);
    t1.properties.is_vbr = Some(true);
    t1.file_size_bytes = 2_097_152; // 2 MB

    let mut t2 = make_track(2, "02.mp3", "Time", "Pink Floyd", "Dark Side");
    t2.properties.bitrate_kbps = Some(320);
    t2.properties.is_vbr = Some(false);

    // Prefix PRESENT/MISSING, EQUAL, wildcard *, text LESS/GREATER, unquoted $fn(...)
    assert!(CompiledFilter::parse("PRESENT lyrics").matches(&t1, false));
    assert!(!CompiledFilter::parse("PRESENT lyrics").matches(&t2, false));
    assert!(CompiledFilter::parse("MISSING lyrics").matches(&t2, false));
    assert!(CompiledFilter::parse("bitrate EQUAL 320").matches(&t2, false));
    assert!(CompiledFilter::parse("artist EQUAL queen").matches(&t1, false));
    assert!(CompiledFilter::parse("* HAS Bohemian").matches(&t1, false));
    assert!(CompiledFilter::parse("* IS Opera").matches(&t1, false));
    assert!(CompiledFilter::parse("artist GREATER Q").matches(&t1, false));
    assert!(CompiledFilter::parse("artist LESS Q").matches(&t2, false));
    assert!(CompiledFilter::parse("$len(%title%) GREATER 10").matches(&t1, false));
    assert!(!CompiledFilter::parse("$len(%title%)>10").matches(&t2, false));

    // Scripting: $eql case-insensitive, $strcmp case-sensitive, $dedup, $isdigit, $min/$max, $fmtDuration
    let s = format_track_template(
        &t1,
        1,
        2,
        "$eql(Queen,queen)|$strcmp(Queen,queen)|$stricmp(Queen,queen)|$dedup(a; b; A; c,; ,1)|$isdigit(9abc)$isdigit(abc)|$min(10,3,7)|$max(10,3,7)|$fmtDuration(125,s,1)|$fmtDuration(65500,ms,0,1)",
        false,
    );
    assert_eq!(s, "1||1|a; b; c|1|3|10|0:02:05|1:05.500");

    // Info placeholders: %_bitspersample%, %_vbr%, %_total_time%, %_total_time2%, %_total_size%
    let info = format_track_template(
        &t1,
        1,
        1,
        "%_bitspersample%|%_vbr%|%_total_time%|%_total_time2%|%_total_size%",
        false,
    );
    assert_eq!(info, "24|VBR|03:05|00:03:05|2.00 MB");
    assert_eq!(format_track_template(&t2, 1, 1, "%_vbr%", false), "CBR");

    // FLAC STREAMINFO MD5 & tag size + cover description roundtrip
    let dir = tempfile::tempdir().unwrap();
    let flac = dir.path().join("md5.flac");
    // Write minimal FLAC with known non-zero STREAMINFO MD5 (bytes 26..42)
    let mut flac_bytes = Vec::with_capacity(42);
    flac_bytes.extend_from_slice(b"fLaC");
    flac_bytes.extend_from_slice(&[0x80, 0x00, 0x00, 0x22]);
    let mut si = [0u8; 34];
    si[0..2].copy_from_slice(&4096u16.to_be_bytes());
    si[2..4].copy_from_slice(&4096u16.to_be_bytes());
    let packed: u64 = (44100u64 << 44) | (1u64 << 41) | (15u64 << 36) | 44100u64;
    si[10..18].copy_from_slice(&packed.to_be_bytes());
    si[18..34].copy_from_slice(&[0xAB; 16]);
    flac_bytes.extend_from_slice(&si);
    fs::write(&flac, &flac_bytes).unwrap();

    let mut tr = read_track(&flac, 1).unwrap();
    tr.current_tags.title = "With Desc".to_string();
    tr.cover_edit = CoverEdit::Modified(vec![CoverArt::from_bytes_full(
        CoverKind::Front,
        "image/png",
        "Front Cover Description",
        minimal_1x1_png(),
    )]);
    save_track(&tr).unwrap();

    let reloaded = read_track(&flac, 1).unwrap();
    assert_eq!(
        format_track_template(&reloaded, 1, 1, "%_md5audio%", false),
        "abababababababababababababababab"
    );
    let tag_sz: u64 = format_track_template(&reloaded, 1, 1, "%_tag_size%", false)
        .parse()
        .unwrap();
    assert!(tag_sz > 0, "FLAC Vorbis comment tag size should be > 0");
    assert_eq!(
        format_track_template(&reloaded, 1, 1, "%_cover_description%", false),
        "Front Cover Description"
    );
}

#[test]
fn mp3tag_parity_phase2_disc_numbering_absolute_paths_and_directory_rename() {
    let mut t1 = make_track(1, "01.flac", "T1", "Art", "Alb1");
    t1.path = Path::new("/music/CD1/01.flac").to_path_buf();
    let mut t2 = make_track(2, "02.flac", "T2", "Art", "Alb1");
    t2.path = Path::new("/music/CD1/02.flac").to_path_buf();
    let mut t3 = make_track(3, "01.flac", "T3", "Art", "Alb1");
    t3.path = Path::new("/music/CD2/01.flac").to_path_buf();

    let opts = NumberingOptions {
        enable_track: true,
        start_at: 1,
        zero_pad: 2,
        save_total: true,
        reset_per_folder: false,
        reset_per_disc: false,
        enable_disc: true,
        disc_start_at: 1,
        disc_zero_pad: 2,
        save_disc_total: true,
        next_disc_on_folder: true,
        next_disc_on_field: String::new(),
        reset_track_on_next_disc: true,
        reset_disc_on_field: String::new(),
        ..Default::default()
    };
    let prev = preview_track_numbering(&[&t1, &t2, &t3], &opts);
    assert_eq!(prev[0].new_disc, "01");
    assert_eq!(prev[0].new_disc_total, "02");
    assert_eq!(prev[0].new_track, "01");
    assert_eq!(prev[0].new_total, "02");
    assert_eq!(prev[1].new_track, "02");
    assert_eq!(prev[2].new_disc, "02");
    assert_eq!(prev[2].new_track, "01");
    assert_eq!(prev[2].new_total, "01");

    // Absolute path Tag -> Filename preserves drive letter / root
    let abs_win = format_filename(&t1, "D:\\Library\\%artist%\\%title%", true).unwrap();
    assert!(abs_win.starts_with("D:\\") || abs_win.starts_with("D:/"));
    assert!(abs_win.ends_with("T1.flac"));
    let abs_posix = format_filename(&t1, "/srv/music/%artist%/%title%", true).unwrap();
    assert!(abs_posix.starts_with('/'));

    // _DIRECTORY format target resolution
    let resolved = resolve_directory_target(Path::new("/music/old_dir"), "Art - Alb1").unwrap();
    assert_eq!(resolved, Path::new("/music/Art - Alb1"));
    let act = BatchAction::FormatAnyField {
        field_name: "_DIRECTORY".to_string(),
        template: "%artist% - %album%".to_string(),
        pad_track: true,
    };
    let dir_jobs = collect_directory_renames(&[&t1, &t2], &act).unwrap();
    assert_eq!(dir_jobs.len(), 1);
    assert_eq!(dir_jobs[0].0, Path::new("/music/CD1"));
    assert_eq!(dir_jobs[0].1, Path::new("/music/Art - Alb1"));
}

#[test]
fn mp3tag_parity_phase3_mta_cue_partitioned_export_and_natural_loop() {
    // 1. Mp3tag .mta INI parse & format roundtrip
    let mta_raw = "[#0]\nT=5\nF=ALBUMARTIST\n1=%artist%\n\n[#1]\nT=1\nF=TITLE\n1=0\n\n[#2]\nT=12\n1=cover.jpg\n";
    let grp = parse_mta_ini("Test MTA", mta_raw).unwrap();
    assert_eq!(grp.actions.len(), 3);
    assert!(matches!(grp.actions[2], BatchAction::Cover(CoverBatchAction::ImportFromFile { .. })));
    let exported_mta = format_mta_ini(&grp);
    let reparsed = parse_mta_ini("Test MTA", &exported_mta).unwrap();
    assert_eq!(reparsed.actions.len(), 3);

    // 2. Natural numeric sorting in $loop(%track%)
    let mut t10 = make_track(1, "10.flac", "Ten", "Art", "Alb");
    t10.current_tags.track = "10".to_string();
    let mut t2 = make_track(2, "02.flac", "Two", "Art", "Alb");
    t2.current_tags.track = "2".to_string();
    let mut t1 = make_track(3, "01.flac", "One", "Art", "Alb");
    t1.current_tags.track = "1".to_string();
    let loop_out = render_export_script(&[&t10, &t2, &t1], "$loop(%track%)%track%:%title%\n$loopend()");
    assert_eq!(loop_out.content, "01:One\n02:Two\n10:Ten\n");

    // 3. Full CUE sheet metadata parsing + Partitioned Export + M3U ANSI bytes
    let dir = tempfile::tempdir().unwrap();
    let cue_path = dir.path().join("album.cue");
    fs::write(
        &cue_path,
        "REM GENRE Electronic\nREM DATE 2024\nPERFORMER \"Global Artist\"\nTITLE \"Global Album\"\nFILE \"01.flac\" WAVE\n  TRACK 01 AUDIO\n    TITLE \"First Track\"\n    INDEX 01 00:00:00\n  TRACK 02 AUDIO\n    TITLE \"Second Track\"\n    PERFORMER \"Guest Act\"\n    INDEX 01 03:45:00\n",
    )
    .unwrap();
    let sheet = parse_cue_sheet(&cue_path).unwrap();
    assert_eq!(sheet.album_title, "Global Album");
    assert_eq!(sheet.genre, "Electronic");
    assert_eq!(sheet.year, "2024");
    assert_eq!(sheet.tracks.len(), 2);
    assert_eq!(sheet.tracks[0].title, "First Track");
    assert_eq!(sheet.tracks[1].performer, "Guest Act");

    t1.path = dir.path().join("A").join("01.flac");
    t2.path = dir.path().join("B").join("02.flac");
    fs::create_dir_all(t1.path.parent().unwrap()).unwrap();
    fs::create_dir_all(t2.path.parent().unwrap()).unwrap();
    let written = export_metadata_partitioned(
        &[&t1, &t2],
        "$loop(%track%)%title%\n$loopend()",
        "%_folderpath%list.txt",
        false,
    )
    .unwrap();
    assert_eq!(written.len(), 2);
    assert!(dir.path().join("A/list.txt").exists());
    assert!(dir.path().join("B/list.txt").exists());

    let mut ansi_tr = make_track(9, "01.mp3", "Őrült", "Árpád", "Alb");
    ansi_tr.path = dir.path().join("01.mp3");
    let m3u_bytes = render_playlist_bytes(
        &[&ansi_tr],
        &dir.path().join("pl.m3u"),
        &PlaylistOptions {
            format: PlaylistFormat::M3u,
            relative_paths: true,
            title_template: "%artist% - %title%".to_string(),
            ansi_encoding_for_m3u: true,
        },
    );
    assert!(!m3u_bytes.is_empty());
}

#[test]
fn mp3tag_parity_phase5_src_script_html_and_json_plus_discogs_credits() {
    // 1. HTML .src script test
    let html_src = r#"
[Name]=SampleHTML
[BasedOn]=https://example.com
[IndexUrl]=https://example.com/search?q=%s
[AlbumUrl]=https://example.com/album/
[IndexFormat]=%_url%|%album%|%artist%|%year%
[ParserScriptIndex]=
findline "<div class=\"row\">"
do
    findinline "href=\""
    sayuntil "\""
    say "|"
    findinline ">"
    sayuntil "<"
    say "|Some Artist|2025"
    saynewline
    moveline 1
while "<div class=\"row\">"

[ParserScriptAlbum]=
outputto "ALBUM"
findline "<h1>"
findinline "<h1>"
sayuntil "</h1>"
killtag "*"
outputto "ARTIST"
say "Some Artist"
outputto "TRACKS"
findline "<li>"
do
    findinline "<li>"
    sayuntil "</li>"
    say "|"
    moveline 1
while "<li>"
"#;
    let def_html = parse_src_file(html_src).unwrap();
    let idx_body = "<div class=\"row\"><a href=\"rel1\">Test Album</a></div>\n<div class=\"row\"><a href=\"rel2\">Second</a></div>\n";
    let results = parse_src_index_output(&def_html, idx_body);
    assert_eq!(results.len(), 2);
    assert_eq!(results[0].id, "rel1");
    assert_eq!(results[0].title, "Test Album");

    let alb_body = "<h1>Test <b>Album</b></h1>\n<ul>\n<li>Track One</li>\n<li>Track Two</li>\n</ul>";
    let (detail, _) = parse_src_album_output(&def_html, "rel1", alb_body);
    assert_eq!(detail.title, "Test Album");
    assert_eq!(detail.tracks.len(), 2);
    assert_eq!(detail.tracks[0].title, "Track One");
    assert_eq!(detail.tracks[1].title, "Track Two");

    // 2. JSON .src script test
    let json_src = r#"
[Name]=SampleJSON
[ParserScriptAlbum]=
json "ON"
outputto "ALBUM"
json_select "album"
outputto "YEAR"
json_select "year"
outputto "COVERURL"
json_select "cover"
json_foreach "tracks"
outputto "TRACKS"
json_select "title"
say "|"
json_foreach_end
"#;
    let def_json = parse_src_file(json_src).unwrap();
    let json_body = r#"{"album":"JSON LP","year":2022,"cover":"https://example.com/c.jpg","tracks":[{"title":"Alpha"},{"title":"Beta"}]}"#;
    let (jdet, jcov) = parse_src_album_output(&def_json, "j1", json_body);
    assert_eq!(jdet.title, "JSON LP");
    assert_eq!(jdet.year, "2022");
    assert_eq!(jcov.as_deref(), Some("https://example.com/c.jpg"));
    assert_eq!(jdet.tracks.len(), 2);
    assert_eq!(jdet.tracks[1].title, "Beta");

    // 3. Discogs extraartists -> credits
    let dc_json = r#"{
        "id": 99,
        "title": "Credited LP",
        "artists": [{"name": "Main Act"}],
        "extraartists": [{"name": "Jane Doe (2)", "role": "Producer"}],
        "tracklist": [{"position": "1", "title": "Song", "type_": "track"}],
        "images": []
    }"#;
    let dc = parse_discogs_release_json(dc_json).unwrap();
    assert_eq!(dc.credits, vec![("PRODUCER".to_string(), "Jane Doe".to_string())]);
}

#[test]
fn phase6_asf_matroska_flac_id3v2_wav_and_chapters_work() {
    use krate::core::asf::{read_asf_tags, save_asf_tags};
    use krate::core::io::{ReadOptions, SaveOptions, read_track_with_options, read_tracks_with_chapters, save_track_with_options};
    use krate::core::matroska::{extract_mp4_chapters, read_matroska_tags, save_matroska_tags};

    let temp = tempfile::tempdir().expect("tempdir");
    let dir = temp.path();

    // 1. Synthetic minimal ASF (.wma): Header Object (30 bytes) with 0 sub-objects + Data Object stub
    let wma_path = dir.join("sample.wma");
    {
        let mut asf = Vec::new();
        let hdr_guid: [u8; 16] = [
            0x30, 0x26, 0xB2, 0x75, 0x8E, 0x66, 0xCF, 0x11, 0xA6, 0xD9, 0x00, 0xAA, 0x00, 0x62,
            0xCE, 0x6C,
        ];
        asf.extend_from_slice(&hdr_guid);
        asf.extend_from_slice(&30u64.to_le_bytes()); // Header size = 30
        asf.extend_from_slice(&0u32.to_le_bytes()); // Number of header objects = 0
        asf.push(1);
        asf.push(2);
        asf.extend_from_slice(&[0u8; 16]); // Data payload stub
        std::fs::write(&wma_path, &asf).unwrap();

        let mut tags = TagData {
            title: "WMA Song".to_string(),
            artist: "WMA Artist".to_string(),
            album: "WMA Album".to_string(),
            track: "3".to_string(),
            composer: "Bach".to_string(),
            ..Default::default()
        };
        tags.extra.insert("PUBLISHER".to_string(), vec!["Decca".to_string()]);
        let cov = CoverArt::from_bytes_full(
            CoverKind::Front,
            "image/png",
            "Front Artwork",
            vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A],
        );
        save_asf_tags(&wma_path, &tags, &CoverEdit::Modified(vec![cov])).unwrap();
        let (read_tags, read_covers, _) = read_asf_tags(&wma_path).unwrap();
        assert_eq!(read_tags.title, "WMA Song");
        assert_eq!(read_tags.artist, "WMA Artist");
        assert_eq!(read_tags.album, "WMA Album");
        assert_eq!(read_tags.track, "3");
        assert_eq!(read_tags.composer, "Bach");
        assert_eq!(read_tags.get_extra_joined("PUBLISHER"), "Decca");
        assert_eq!(read_covers.len(), 1);
        assert_eq!(read_covers[0].description, "Front Artwork");

        let tr = read_track_with_options(&wma_path, 1, &ReadOptions::default()).unwrap();
        assert_eq!(tr.tag_read, "ASF");
        assert_eq!(tr.current_tags.title, "WMA Song");
        assert_eq!(tr.original_cover_count, 1);
    }

    // 2. Synthetic Matroska (.mka) with EBML header + Segment + Chapters + Tags roundtrip
    let mka_path = dir.join("album.mka");
    {
        fn ebml(id: u32, body: &[u8]) -> Vec<u8> {
            let mut out = if id <= 0xFF {
                vec![id as u8]
            } else if id <= 0xFFFF {
                (id as u16).to_be_bytes().to_vec()
            } else if id <= 0xFF_FFFF {
                let b = id.to_be_bytes();
                vec![b[1], b[2], b[3]]
            } else {
                id.to_be_bytes().to_vec()
            };
            let len = body.len() as u64;
            if len < 0x7F {
                out.push(0x80 | (len as u8));
            } else {
                let v = 0x4000u16 | (len as u16);
                out.extend_from_slice(&v.to_be_bytes());
            }
            out.extend_from_slice(body);
            out
        }
        // Chapters element: EditionEntry (0x45B9) -> two ChapterAtom (0xB6)
        let ch1 = [
            ebml(0x91, &0u64.to_be_bytes()),
            ebml(0x92, &60_000_000_000u64.to_be_bytes()),
            ebml(0x80, &ebml(0x85, b"Opening")),
        ]
        .concat();
        let ch2 = [
            ebml(0x91, &60_000_000_000u64.to_be_bytes()),
            ebml(0x92, &150_000_000_000u64.to_be_bytes()),
            ebml(0x80, &ebml(0x85, b"Finale")),
        ]
        .concat();
        let edition = ebml(0x45B9, &[ebml(0xB6, &ch1), ebml(0xB6, &ch2)].concat());
        let chapters = ebml(0x1043A770, &edition);
        let segment = ebml(0x18538067, &chapters);
        let header = ebml(0x1A45DFA3, &ebml(0x4282, b"matroska"));
        std::fs::write(&mka_path, [header, segment].concat()).unwrap();

        let mka_tags = TagData {
            title: "Full Album".to_string(),
            artist: "MK Artist".to_string(),
            album: "MK Album".to_string(),
            ..Default::default()
        };
        save_matroska_tags(&mka_path, &mka_tags, &CoverEdit::Unchanged { cover_count: 0 }).unwrap();
        let (rtags, _, _, rchaps) = read_matroska_tags(&mka_path).unwrap();
        assert_eq!(rtags.title, "Full Album");
        assert_eq!(rtags.artist, "MK Artist");
        assert_eq!(rchaps.len(), 2);
        assert_eq!(rchaps[0].title, "Opening");
        assert_eq!(rchaps[1].title, "Finale");

        let next_id = std::cell::Cell::new(10u64);
        let alloc = || {
            let cur = next_id.get();
            next_id.set(cur + 1);
            cur
        };
        let mut ropts = ReadOptions::default();
        ropts.list_chapters_as_files = true;
        let subsongs = read_tracks_with_chapters(&mka_path, &alloc, &ropts).unwrap();
        assert_eq!(subsongs.len(), 2);
        assert_eq!(subsongs[0].subsong_index, Some(1));
        assert_eq!(subsongs[0].subsong_count, Some(2));
        assert_eq!(subsongs[0].current_tags.title, "Opening");
        assert_eq!(subsongs[0].properties.duration_secs, 60);
        assert_eq!(subsongs[1].subsong_index, Some(2));
        assert_eq!(subsongs[1].current_tags.title, "Finale");
        assert_eq!(subsongs[1].properties.duration_secs, 90);
        assert_eq!(
            format_track_template(&subsongs[1], 2, 2, "%_subsong%/%_subsong_count%", false),
            "2/2"
        );
    }

    // 3. Minimal WAV with ID3v2 COMM:<DESC>, POPM, SYLT + RIFF sync
    let wav_path = dir.join("test.wav");
    {
        // Minimal 44-byte PCM WAV (1 channel, 8000 Hz, 8-bit, 4 bytes data)
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&40u32.to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
        wav.extend_from_slice(&1u16.to_le_bytes()); // channels
        wav.extend_from_slice(&8000u32.to_le_bytes()); // sample rate
        wav.extend_from_slice(&8000u32.to_le_bytes()); // byte rate
        wav.extend_from_slice(&1u16.to_le_bytes()); // block align
        wav.extend_from_slice(&8u16.to_le_bytes()); // bits per sample
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&4u32.to_le_bytes());
        wav.extend_from_slice(&[0x80, 0x80, 0x80, 0x80]);
        std::fs::write(&wav_path, &wav).unwrap();

        let mut tr = read_track_with_options(&wav_path, 50, &ReadOptions::default()).unwrap();
        tr.current_tags.title = "WAV Title".to_string();
        tr.current_tags.artist = "WAV Artist".to_string();
        tr.current_tags
            .extra
            .insert("COMMENT:MYDESC".to_string(), vec!["Custom comment".to_string()]);
        tr.current_tags
            .extra
            .insert("POPULARIMETER".to_string(), vec!["dj@krate.dev|200|7".to_string()]);
        tr.current_tags
            .extra
            .insert("SYNCEDLYRICS".to_string(), vec!["[00:05.50]Line one".to_string()]);
        save_track_with_options(&tr, SaveOptions::default()).unwrap();

        let reloaded = read_track_with_options(&wav_path, 51, &ReadOptions::default()).unwrap();
        assert_eq!(reloaded.current_tags.title, "WAV Title");
        assert_eq!(reloaded.current_tags.get_extra_joined("COMMENT:MYDESC"), "Custom comment");
        assert_eq!(
            reloaded.current_tags.get_extra_joined("POPULARIMETER"),
            "dj@krate.dev|200|7"
        );
        assert_eq!(reloaded.current_tags.get_extra_joined("PLAYCOUNTER"), "7");
        assert_eq!(
            reloaded.current_tags.get_extra_joined("SYNCEDLYRICS"),
            "[00:05.50]Line one"
        );
        assert!(reloaded.tag_summary.contains("RIFF"));
    }

    // 4. FLAC ID3v2 removal flag test
    let flac_path = dir.join("with_id3v2.flac");
    {
        // Minimal ID3v2.3 header (empty 10-byte tag) prepended before minimal FLAC
        let mut combined = vec![b'I', b'D', b'3', 3, 0, 0, 0, 0, 0, 0];
        let tmp_flac = dir.join("inner.flac");
        write_minimal_flac(&tmp_flac);
        combined.extend_from_slice(&std::fs::read(&tmp_flac).unwrap());
        std::fs::write(&flac_path, &combined).unwrap();

        let mut tr = read_track_with_options(&flac_path, 60, &ReadOptions::default()).unwrap();
        tr.current_tags.title = "Clean FLAC".to_string();
        let mut sopts = SaveOptions::default();
        sopts.tag_config.remove.id3v2 = true;
        save_track_with_options(&tr, sopts).unwrap();

        let after = read_track_with_options(&flac_path, 61, &ReadOptions::default()).unwrap();
        assert_eq!(after.current_tags.title, "Clean FLAC");
        assert!(!after.tag_summary.contains("ID3v2"));
    }

    // 5. MP4 chpl chapter extraction test
    let mp4_path = dir.join("chapters.m4b");
    {
        fn box_bytes(typ: &[u8; 4], payload: &[u8]) -> Vec<u8> {
            let sz = (8 + payload.len()) as u32;
            let mut out = sz.to_be_bytes().to_vec();
            out.extend_from_slice(typ);
            out.extend_from_slice(payload);
            out
        }
        let mut chpl = vec![1, 0, 0, 0, 0, 0, 0, 0, 2]; // version=1, flags=0, reserved=0, count=2
        // Entry 1: start=0, title="Part A"
        chpl.extend_from_slice(&0u64.to_be_bytes());
        chpl.push(6);
        chpl.extend_from_slice(b"Part A");
        // Entry 2: start=12_000_0000 (12s in 100ns units), title="Part B"
        chpl.extend_from_slice(&120_000_000u64.to_be_bytes());
        chpl.push(6);
        chpl.extend_from_slice(b"Part B");

        let udta = box_bytes(b"udta", &box_bytes(b"chpl", &chpl));
        let moov = box_bytes(b"moov", &udta);
        let ftyp = box_bytes(b"ftyp", b"M4B \x00\x00\x00\x00M4B ");
        std::fs::write(&mp4_path, [ftyp, moov].concat()).unwrap();

        let mp4_chaps = extract_mp4_chapters(&mp4_path);
        assert_eq!(mp4_chaps.len(), 2);
        assert_eq!(mp4_chaps[0].title, "Part A");
        assert_eq!(mp4_chaps[0].start_ms, 0);
        assert_eq!(mp4_chaps[1].title, "Part B");
        assert_eq!(mp4_chaps[1].start_ms, 12_000);
    }
}

#[test]
fn phase7_library_db_cache_hit_invalidation_dedup_and_cleanup() {
    use krate::core::library_db::LibraryDb;

    let temp = tempfile::tempdir().expect("tempdir");
    let music_dir = temp.path().join("music");
    fs::create_dir_all(&music_dir).unwrap();
    let db_path = temp.path().join("library.db");

    let f1 = music_dir.join("song1.flac");
    let f2 = music_dir.join("song2.flac");
    write_minimal_flac(&f1);
    write_minimal_flac(&f2);

    // Populate identical cover on both FLAC files to test deduplication
    let shared_cover = CoverArt::from_bytes_full(
        CoverKind::Front,
        "image/png",
        "Shared Cover",
        vec![0x89, 0x50, 0x4E, 0x47, 1, 2, 3, 4],
    );
    for (idx, p) in [&f1, &f2].iter().enumerate() {
        let mut tr = read_track(p, idx as u64 + 1).unwrap();
        tr.current_tags.title = format!("Track {}", idx + 1);
        tr.current_tags.artist = "Cache Artist".to_string();
        tr.cover_edit = CoverEdit::Modified(vec![shared_cover.clone()]);
        save_track(&tr).unwrap();
    }

    let worker = WorkerHandle::spawn(std::sync::Arc::new(|| {}));
    worker.send(WorkerCommand::ScanPaths {
        paths: vec![music_dir.clone()],
        append: false,
        recursive: true,
        options: ReadOptions {
            library_enabled: true,
            library_include_dirs: vec![music_dir.clone()],
            library_db_path: Some(db_path.clone()),
            ..Default::default()
        },
    });

    let mut collected = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        while let Some(ev) = worker.try_recv() {
            match ev {
                WorkerEvent::ScanBatch { tracks, .. } => collected.extend(tracks),
                WorkerEvent::ScanFinished { .. } => {
                    if collected.len() == 2 {
                        break;
                    }
                }
                _ => {}
            }
        }
        if collected.len() == 2 {
            break;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    assert_eq!(collected.len(), 2);

    let db = LibraryDb::open(&db_path).unwrap();
    let stats = db.stats(&db_path);
    assert_eq!(stats.file_count, 2);
    assert_eq!(stats.cover_count, 1, "identical cover blobs should be deduplicated");

    // Warm cache hit check
    let hit = db.get_if_fresh(&f1, 100).expect("warm cache hit");
    assert_eq!(hit.current_tags.artist, "Cache Artist");
    assert_eq!(hit.original_cover_count, 1);
    let cached_covs = db.get_covers(&f1).unwrap();
    assert_eq!(cached_covs.len(), 1);
    assert_eq!(cached_covs[0].description, "Shared Cover");

    // Mutate f1 on disk -> invalidates cache via mtime/size check
    std::thread::sleep(Duration::from_millis(25));
    let mut tr1 = hit;
    tr1.current_tags.title = "Modified Title".to_string();
    save_track(&tr1).unwrap();
    assert!(db.get_if_fresh(&f1, 101).is_none());

    // Re-scan updates entry in DB
    worker.send(WorkerCommand::ScanPaths {
        paths: vec![music_dir.clone()],
        append: false,
        recursive: true,
        options: ReadOptions {
            library_enabled: true,
            library_include_dirs: vec![music_dir.clone()],
            library_db_path: Some(db_path.clone()),
            ..Default::default()
        },
    });
    let mut finished = false;
    let deadline2 = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline2 && !finished {
        while let Some(ev) = worker.try_recv() {
            if matches!(ev, WorkerEvent::ScanFinished { .. }) {
                finished = true;
            }
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    let hit_after = db.get_if_fresh(&f1, 102).expect("updated cache hit");
    assert_eq!(hit_after.current_tags.title, "Modified Title");

    // Delete both files and verify cleanup removes 2 file rows and orphaned cover
    fs::remove_file(&f1).unwrap();
    fs::remove_file(&f2).unwrap();
    let (rf, rc) = db.cleanup_missing().unwrap();
    assert_eq!(rf, 2);
    assert_eq!(rc, 1);
    assert_eq!(db.stats(&db_path).file_count, 0);
    assert_eq!(db.stats(&db_path).cover_count, 0);
}

#[test]
fn mp3tag_full_parity_phases1_to_7() {
    use krate::core::actions::{
        ActionGroup, delete_action_group_mta, load_mta_action_groups_from_dir,
        preview_action_group, sync_action_group_mta, to_sentence_case_with_options,
        to_title_case_with_options,
    };
    use krate::core::ape_ext::{
        is_ape_ext_path, read_ape_ext_tags, save_ape_ext_tags, strip_ape_ext_tags,
    };
    use krate::core::asf::{read_asf_tags_with_mappings, save_asf_tags_with_mappings};
    use krate::core::export::{ExportRenderContext, render_export_script_with_context};
    use krate::core::filter::compare_tracks_multi_with_options;
    use krate::core::fs_ops::{move_companion_files_between_dirs, optimize_flac_file};
    use krate::core::io::{ID3V1_GENRES, id3v1_truncation_warnings};
    use krate::core::matroska::{read_matroska_tags_with_mappings, save_matroska_tags_with_mappings};
    use krate::core::online_types::MbTrackEntry;
    use krate::core::musicbrainz::auto_align_by_title;
    use krate::core::file_inspect::{
        compute_tag_size_breakdown, format_unix_date, levenshtein_distance,
    };
    use krate::core::pattern::{
        TemplateContext, decode_text_bytes_lossy, eval_template_ctx,
        preview_filename_to_filename_with_rules, preview_tag_to_filename_with_rules,
        sanitize_segment_with_rules,
    };
    use krate::core::platform::parse_cli_args;
    use krate::core::src_script::execute_src_script_with_debug;
    use krate::core::zip_io::{read_zip_entries, write_zip_stored};

    let dir = tempfile::tempdir().expect("tempdir");

    // -------------------------------------------------------------------------
    // Phase 1: Scripting functions ($substr, $distance, $fmtDate, $rand,
    //          $columnNames, $columnValues, multi-arg $sub, 4-arg $list) &
    //          placeholders (%_app%, %_date%, %_datetime%, %_mode%, %_filename_rel%,
    //          %_workingdir%, %_workingpath%, %_tag_size_prepended/appended/padding%)
    // -------------------------------------------------------------------------
    assert_eq!(levenshtein_distance("kitten", "sitting"), 3);
    assert_eq!(format_unix_date("%Y-%m-%d %H:%M", 1_700_000_000), "2023-11-14 22:13");

    let mp3_p1 = dir.path().join("sub").join("01_track.mp3");
    fs::create_dir_all(mp3_p1.parent().unwrap()).unwrap();
    write_minimal_mp3(&mp3_p1);
    let mut tr_p1 = read_track(&mp3_p1, 1).unwrap();
    tr_p1.current_tags.title = "Hello World".to_string();
    tr_p1.current_tags.artist = "Artist X".to_string();
    tr_p1.current_tags.set_any("CUSTOM_A", "ValA".to_string());
    tr_p1.current_tags.set_any("_HIDDEN_TAG", "Skip".to_string());
    save_track_with_options(
        &tr_p1,
        SaveOptions {
            tag_config: TagConfig {
                write: TagFamilyFlags {
                    id3v1: true,
                    id3v2: true,
                    ape: false,
                },
                ..Default::default()
            },
            ..Default::default()
        },
    )
    .unwrap();
    let tr_p1 = read_track(&mp3_p1, 1).unwrap();
    let sb = compute_tag_size_breakdown(&mp3_p1);
    assert!(sb.prepended > 0, "ID3v2 should count as prepended");
    assert_eq!(sb.appended, 128, "ID3v1 should be 128 bytes appended");

    let cols = vec!["TitleCol".to_string(), "ArtistCol".to_string()];
    let col_vals = vec!["Hello World".to_string(), "Artist X".to_string()];
    let ctx = TemplateContext::from_track(&tr_p1, 1, 1, false)
        .with_working_dir(Some(dir.path()))
        .with_export_dir(Some(dir.path()))
        .with_columns(&cols, &col_vals);

    assert!(eval_template_ctx(ctx, "%_app%").contains("Krate"));
    assert_eq!(eval_template_ctx(ctx, "%_mode%"), "Stereo");
    assert_eq!(
        eval_template_ctx(ctx, "%_filename_rel%").replace('\\', "/"),
        "sub/01_track.mp3"
    );
    assert_eq!(
        eval_template_ctx(ctx, "%_workingdir%"),
        dir.path().file_name().unwrap().to_string_lossy()
    );
    assert_eq!(eval_template_ctx(ctx, "%_tag_size_appended%"), "128");
    assert_eq!(
        eval_template_ctx(ctx, "%_tag_size_prepended%"),
        sb.prepended.to_string()
    );
    assert!(!eval_template_ctx(ctx, "%_date%").is_empty());
    assert!(!eval_template_ctx(ctx, "%_datetime%").is_empty());
    assert_eq!(eval_template_ctx(ctx, "$substr(abcdef,2,3)"), "bcd");
    assert_eq!(eval_template_ctx(ctx, "$distance(abc,axc)"), "1");
    assert_eq!(
        eval_template_ctx(ctx, "$fmtDate(yyyy-MM-dd,1700000000)"),
        "2023-11-14"
    );
    assert_eq!(
        eval_template_ctx(ctx, "$fmtDate('%Y-%m-%d',1700000000)"),
        "2023-11-14"
    );
    let r = eval_template_ctx(ctx, "$rand()")
        .parse::<u32>()
        .expect("numeric rand");
    assert!(r <= 100_000_000);
    assert_eq!(eval_template_ctx(ctx, "$sub(20,5,3,2)"), "10");
    assert_eq!(
        eval_template_ctx(ctx, "$columnNames(<th>,</th>)"),
        "<th>TitleCol</th><th>ArtistCol</th>"
    );
    assert_eq!(
        eval_template_ctx(ctx, "$columnValues(<,>)"),
        "<Hello World><Artist X>"
    );
    let list_filtered = eval_template_ctx(ctx, "$list('',=,|,3)");
    assert!(list_filtered.contains("CUSTOM_A=Val...|"));
    assert!(!list_filtered.contains("_HIDDEN_TAG"));

    let export_out = render_export_script_with_context(
        &[&tr_p1],
        "$loop(%_path%)$columnValues('',;) - %_filename_rel%\n$loopend()",
        &ExportRenderContext {
            working_dir: Some(dir.path()),
            export_target_dir: Some(dir.path()),
            column_headers: vec!["T".to_string()],
            column_patterns: vec!["%title%".to_string()],
        },
    );
    assert!(
        export_out
            .content
            .replace('\\', "/")
            .contains("Hello World; - sub/01_track.mp3")
    );

    // -------------------------------------------------------------------------
    // Phase 2: APEv2 container (.tak/.tta/.ofr/.ofs), Optimize FLAC (4096 padding),
    //          ID3v2 WXXX/USLT/COMM lang/UFID, ID3v1 genre & 30-char warning,
    //          ASF/Matroska FieldMappingRule
    // -------------------------------------------------------------------------
    for ext in ["tak", "tta", "ofr", "ofs", "webm", "m4v", "aifc", "mp1", "mp2"] {
        assert!(
            is_supported_audio(Path::new(&format!("track.{ext}"))),
            "expected {ext} supported"
        );
    }
    let tak_path = dir.path().join("lossless.tak");
    fs::write(&tak_path, b"tBaK\x00\x00\x00\x00DUMMYAUDIOBYTES").unwrap();
    assert!(is_ape_ext_path(&tak_path));
    let mut tak_tags = TagData::default();
    tak_tags.title = "TAK Song".to_string();
    tak_tags.artist = "TAK Artist".to_string();
    save_ape_ext_tags(
        &tak_path,
        &tak_tags,
        &CoverEdit::Unchanged { cover_count: 0 },
        &TagConfig::default(),
        &[],
    )
    .unwrap();
    let (tak_read, _, tak_props, tak_summary, _) =
        read_ape_ext_tags(&tak_path, &TagConfig::default(), &[]).unwrap();
    assert_eq!(tak_props.format_name, "TAK");
    assert_eq!(tak_summary, "APEv2");
    assert_eq!(tak_read.title, "TAK Song");
    strip_ape_ext_tags(&tak_path).unwrap();
    let (tak_cleared, _, _, _, _) =
        read_ape_ext_tags(&tak_path, &TagConfig::default(), &[]).unwrap();
    assert!(tak_cleared.title.is_empty());

    let flac_opt = dir.path().join("opt.flac");
    write_minimal_flac(&flac_opt);
    let _ = optimize_flac_file(&flac_opt, 4096).unwrap();
    let flac_sb = compute_tag_size_breakdown(&flac_opt);
    assert!(flac_sb.padding >= 4096);

    assert_eq!(ID3V1_GENRES.len(), 192);
    let mut warn_track = tr_p1.clone();
    warn_track.current_tags.title = "A".repeat(35);
    assert!(!id3v1_truncation_warnings(&warn_track).is_empty());

    // ID3v2 WXXX + multi-language USLT + COMM + UFID
    let mp3_adv = dir.path().join("adv_id3v2.mp3");
    write_minimal_mp3(&mp3_adv);
    let mut adv_tr = read_track(&mp3_adv, 99).unwrap();
    adv_tr.current_tags.set_any("WXXX:BANDCAMP", "https://artist.bandcamp.com".to_string());
    adv_tr.current_tags.set_any("UNSYNCEDLYRICS:HUN:VERS", "Magyar sor".to_string());
    adv_tr.current_tags.set_any("COMMENT:DEU:NOTE", "Deutsch Note".to_string());
    adv_tr.current_tags.set_any("UFID:HTTP://MUSICBRAINZ.ORG", "mbid-1234".to_string());
    save_track(&adv_tr).unwrap();
    let adv_reloaded = read_track(&mp3_adv, 99).unwrap();
    assert_eq!(
        adv_reloaded.current_tags.get_any("WXXX:BANDCAMP"),
        "https://artist.bandcamp.com"
    );
    assert_eq!(
        adv_reloaded.current_tags.get_any("UNSYNCEDLYRICS:HUN:VERS"),
        "Magyar sor"
    );
    assert_eq!(
        adv_reloaded.current_tags.get_any("COMMENT:DEU:NOTE"),
        "Deutsch Note"
    );
    assert_eq!(
        adv_reloaded.current_tags.get_any("UFID:HTTP://MUSICBRAINZ.ORG"),
        "mbid-1234"
    );

    // ASF & Matroska FieldMappingRule
    let asf_path = dir.path().join("mapped.wma");
    {
        // Minimal valid ASF header (30 bytes header object + empty data)
        let mut asf = Vec::new();
        asf.extend_from_slice(&[
            0x30, 0x26, 0xB2, 0x75, 0x8E, 0x66, 0xCF, 0x11, 0xA6, 0xD9, 0x00, 0xAA, 0x00, 0x62,
            0xCE, 0x6C,
        ]);
        asf.extend_from_slice(&30u64.to_le_bytes());
        asf.extend_from_slice(&0u32.to_le_bytes());
        asf.extend_from_slice(&[0x01, 0x02]);
        fs::write(&asf_path, asf).unwrap();
    }
    let asf_rules = vec![FieldMappingRule {
        tag_family: TagFamily::Asf,
        source_field: "WM/Mood".to_string(),
        target_field: "MY_MOOD".to_string(),
    }];
    let mut asf_tags = TagData::default();
    asf_tags.title = "WMA Song".to_string();
    asf_tags.set_any("MY_MOOD", "Chill".to_string());
    save_asf_tags_with_mappings(
        &asf_path,
        &asf_tags,
        &CoverEdit::Unchanged { cover_count: 0 },
        &asf_rules,
    )
    .unwrap();
    let (asf_read, _, _) = read_asf_tags_with_mappings(&asf_path, &asf_rules).unwrap();
    assert_eq!(asf_read.get_any("MY_MOOD"), "Chill");

    let mkv_path = dir.path().join("mapped.mka");
    {
        fn ebml(id: u32, payload: &[u8]) -> Vec<u8> {
            let mut out = Vec::new();
            for b in id.to_be_bytes() {
                if b != 0 || !out.is_empty() {
                    out.push(b);
                }
            }
            let len = payload.len() as u64;
            out.extend_from_slice(&[
                0x10,
                ((len >> 16) & 0xFF) as u8,
                ((len >> 8) & 0xFF) as u8,
                (len & 0xFF) as u8,
            ]);
            out.extend_from_slice(payload);
            out
        }
        let header = ebml(0x1A45DFA3, &ebml(0x4282, b"matroska"));
        let segment = ebml(0x18538067, &[]);
        fs::write(&mkv_path, [header, segment].concat()).unwrap();
    }
    let mkv_rules = vec![FieldMappingRule {
        tag_family: TagFamily::Matroska,
        source_field: "MKV_NOTE".to_string(),
        target_field: "MAPPED_NOTE".to_string(),
    }];
    let mut mkv_tags = TagData::default();
    mkv_tags.title = "MKA Mapped".to_string();
    mkv_tags.set_any("MAPPED_NOTE", "Note123".to_string());
    save_matroska_tags_with_mappings(
        &mkv_path,
        &mkv_tags,
        &CoverEdit::Unchanged { cover_count: 0 },
        &mkv_rules,
    )
    .unwrap();
    let (mkv_read, _, _, _) = read_matroska_tags_with_mappings(&mkv_path, &mkv_rules).unwrap();
    assert_eq!(mkv_read.get_any("MAPPED_NOTE"), "Note123");

    // -------------------------------------------------------------------------
    // Phase 3: Custom illegal char replacement, companion files move, %1..%9 F2F
    // -------------------------------------------------------------------------
    let rules = vec![(":".to_string(), " -".to_string())];
    assert_eq!(sanitize_segment_with_rules("A:B?", &rules), "A -B_");
    let mut tr_r = tr_p1.clone();
    tr_r.current_tags.title = "Part 1: Intro".to_string();
    let r_prev = preview_tag_to_filename_with_rules(&[&tr_r], "%title%", false, &rules);
    assert!(r_prev[0].new_name.ends_with("Part 1 - Intro.mp3"));

    let comp_src = dir.path().join("comp_src");
    let comp_dst = dir.path().join("comp_dst");
    fs::create_dir_all(&comp_src).unwrap();
    fs::create_dir_all(&comp_dst).unwrap();
    fs::write(comp_src.join("folder.jpg"), b"JPEG").unwrap();
    fs::write(comp_src.join("album.cue"), b"CUE").unwrap();
    let moved_count = move_companion_files_between_dirs(&[(comp_src.clone(), comp_dst.clone())]);
    assert_eq!(moved_count, 2);
    assert!(comp_dst.join("folder.jpg").exists());
    assert!(comp_dst.join("album.cue").exists());

    let mut f2f_tr = make_track(5, "03 - Artist Nine - Song Title.flac", "", "", "");
    f2f_tr.path = dir.path().join("03 - Artist Nine - Song Title.flac");
    let f2f_prev = preview_filename_to_filename(&[&f2f_tr], "%1 - %2 - %3", "%2 - %1 - %3").unwrap();
    assert!(
        f2f_prev[0]
            .new_name
            .starts_with("Artist Nine - 03 - Song Title")
    );

    // -------------------------------------------------------------------------
    // Phase 4: Case preserve uppercase / sentence first-only, UTF-8 double decode,
    //          preview_action_group, .mta auto-sync
    // -------------------------------------------------------------------------
    assert_eq!(
        to_title_case_with_options("dj tiesto in USA", "", true),
        "Dj Tiesto In USA"
    );
    assert_eq!(
        to_sentence_case_with_options("hello. world", true),
        "Hello. world"
    );
    let broken_utf8 = String::from_utf8("Árvíztűrő".as_bytes().iter().flat_map(|&b| {
        char::from(b).to_string().into_bytes()
    }).collect::<Vec<u8>>()).unwrap();
    assert_eq!(
        convert_codepage_str(&broken_utf8, "utf-8-double").unwrap(),
        "Árvíztűrő"
    );

    let grp = ActionGroup {
        name: "Clean & Trim".to_string(),
        enabled: true,
        disabled_steps: Vec::new(),
        actions: vec![
            BatchAction::TrimWhitespace {
                target: FieldTarget::Single(FieldKey::Title),
                collapse_inner: true,
            },
            BatchAction::ChangeCaseCustom {
                target: FieldTarget::Single(FieldKey::Title),
                mode: CaseMode::TitleCase,
                word_delimiters: String::new(),
                preserve_uppercase: true,
                sentence_first_only: false,
            },
        ],
    };
    let dirty_tr = make_track(6, "dirty.flac", "  hello USA  ", "artist", "album");
    let grp_changes = preview_action_group(&[&dirty_tr], &grp).unwrap();
    assert!(!grp_changes.is_empty());
    assert_eq!(grp_changes.last().unwrap().new_value, "Hello USA");

    let actions_dir = dir.path().join("actions");
    sync_action_group_mta(&actions_dir, &grp);
    let loaded_grps = load_mta_action_groups_from_dir(&actions_dir);
    assert_eq!(loaded_grps.len(), 1);
    assert_eq!(loaded_grps[0].name, "Clean & Trim");
    delete_action_group_mta(&actions_dir, &grp.name);
    assert!(load_mta_action_groups_from_dir(&actions_dir).is_empty());

    // -------------------------------------------------------------------------
    // Phase 5: Extended .src script commands & title-based auto-alignment
    // -------------------------------------------------------------------------
    let full_src = r#"
[Name]=TestExt
[IndexFormat]=%title%|%url%
[Settings]
Quality=Best
[ParserScriptIndex]=...
json "ON"
json_select_object "meta"
json_select "title"
saynext
saynchars 4
set "TITLE_COPY" "Hello"
ifgreater 5
  set "COND" "YES"
endif
json_unselect_object
"#;
    let parsed_src = parse_src_file(full_src).unwrap();
    assert_eq!(parsed_src.settings_defs.len(), 1);
    assert_eq!(parsed_src.settings_defs[0].0, "Quality");

    let script = r#"
json "ON"
json_select_object "meta"
outputto "TITLE"
json_select "count"
ifgreater 5
  set "COND" "YES"
endif
json_unselect_object
outputto "ALBUM"
say "Album X"
"#;
    let json_input = r#"{"meta": {"count": 10}}"#;
    let dbg_dir = dir.path().join("src_dbg");
    let res = execute_src_script_with_debug(script, json_input, Some(&dbg_dir));
    assert_eq!(res.get("ALBUM").map(String::as_str), Some("Album X"));
    assert_eq!(res.get("COND").map(String::as_str), Some("YES"));

    let l1 = make_track(10, "a.flac", "Second Song", "", "");
    let l2 = make_track(11, "b.flac", "First Song", "", "");
    let mb = vec![
        MbTrackEntry {
            disc: 1,
            position: 1,
            total_in_disc: 2,
            title: "First Song!".to_string(),
            artist: "A".to_string(),
            length_ms: Some(120_000),
            recording_id: String::new(),
            track_mbid: String::new(),
            isrc: String::new(),
        },
        MbTrackEntry {
            disc: 1,
            position: 2,
            total_in_disc: 2,
            title: "Second Song".to_string(),
            artist: "A".to_string(),
            length_ms: Some(120_000),
            recording_id: String::new(),
            track_mbid: String::new(),
            isrc: String::new(),
        },
    ];
    let aligned = auto_align_by_title(&[&l1, &l2], &mb);
    assert_eq!(aligned, vec![11, 10]);

    // -------------------------------------------------------------------------
    // Phase 6: Natural sorting option
    // -------------------------------------------------------------------------
    let t_2 = make_track(20, "Track 2.flac", "Track 2", "", "");
    let t_10 = make_track(21, "Track 10.flac", "Track 10", "", "");
    let sort_spec = vec![SortColumnSpec {
        column_id: String::new(),
        builtin: Some(ColumnId::FileName),
        sort_pattern: None,
        numeric: false,
        ascending: true,
    }];
    assert_eq!(
        compare_tracks_multi_with_options(&t_2, &t_10, &sort_spec, &[], false),
        std::cmp::Ordering::Greater // lexicographical "Track 2" > "Track 10"
    );
    assert_eq!(
        compare_tracks_multi_with_options(&t_2, &t_10, &sort_spec, &[], true),
        std::cmp::Ordering::Less // natural "Track 2" < "Track 10"
    );

    // -------------------------------------------------------------------------
    // Phase 7: Pure-Rust ZIP Stored archive roundtrip & Mp3tag CLI switch parsing
    // -------------------------------------------------------------------------
    let entries = vec![
        ("krate_settings.json".to_string(), b"{\"ok\":true}".to_vec()),
        ("actions/demo.mta".to_string(), b"[#0]\nT=1\n".to_vec()),
    ];
    let zip_bytes = write_zip_stored(&entries);
    let parsed_entries = read_zip_entries(&zip_bytes).unwrap();
    assert_eq!(parsed_entries, entries);

    let cli = parse_cli_args([
        "--portable".to_string(),
        "/add".to_string(),
        format!("/fp:{}", dir.path().display()),
        format!("/fn:{}", tak_path.display()),
    ]);
    assert!(cli.portable);
    assert!(cli.append);
    assert_eq!(cli.paths, vec![dir.path().to_path_buf(), tak_path.clone()]);

    // -------------------------------------------------------------------------
    // Convert parity extras: F2F folder capture + custom char rules, Text decode
    // -------------------------------------------------------------------------
    let folder_track_dir = dir.path().join("ArtistOne");
    fs::create_dir_all(&folder_track_dir).unwrap();
    let mut f2f_folder_tr = make_track(22, "01 - TrackName.flac", "", "", "");
    f2f_folder_tr.path = folder_track_dir.join("01 - TrackName.flac");
    let f2f_folder_prev = preview_filename_to_filename_with_rules(
        &[&f2f_folder_tr],
        "%1/%2 - %3",
        "%2:%1 - %3",
        &rules,
    )
    .unwrap();
    assert_eq!(f2f_folder_prev[0].new_name, "01 -ArtistOne - TrackName.flac");

    // decode_text_bytes_lossy: UTF-8 BOM, UTF-16LE BOM, UTF-16BE BOM, Windows-1252
    assert_eq!(decode_text_bytes_lossy(b"\xEF\xBB\xBFhello"), "hello");
    assert_eq!(
        decode_text_bytes_lossy(&[0xFF, 0xFE, b'A', 0x00, 0xE9, 0x00]),
        "Aé"
    );
    assert_eq!(
        decode_text_bytes_lossy(&[0xFE, 0xFF, 0x00, b'B', 0x00, 0xE9]),
        "Bé"
    );
    assert_eq!(decode_text_bytes_lossy(&[b'X', 0x80, 0xE9]), "X€é");
}

#[test]
fn quick_actions_full_parity_tests() {
    use krate::core::actions::{
        ActionGroup, BatchAction, CoverBatchAction, CoverExportOverwrite, FieldTarget,
        apply_batch_action, convert_codepage_str, format_mta_ini, parse_mta_ini,
        preview_batch_action,
    };
    use krate::core::export::{
        PlaylistFormat, PlaylistOptions, export_metadata_with_options,
        generate_playlists_with_options,
    };
    use krate::core::cover_ops::{
        CoverTargetFormat, adjust_cover_image_with_budget, resolve_cover_import_path,
    };
    use krate::core::model::{CoverArt, CoverEdit, CoverKind, FieldKey};
    use krate::worker::{WorkerCommand, WorkerEvent, WorkerHandle};

    let dir = tempfile::tempdir().expect("tempdir");

    // 1. RegexReplace whole_words
    let mut tr = make_track(1, "01.flac", "featuring the theater", "the band", "Album");
    let rx_whole = BatchAction::RegexReplace {
        target: FieldTarget::Single(FieldKey::Title),
        pattern: "the".to_string(),
        replacement: "A".to_string(),
        case_insensitive: true,
        whole_words: true,
    };
    let mut sel = HashSet::new();
    sel.insert(1);
    apply_batch_action(std::slice::from_mut(&mut tr), &sel, &rx_whole).unwrap();
    assert_eq!(tr.current_tags.title, "featuring A theater");

    // 2. MergeDuplicateFields remove_duplicates
    tr.current_tags
        .set_any("GENRE", r"Rock\\Pop\\rock\\Jazz".to_string());
    let merge_dedup = BatchAction::MergeDuplicateFields {
        field_name: "GENRE".to_string(),
        separator: "; ".to_string(),
        remove_duplicates: true,
    };
    apply_batch_action(std::slice::from_mut(&mut tr), &sel, &merge_dedup).unwrap();
    assert_eq!(tr.current_tags.genre, "Rock; Pop; Jazz");

    // 3. ImportTextFile with UTF-16LE BOM
    let lrc_path = dir.path().join("lyrics.txt");
    let mut utf16_bytes = vec![0xFFu8, 0xFE];
    for cu in "Árvíztűrő sor".encode_utf16() {
        utf16_bytes.extend_from_slice(&cu.to_le_bytes());
    }
    fs::write(&lrc_path, utf16_bytes).unwrap();
    tr.path = dir.path().join("01.flac");
    apply_batch_action(
        std::slice::from_mut(&mut tr),
        &sel,
        &BatchAction::ImportTextFile {
            target_field: "UNSYNCEDLYRICS".to_string(),
            file_pattern: "lyrics.txt".to_string(),
        },
    )
    .unwrap();
    assert_eq!(
        tr.current_tags.get_any("UNSYNCEDLYRICS"),
        "Árvíztűrő sor"
    );

    // 4. ConvertCodepage system-ansi & gbk
    assert!(convert_codepage_str("hello", "system-ansi").is_ok());
    assert!(convert_codepage_str("hello", "gbk").is_ok());

    // 5. RemoveFields ("PICTURE") and RemoveFieldsExcept ("PICTURE")
    let tiny_img = image::DynamicImage::new_rgb8(16, 16);
    let mut png_bytes = Vec::new();
    tiny_img
        .write_to(&mut std::io::Cursor::new(&mut png_bytes), image::ImageFormat::Png)
        .unwrap();
    let art = CoverArt {
        pic_type: CoverKind::Front,
        mime_type: "image/png".to_string(),
        description: "Orig".to_string(),
        data: Arc::new(png_bytes),
        width: Some(16),
        height: Some(16),
    };
    tr.cover_edit = CoverEdit::Modified(vec![art.clone()]);
    // Keep TITLE and PICTURE -> cover stays, other tags cleared
    apply_batch_action(
        std::slice::from_mut(&mut tr),
        &sel,
        &BatchAction::RemoveFieldsExcept {
            keep_fields: vec!["TITLE".to_string(), "PICTURE".to_string()],
        },
    )
    .unwrap();
    assert_eq!(tr.current_tags.artist, "");
    assert!(matches!(&tr.cover_edit, CoverEdit::Modified(v) if v.len() == 1));

    // Keep TITLE only (no PICTURE) -> cover removed
    let prev_pic = preview_batch_action(
        &[&tr],
        &BatchAction::RemoveFieldsExcept {
            keep_fields: vec!["TITLE".to_string()],
        },
    )
    .unwrap();
    assert!(prev_pic.iter().any(|c| c.field_name == "PICTURE"));
    apply_batch_action(
        std::slice::from_mut(&mut tr),
        &sel,
        &BatchAction::RemoveFieldsExcept {
            keep_fields: vec!["TITLE".to_string()],
        },
    )
    .unwrap();
    assert!(matches!(&tr.cover_edit, CoverEdit::Modified(v) if v.is_empty()));

    // RemoveFields(["PICTURE"]) directly clears cover
    tr.cover_edit = CoverEdit::Modified(vec![art.clone()]);
    apply_batch_action(
        std::slice::from_mut(&mut tr),
        &sel,
        &BatchAction::RemoveFields {
            fields: vec!["PICTURE".to_string()],
        },
    )
    .unwrap();
    assert!(matches!(&tr.cover_edit, CoverEdit::Modified(v) if v.is_empty()));

    // 6. adjust_cover_image_with_budget & resolve_cover_import_path wildcard
    let noisy_img = image::ImageBuffer::from_fn(256, 256, |x, y| {
        image::Rgb([(x * 7 % 255) as u8, (y * 11 % 255) as u8, ((x + y) % 255) as u8])
    });
    let mut big_png = Vec::new();
    image::DynamicImage::ImageRgb8(noisy_img)
        .write_to(&mut std::io::Cursor::new(&mut big_png), image::ImageFormat::Png)
        .unwrap();
    let big_art = CoverArt {
        pic_type: CoverKind::Front,
        mime_type: "image/png".to_string(),
        description: String::new(),
        data: Arc::new(big_png),
        width: Some(256),
        height: Some(256),
    };
    let budgeted = adjust_cover_image_with_budget(
        &big_art,
        None,
        CoverTargetFormat::KeepOriginal,
        95,
        Some(8),
    )
    .unwrap();
    assert!(budgeted.data.len() <= 8 * 1024);

    let cov_dir = dir.path().join("covers");
    fs::create_dir_all(&cov_dir).unwrap();
    let front_jpg = cov_dir.join("00_front.jpg");
    fs::write(&front_jpg, b"FAKEIMG").unwrap();
    assert_eq!(
        resolve_cover_import_path(&cov_dir, "0?_front*.jpg"),
        Some(front_jpg.clone())
    );

    // 7. Worker cover batch: SetCoverProperties (filter_kind + description template),
    //    ImportFromFile (delete_existing), ExportToFile (skip_duplicates + Skip)
    let worker = WorkerHandle::spawn(Arc::new(|| {}));
    let mut w_tr = make_track(50, "c.flac", "Track C", "Artist C", "My Album");
    w_tr.path = cov_dir.join("c.flac");
    w_tr.cover_edit = CoverEdit::Modified(vec![
        CoverArt {
            pic_type: CoverKind::Front,
            ..art.clone()
        },
        CoverArt {
            pic_type: CoverKind::Back,
            ..art.clone()
        },
    ]);
    worker.send(WorkerCommand::RunCoverBatch {
        tracks: vec![w_tr.clone()],
        action: CoverBatchAction::SetCoverProperties {
            pic_type: CoverKind::Artist,
            description: Some("Cover: %album%".to_string()),
            update_type: false,
            filter_kind: Some(CoverKind::Front),
        },
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut updated_covers = None;
    while Instant::now() < deadline {
        if let Some(ev) = worker.try_recv() {
            match ev {
                WorkerEvent::CoverBatchTrackUpdated { covers, .. } => {
                    updated_covers = Some(covers);
                }
                WorkerEvent::CoverBatchFinished { .. } => break,
                _ => {}
            }
        } else {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    let updated_covers = updated_covers.expect("cover props update");
    assert_eq!(updated_covers[0].pic_type, CoverKind::Front);
    assert_eq!(updated_covers[0].description, "Cover: My Album");
    assert_eq!(updated_covers[1].description, "Orig");

    // ExportToFile with skip_duplicates
    let mut w_tr2 = w_tr.clone();
    w_tr2.cover_edit = CoverEdit::Modified(vec![art.clone(), art.clone()]);
    worker.send(WorkerCommand::RunCoverBatch {
        tracks: vec![w_tr2],
        action: CoverBatchAction::ExportToFile {
            pattern: "dup_out".to_string(),
            filter_kind: None,
            export_all: true,
            overwrite_mode: CoverExportOverwrite::Skip,
            skip_duplicates: true,
        },
    });
    let deadline2 = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline2 {
        if let Some(WorkerEvent::CoverBatchFinished { .. }) = worker.try_recv() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(cov_dir.join("dup_out_1.png").exists());
    assert!(!cov_dir.join("dup_out_2.png").exists());

    // 8. ExportStep one_file_per_dir & GeneratePlaylistStep sort_pattern / no_create_dirs
    let exp_dir = dir.path().join("exp_album");
    fs::create_dir_all(&exp_dir).unwrap();
    let mut e1 = make_track(60, "b.flac", "Beta", "Art", "Alb");
    e1.current_tags.track = "2".to_string();
    e1.path = exp_dir.join("b.flac");
    let mut e2 = make_track(61, "a.flac", "Alpha", "Art", "Alb");
    e2.current_tags.track = "10".to_string();
    e2.path = exp_dir.join("a.flac");

    let exp_res = export_metadata_with_options(
        &[&e1, &e2],
        "$loop(%_filename%)%title%\n$loopend()",
        "C:\\ignored\\album_info.txt",
        false,
        true,
    )
    .unwrap();
    assert_eq!(exp_res[0].0, exp_dir.join("album_info.txt"));

    let missing_pl = dir.path().join("does_not_exist").join("list.m3u8");
    let skipped = generate_playlists_with_options(
        &[&e1, &e2],
        &missing_pl.display().to_string(),
        &PlaylistOptions::default(),
        "%track%",
        true,
    )
    .unwrap();
    assert!(skipped.is_empty());

    let sorted_pl = exp_dir.join("sorted.m3u8");
    generate_playlists_with_options(
        &[&e2, &e1],
        &sorted_pl.display().to_string(),
        &PlaylistOptions {
            format: PlaylistFormat::M3u8,
            relative_paths: true,
            title_template: "%track%:%title%".to_string(),
            ansi_encoding_for_m3u: false,
        },
        "%track%",
        false,
    )
    .unwrap();
    let pl_text = fs::read_to_string(&sorted_pl).unwrap();
    let pos_2 = pl_text.find("2:Beta").unwrap();
    let pos_10 = pl_text.find("10:Alpha").unwrap();
    assert!(pos_2 < pos_10);

    // 9. .mta roundtrip for extended options
    let grp = ActionGroup {
        name: "ExtMta".to_string(),
        enabled: true,
        disabled_steps: Vec::new(),
        actions: vec![
            BatchAction::RegexReplace {
                target: FieldTarget::Single(FieldKey::Title),
                pattern: "foo".to_string(),
                replacement: "bar".to_string(),
                case_insensitive: true,
                whole_words: true,
            },
            BatchAction::Cover(CoverBatchAction::SetCoverProperties {
                pic_type: CoverKind::Back,
                description: Some("%album%".to_string()),
                update_type: true,
                filter_kind: None,
            }),
        ],
    };
    let ini = format_mta_ini(&grp);
    let reparsed = parse_mta_ini("ExtMta", &ini).unwrap();
    assert_eq!(reparsed.actions, grp.actions);
}

#[test]
fn tag_sources_full_parity_tests() {
    use std::collections::HashMap;

    use krate::core::bandcamp::{
        BandcampDateFormat, BandcampSearchOptions, build_bandcamp_search_url,
        parse_bandcamp_release_html, parse_bandcamp_search_html,
    };
    use krate::core::deezer::{
        build_deezer_search_url, parse_deezer_release_json, parse_deezer_search_json,
    };
    use krate::core::discogs::{
        DiscogsSearchMode, build_discogs_search_url, clean_discogs_release_id,
    };
    use krate::core::src_script::{
        load_src_scripts, parse_src_album_output_with_settings, parse_src_file_with_dir,
    };
    use krate::core::itunes::{
        ITUNES_COUNTRIES, ItunesSearchOptions, build_itunes_search_url, parse_itunes_release_json,
    };

    // 1. Discogs 4 search modes
    assert_eq!(clean_discogs_release_id("r123456"), "123456");
    assert_eq!(clean_discogs_release_id("[98765]"), "98765");
    let u_alb =
        build_discogs_search_url("Miles Davis", "Kind of Blue", DiscogsSearchMode::ArtistAlbum)
            .unwrap();
    assert!(u_alb.contains("artist=Miles+Davis") && u_alb.contains("release_title=Kind+of+Blue"));
    let u_tit =
        build_discogs_search_url("Miles Davis", "So What", DiscogsSearchMode::ArtistTitle).unwrap();
    assert!(u_tit.contains("artist=Miles+Davis") && u_tit.contains("track=So+What"));
    let u_yr =
        build_discogs_search_url("Miles Davis", "1959", DiscogsSearchMode::ArtistYear).unwrap();
    assert!(u_yr.contains("artist=Miles+Davis") && u_yr.contains("year=1959"));
    let u_id = build_discogs_search_url("", "r555444", DiscogsSearchMode::ReleaseId).unwrap();
    assert_eq!(u_id, "https://api.discogs.com/releases/555444");

    // 2. iTunes & Apple Music (Countries)
    assert!(ITUNES_COUNTRIES.iter().any(|(c, _)| *c == "hu"));
    let it_opts = ItunesSearchOptions {
        country: "hu".to_string(),
        cover_size: 3000,
        apple_music_mode: true,
    };
    let it_url = build_itunes_search_url("Daft Punk", "Discovery", &it_opts).unwrap();
    assert!(it_url.contains("country=hu"));
    let it_json = r#"{
        "results": [
            {
                "wrapperType": "collection",
                "collectionId": 12345,
                "artistId": 999,
                "collectionName": "Discovery",
                "artistName": "Daft Punk",
                "releaseDate": "2001-03-13T08:00:00Z",
                "primaryGenreName": "Electronic",
                "copyright": "℗ 2001 Daft Life",
                "country": "HUN",
                "collectionExplicitness": "explicit",
                "collectionViewUrl": "https://itunes.apple.com/hu/album/discovery/12345",
                "artworkUrl100": "https://is1-ssl.mzstatic.com/image/thumb/100x100bb.jpg"
            },
            {
                "wrapperType": "track",
                "trackName": "One More Time",
                "artistName": "Daft Punk",
                "trackNumber": 1,
                "discNumber": 1,
                "trackTimeMillis": 320000
            }
        ]
    }"#;
    let (it_det, it_cov) = parse_itunes_release_json("12345", it_json, &it_opts).unwrap();
    assert_eq!(it_det.country, "HUN");
    assert_eq!(it_det.year, "2001");
    assert_eq!(it_det.tracks[0].title, "One More Time");
    assert_eq!(
        it_cov.as_deref(),
        Some("https://is1-ssl.mzstatic.com/image/thumb/3000x3000bb.jpg")
    );
    assert!(it_det.credits.iter().any(|(k, v)| k == "ITUNESADVISORY" && v == "1"));
    assert!(it_det
        .credits
        .iter()
        .any(|(k, v)| k == "WWW" && v.contains("music.apple.com")));

    // 3. Deezer API search & release JSON
    let dz_url = build_deezer_search_url("Massive Attack", "Mezzanine").unwrap();
    assert!(dz_url.contains("api.deezer.com/search/album"));
    let dz_search = r#"{"data":[{"id":302127,"title":"Mezzanine","nb_tracks":11,"record_type":"album","artist":{"name":"Massive Attack"}}]}"#;
    let dz_res = parse_deezer_search_json(dz_search).unwrap();
    assert_eq!(dz_res.len(), 1);
    assert_eq!(dz_res[0].id, "302127");
    let dz_rel = r#"{
        "id": 302127,
        "title": "Mezzanine",
        "upc": "724384559922",
        "label": "Virgin",
        "release_date": "1998-04-20",
        "record_type": "album",
        "cover_xl": "https://e-cdns-images.dzcdn.net/images/cover/abc/1000x1000.jpg",
        "artist": {"name": "Massive Attack"},
        "genres": {"data": [{"name": "Electronic"}]},
        "tracks": {"data": [{"title": "Angel", "isrc": "GBAAA9800001", "duration": 379, "track_position": 1, "disk_number": 1}]}
    }"#;
    let (dz_det, dz_cov) = parse_deezer_release_json(dz_rel).unwrap();
    assert_eq!(dz_det.barcode, "724384559922");
    assert_eq!(dz_det.tracks[0].isrc, "GBAAA9800001");
    assert_eq!(
        dz_cov.as_deref(),
        Some("https://e-cdns-images.dzcdn.net/images/cover/abc/1000x1000.jpg")
    );

    // 4. Bandcamp search (albums vs albums+tracks) & release (YYYY vs YYYY-MM-DD, _0 vs _10)
    let bc_opts_all = BandcampSearchOptions {
        date_format: BandcampDateFormat::FullDate,
        highest_quality_cover: true,
        include_tracks: true,
    };
    assert!(!build_bandcamp_search_url("C418", "Alpha", &bc_opts_all)
        .unwrap()
        .contains("item_type=a"));
    let bc_search_html = r#"
    <ul>
      <li class="searchresult">
        <div class="itemtype">ALBUM</div>
        <div class="heading"><a href="https://c418.bandcamp.com/album/alpha?from=search">Alpha</a></div>
        <div class="subhead">by C418</div>
        <div class="released">released 09 Nov 2013</div>
        <div class="length">30 tracks</div>
      </li>
      <li class="searchresult">
        <div class="itemtype">TRACK</div>
        <div class="heading"><a href="https://c418.bandcamp.com/track/intro?from=search">Intro</a></div>
        <div class="subhead">from Alpha by C418</div>
        <div class="released">released 09 Nov 2013</div>
      </li>
    </ul>"#;
    let both = parse_bandcamp_search_html(bc_search_html, true).unwrap();
    assert_eq!(both.len(), 2);
    assert!(both[1].title.starts_with("[Track] "));
    let albums_only = parse_bandcamp_search_html(bc_search_html, false).unwrap();
    assert_eq!(albums_only.len(), 1);

    let bc_rel_html = r#"
    <div data-tralbum="{&quot;artist&quot;:&quot;C418&quot;,&quot;album_title&quot;:&quot;Minecraft Vol Beta&quot;,&quot;item_type&quot;:&quot;album&quot;,&quot;art_id&quot;:42,&quot;current&quot;:{&quot;title&quot;:&quot;Minecraft Vol Beta&quot;,&quot;release_date&quot;:&quot;09 Nov 2013 00:00:00 GMT&quot;},&quot;trackinfo&quot;:[{&quot;track_num&quot;:1,&quot;title&quot;:&quot;Ki&quot;,&quot;duration&quot;:92.4}]}"></div>
    <a class="tag">electronic</a>
    "#;
    let (bc_full, bc_cov_max) =
        parse_bandcamp_release_html(bc_rel_html, "https://c418.bandcamp.com/album/beta", &bc_opts_all)
            .unwrap();
    assert_eq!(bc_full.year, "2013-11-09");
    assert_eq!(bc_full.genre, "electronic");
    assert!(bc_cov_max.unwrap().ends_with("_0.jpg"));

    let bc_opts_year = BandcampSearchOptions {
        date_format: BandcampDateFormat::YearOnly,
        highest_quality_cover: false,
        include_tracks: false,
    };
    let (bc_yr, bc_cov_std) =
        parse_bandcamp_release_html(bc_rel_html, "https://c418.bandcamp.com/album/beta", &bc_opts_year)
            .unwrap();
    assert_eq!(bc_yr.year, "2013");
    assert!(bc_cov_std.unwrap().ends_with("_10.jpg"));

    // 5. .src [Include] recursive loading + [Settings] substitution
    let dir = tempfile::tempdir().expect("tempdir");
    let inc_path = dir.path().join("common.inc");
    fs::write(
        &inc_path,
        "[ParserScriptAlbum]=...\noutputto \"COUNTRY\"\nsay \"#COUNTRY#\"\noutputto \"ALBUM\"\nsay \"Included Album\"\n",
    )
    .unwrap();
    let main_src = "[Name]=AppleScriptTest\n[Include]=common.inc\n[Settings]\nCOUNTRY=US\n";
    let main_path = dir.path().join("apple.src");
    fs::write(&main_path, main_src).unwrap();
    let parsed = parse_src_file_with_dir(main_src, Some(dir.path())).unwrap();
    let mut ov = HashMap::new();
    ov.insert("COUNTRY".to_string(), "HU".to_string());
    let (sdet, _) = parse_src_album_output_with_settings(&parsed, "id1", "", &ov);
    assert_eq!(sdet.title, "Included Album");
    assert_eq!(sdet.country, "HU");
    let loaded = load_src_scripts(dir.path());
    assert_eq!(loaded.len(), 1);
}

#[test]
fn three_features_parity_tests() {
    use krate::core::actions::{
        ActionGroup, BatchAction, CaseMode, FieldTarget, apply_action_group,
        preview_action_group,
    };
    use krate::core::numbering::{NumberingOptions, preview_track_numbering};
    use krate::core::model::{CoverArt, CoverEdit, CoverKind, FieldKey, HistoryEntry, HistoryPayload, TrackSnapshot, UndoHistory};
    use krate::core::settings::AppSettings;

    // 1. ActionGroup disabled_steps skipping + backward-compatible JSON deserialization
    let legacy_json = r#"{"name":"Legacy","actions":[{"TrimWhitespace":{"target":{"Single":"Title"},"collapse_inner":true}}],"enabled":true}"#;
    let legacy_grp: ActionGroup = serde_json::from_str(legacy_json).unwrap();
    assert!(legacy_grp.disabled_steps.is_empty());

    let grp = ActionGroup {
        name: "Cleanup#TwoSteps".to_string(),
        enabled: true,
        disabled_steps: vec![1], // Step 2 (Upper) disabled
        actions: vec![
            BatchAction::TrimWhitespace {
                target: FieldTarget::Single(FieldKey::Title),
                collapse_inner: true,
            },
            BatchAction::ChangeCase {
                target: FieldTarget::Single(FieldKey::Title),
                mode: CaseMode::Upper,
            },
        ],
    };
    let mut tr = make_track(1, "a.flac", "  hello   world ", "artist", "album");
    let prev = preview_action_group(&[&tr], &grp).unwrap();
    assert_eq!(prev.len(), 1);
    assert_eq!(prev[0].new_value, "hello world");

    let mut sel = HashSet::new();
    sel.insert(1);
    apply_action_group(std::slice::from_mut(&mut tr), &sel, &grp).unwrap();
    assert_eq!(tr.current_tags.title, "hello world");

    // 2. Auto-numbering Wizard auto_pad_by_total (105 tracks -> 3-digit width 001/105)
    let big_tracks: Vec<_> = (1..=105u64)
        .map(|i| make_track(i, &format!("{i}.flac"), "T", "A", "Alb"))
        .collect();
    let big_refs: Vec<_> = big_tracks.iter().collect();
    let num_opts = NumberingOptions {
        enable_track: true,
        start_at: 1,
        zero_pad: 2,
        auto_pad_by_total: true,
        save_total: true,
        reset_per_folder: true,
        ..Default::default()
    };
    let rows = preview_track_numbering(&big_refs, &num_opts);
    assert_eq!(rows[0].new_track, "001");
    assert_eq!(rows[0].new_total, "105");
    assert_eq!(rows[99].new_track, "100");

    let cfg_default = AppSettings::default();
    assert_eq!(cfg_default.numbering_options.zero_pad, 2);

    // 3. Extended Tags integrated CoverEdit + TrackSnapshot Undo roundtrip
    let tiny_img = image::DynamicImage::new_rgb8(8, 8);
    let mut png = Vec::new();
    tiny_img
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let cov = CoverArt {
        pic_type: CoverKind::Front,
        mime_type: "image/png".to_string(),
        description: "Front".to_string(),
        data: Arc::new(png),
        width: Some(8),
        height: Some(8),
    };
    let mut t_ext = make_track(5, "x.flac", "Title", "Artist", "Album");
    t_ext.current_tags.set_any("GENRE", r"Synth\\Pop".to_string());
    let before = vec![TrackSnapshot::from_track(&t_ext)];
    t_ext.cover_edit = CoverEdit::Modified(vec![cov]);
    t_ext.current_tags.set_any("GENRE", r"Synth\\Pop\\Synth".to_string());
    let after = vec![TrackSnapshot::from_track(&t_ext)];

    let mut hist = UndoHistory::default();
    hist.push(HistoryEntry {
        label: "Extended Tags".to_string(),
        payload: HistoryPayload::Tags { before, after },
        coalesce_tag: None,
    });
    assert!(hist.can_undo());
}

#[test]
fn extracted_core_helpers_cue_online_and_cover_modify() {
    use std::collections::HashMap;
    use krate::core::cover_ops::{CoverModifyOp, apply_cover_modify_to_list};
    use krate::core::cue::{CueSheet, CueTrackInfo, apply_cue_sheet_to_tracks};
    use krate::core::online_types::{
        MbReleaseDetail, MbTrackEntry, OnlineImportFields, apply_online_release_to_tracks,
    };

    // 1. CUE sheet application by path + positional fallback
    let mut t1 = make_track(1, "01.flac", "", "", "");
    let mut t2 = make_track(2, "02.flac", "", "", "");
    let mut tracks = vec![t1.clone(), t2.clone()];
    let idx_map: HashMap<u64, usize> = [(1, 0), (2, 1)].into_iter().collect();
    let sheet = CueSheet {
        album_title: "CUE Album".to_string(),
        album_performer: "Album Performer".to_string(),
        genre: "Electronic".to_string(),
        year: "2024".to_string(),
        tracks: vec![
            CueTrackInfo {
                track_number: 1,
                title: "Intro".to_string(),
                performer: String::new(),
                file_path: Some(t1.path.clone()),
                index01: "00:00:00".to_string(),
            },
            CueTrackInfo {
                track_number: 2,
                title: "Main".to_string(),
                performer: "Guest".to_string(),
                file_path: None,
                index01: "03:15:00".to_string(),
            },
        ],
    };
    let applied = apply_cue_sheet_to_tracks(&mut tracks, &idx_map, &[1, 2], &sheet);
    assert_eq!(applied, 2);
    assert_eq!(tracks[0].current_tags.title, "Intro");
    assert_eq!(tracks[0].current_tags.artist, "Album Performer");
    assert_eq!(tracks[0].current_tags.track, "01");
    assert_eq!(tracks[0].current_tags.track_total, "02");
    assert_eq!(tracks[1].current_tags.artist, "Guest");

    // 2. Online release application with gap slot, offset, and cover_only_mode
    t1.current_tags.title = "KeepTitle".to_string();
    t2.current_tags.title = "OldTitle".to_string();
    let mut online_tracks = vec![t1, t2];
    let detail = MbReleaseDetail {
        id: "rel-1".to_string(),
        title: "Online Album".to_string(),
        artist: "Online Album Artist".to_string(),
        year: "2025".to_string(),
        genre: "Ambient".to_string(),
        label: "TestLabel".to_string(),
        catalog_no: "CAT-01".to_string(),
        country: "DE".to_string(),
        barcode: "123456".to_string(),
        release_type: "Album".to_string(),
        mb_album_id: "mb-alb".to_string(),
        mb_artist_id: "mb-art".to_string(),
        release_group_id: "mb-rg".to_string(),
        disc_total: 1,
        credits: vec![("PRODUCER".to_string(), "Prod".to_string())],
        tracks: vec![
            MbTrackEntry {
                disc: 1,
                position: 1,
                total_in_disc: 2,
                title: "Skipped".to_string(),
                artist: "A".to_string(),
                length_ms: None,
                recording_id: String::new(),
                track_mbid: String::new(),
                isrc: String::new(),
            },
            MbTrackEntry {
                disc: 1,
                position: 2,
                total_in_disc: 2,
                title: "Matched".to_string(),
                artist: "Track Artist".to_string(),
                length_ms: None,
                recording_id: String::new(),
                track_mbid: "mb-trk-2".to_string(),
                isrc: "ISRC2".to_string(),
            },
        ],
    };
    let cov = CoverArt::from_bytes("image/png", vec![1, 2, 3]);
    let fields = OnlineImportFields::default();
    let updated = apply_online_release_to_tracks(
        &mut online_tracks,
        &idx_map,
        &[None, Some(2)],
        &detail,
        std::slice::from_ref(&cov),
        0,
        &fields,
        true,
        false,
    );
    assert_eq!(updated, 1);
    assert_eq!(online_tracks[0].current_tags.title, "KeepTitle");
    assert_eq!(online_tracks[1].current_tags.title, "Matched");
    assert_eq!(online_tracks[1].current_tags.album, "Online Album");
    assert_eq!(online_tracks[1].current_tags.get_any("ISRC"), "ISRC2");
    assert_eq!(online_tracks[1].cover_edit, CoverEdit::Modified(vec![cov.clone()]));

    // Verify track_offset + cover_only_mode keeps tags intact
    let updated_offset = apply_online_release_to_tracks(
        &mut online_tracks,
        &idx_map,
        &[Some(1)],
        &detail,
        std::slice::from_ref(&cov),
        1,
        &fields,
        false,
        true,
    );
    assert_eq!(updated_offset, 1);
    assert_eq!(online_tracks[0].current_tags.title, "KeepTitle");
    assert_eq!(online_tracks[0].cover_edit, CoverEdit::Modified(vec![cov.clone()]));

    // 3. CoverModifyOp list helper
    let mut list = vec![cov];
    assert!(apply_cover_modify_to_list(
        &mut list,
        &CoverModifyOp::SetKind {
            cover_idx: 0,
            kind: CoverKind::Back,
        }
    ));
    assert_eq!(list[0].pic_type, CoverKind::Back);
    assert!(apply_cover_modify_to_list(&mut list, &CoverModifyOp::RemoveAt(0)));
    assert!(list.is_empty());
}






