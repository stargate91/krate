use super::common::*;

#[test]
fn test_supported_extensions() {
    assert!(is_supported_audio(Path::new("song.mp3")));
    assert!(is_supported_audio(Path::new("song.FLAC")));
    assert!(is_supported_audio(Path::new("song.opus")));
    assert!(!is_supported_audio(Path::new("cover.jpg")));
    assert!(!is_supported_audio(Path::new("readme.txt")));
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

    let resized =
        adjust_cover_image_fmt(&covers[0], Some(1), CoverTargetFormat::Jpeg, 85).expect("adjust to jpeg");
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
        library: LibraryScanOptions::default(),
    });

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut loaded_tracks = Vec::new();
    let mut finished = false;
    while Instant::now() < deadline {
        if let Some(ev) = worker.poll_event().unwrap() {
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
fn phase6_asf_matroska_flac_id3v2_wav_and_chapters_work() {
    use krate::core::io::asf::{read_asf_tags, save_asf_tags};
    use krate::core::io::{ReadOptions, SaveOptions, read_track_with_options, read_tracks_with_chapters, save_track_with_options};
    use krate::core::io::extract_mp4_chapters;
    use krate::core::io::matroska::{read_matroska_tags, save_matroska_tags};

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
        // Chapters element: EditionEntry (0x45B9) -> two ChapterAtom (0xB6)
        let ch1 = [
            build_ebml(0x91, &0u64.to_be_bytes()),
            build_ebml(0x92, &60_000_000_000u64.to_be_bytes()),
            build_ebml(0x80, &build_ebml(0x85, b"Opening")),
        ]
        .concat();
        let ch2 = [
            build_ebml(0x91, &60_000_000_000u64.to_be_bytes()),
            build_ebml(0x92, &150_000_000_000u64.to_be_bytes()),
            build_ebml(0x80, &build_ebml(0x85, b"Finale")),
        ]
        .concat();
        let edition = build_ebml(0x45B9, &[build_ebml(0xB6, &ch1), build_ebml(0xB6, &ch2)].concat());
        let chapters = build_ebml(0x1043A770, &edition);
        let segment = build_ebml(0x18538067, &chapters);
        let header = build_ebml(0x1A45DFA3, &build_ebml(0x4282, b"matroska"));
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
        let ropts = ReadOptions {
            list_chapters_as_files: true,
            ..Default::default()
        };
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

        let mp4_chaps = extract_mp4_chapters(&mp4_path).unwrap();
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
        options: ReadOptions::default(),
        library: LibraryScanOptions {
            enabled: true,
            include_dirs: vec![music_dir.clone()],
            db_path: Some(db_path.clone()),
        },
    });

    let mut collected = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        while let Some(ev) = worker.poll_event().unwrap() {
            match ev {
                WorkerEvent::ScanBatch { tracks, .. } => collected.extend(tracks),
                WorkerEvent::ScanFinished { .. } if collected.len() == 2 => {
                    break;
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
        options: ReadOptions::default(),
        library: LibraryScanOptions {
            enabled: true,
            include_dirs: vec![music_dir.clone()],
            db_path: Some(db_path.clone()),
        },
    });
    let mut finished = false;
    let deadline2 = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline2 && !finished {
        while let Some(ev) = worker.poll_event().unwrap() {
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
fn ape_ext_flac_opt_id3v2_frames_and_asf_mkv_mappings_work() {
    use krate::core::io::ape_ext::{
        is_ape_ext_path, read_ape_ext_tags, save_ape_ext_tags, strip_ape_ext_tags,
    };
    use krate::core::io::asf::{read_asf_tags_with_mappings, save_asf_tags_with_mappings};
    use krate::core::io::matroska::{
        read_matroska_tags_with_mappings, save_matroska_tags_with_mappings,
    };
    use krate::core::io::{
        ID3V1_GENRES, compute_tag_size_breakdown, id3v1_truncation_warnings, optimize_flac_file,
    };

    let dir = tempfile::tempdir().expect("tempdir");

    for ext in ["tak", "tta", "ofr", "ofs", "webm", "m4v", "aifc", "mp1", "mp2"] {
        assert!(
            is_supported_audio(Path::new(&format!("track.{ext}"))),
            "expected {ext} supported"
        );
    }

    let tak_path = dir.path().join("lossless.tak");
    fs::write(&tak_path, b"tBaK\x00\x00\x00\x00DUMMYAUDIOBYTES").unwrap();
    assert!(is_ape_ext_path(&tak_path));
    let tak_tags = TagData {
        title: "TAK Song".to_string(),
        artist: "TAK Artist".to_string(),
        ..Default::default()
    };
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
    let mut warn_track = make_track(98, "warn.mp3", &"A".repeat(35), "Artist", "Album");
    warn_track.path = dir.path().join("warn.mp3");
    assert!(!id3v1_truncation_warnings(&warn_track).is_empty());

    // ID3v2 WXXX + multi-language USLT + COMM + UFID
    let mp3_adv = dir.path().join("adv_id3v2.mp3");
    write_minimal_mp3(&mp3_adv);
    let mut adv_tr = read_track(&mp3_adv, 99).unwrap();
    adv_tr
        .current_tags
        .set_any("WXXX:BANDCAMP", "https://artist.bandcamp.com".to_string());
    adv_tr
        .current_tags
        .set_any("UNSYNCEDLYRICS:HUN:VERS", "Magyar sor".to_string());
    adv_tr
        .current_tags
        .set_any("COMMENT:DEU:NOTE", "Deutsch Note".to_string());
    adv_tr
        .current_tags
        .set_any("UFID:HTTP://MUSICBRAINZ.ORG", "mbid-1234".to_string());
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
        adv_reloaded
            .current_tags
            .get_any("UFID:HTTP://MUSICBRAINZ.ORG"),
        "mbid-1234"
    );

    // ASF & Matroska FieldMappingRule
    let asf_path = dir.path().join("mapped.wma");
    {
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
    let mut asf_tags = TagData {
        title: "WMA Song".to_string(),
        ..Default::default()
    };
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
    let header = build_ebml(0x1A45DFA3, &build_ebml(0x4282, b"matroska"));
    let segment = build_ebml(0x18538067, &[]);
    fs::write(&mkv_path, [header, segment].concat()).unwrap();
    let mkv_rules = vec![FieldMappingRule {
        tag_family: TagFamily::Matroska,
        source_field: "MKV_NOTE".to_string(),
        target_field: "MAPPED_NOTE".to_string(),
    }];
    let mut mkv_tags = TagData {
        title: "MKA Mapped".to_string(),
        ..Default::default()
    };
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
}

