use super::common::*;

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

    let case_act = BatchAction::ChangeCaseCustom {
        target: FieldTarget::Single(FieldKey::Title),
        mode: CaseMode::TitleCase,
        word_delimiters: String::new(),
        preserve_uppercase: false,
        sentence_first_only: false,
    };
    apply_batch_action(&mut tracks, &selected, &case_act).unwrap();
    assert_eq!(tracks[0].current_tags.title, "My Song");

    let fmt_act = BatchAction::FormatAnyField {
        field_name: "ALBUMARTIST".to_string(),
        template: "%artist%".to_string(),
        pad_track: true,
    };
    apply_batch_action(&mut tracks, &selected, &fmt_act).unwrap();
    assert_eq!(tracks[0].current_tags.album_artist, "the band");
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
fn test_locales_en_json_deserializes() {
    let s = Locale::En.strings();
    assert!(!s.menu_file.is_empty());
    assert_eq!(s.field_label(FieldKey::Title), "Title");
    assert_eq!(s.column_label(ColumnId::FileName), "Filename");

    let raw = include_str!("../../locales/en.json");
    let parsed = Locale::validate_json(raw).expect("locales/en.json must deserialize cleanly");
    assert_eq!(parsed.btn_save, "Save");

    let raw_hu = include_str!("../../locales/hu.json");
    let parsed_hu = Locale::validate_json(raw_hu).expect("locales/hu.json must deserialize cleanly");
    assert_eq!(parsed_hu.btn_save, "Mentés");
    assert_eq!(Locale::Hu.strings().menu_file, "Fájl");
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

    let fn_act = BatchAction::ChangeCaseCustom {
        target: FieldTarget::Filename,
        mode: CaseMode::Upper,
        word_delimiters: String::new(),
        preserve_uppercase: false,
        sentence_first_only: false,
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
    cfg.ui.locale = Locale::En;
    cfg.presets.external_tools.push(ExternalToolDef {
        name: "Audacity".to_string(),
        executable: "audacity".to_string(),
        args_template: "\"%_path%\"".to_string(),
        for_all_selected: false,
    });
    let _json = cfg.export_settings_json().unwrap();
    let cfg = AppSettings::default();
    assert_eq!(
        cfg.ui
            .column_defs
            .iter()
            .find(|c| c.builtin_id == Some(ColumnId::FileName))
            .and_then(|c| c.edit_field.as_deref()),
        Some("_FILENAME")
    );
}


#[test]
fn cue_partitioned_export_and_natural_loop_work() {
    // 1. Natural numeric sorting in $loop(%track%)
    let mut t10 = make_track(1, "10.flac", "Ten", "Art", "Alb");
    t10.current_tags.track = "10".to_string();
    let mut t2 = make_track(2, "02.flac", "Two", "Art", "Alb");
    t2.current_tags.track = "2".to_string();
    let mut t1 = make_track(3, "01.flac", "One", "Art", "Alb");
    t1.current_tags.track = "1".to_string();
    let loop_out = render_export_script(&[&t10, &t2, &t1], "$loop(%track%)%track%:%title%\n$loopend()");
    assert_eq!(loop_out.content, "01:One\n02:Two\n10:Ten\n");

    // 2. Full CUE sheet metadata parsing + Partitioned Export + M3U UTF-8 bytes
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

    let mut utf8_tr = make_track(9, "01.mp3", "Őrült", "Árpád", "Alb");
    utf8_tr.path = dir.path().join("01.mp3");
    let m3u_bytes = render_playlist_bytes(
        &[&utf8_tr],
        &dir.path().join("pl.m3u"),
        &PlaylistOptions {
            format: PlaylistFormat::M3u,
            relative_paths: true,
            title_template: "%artist% - %title%".to_string(),
        },
    );
    assert!(String::from_utf8(m3u_bytes).unwrap().contains("Árpád - Őrült"));
}


#[test]
fn extracted_core_helpers_cue_online_and_cover_modify() {
    use std::collections::HashMap;
    use krate::core::actions::{CoverModifyOp, apply_cover_modify_to_list};
    use krate::core::cue::{CueSheet, CueTrackInfo, apply_cue_sheet_to_tracks};
    use krate::core::online_match::apply_online_release_to_tracks;
    use krate::core::online_types::{MbReleaseDetail, MbTrackEntry, OnlineImportFields};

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
        ..Default::default()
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

#[test]
fn preview_tag_to_tag_and_folder_grouping_work() {
    use krate::core::actions::{
        ActionGroup, BatchAction, CaseMode, FieldTarget, group_action_groups_by_folder,
    };
    use krate::core::pattern::preview_tag_to_tag;

    let mut t1 = make_track(1, "01.flac", "Song One", "Artist A", "Album X");
    t1.path = std::path::PathBuf::from("/music/Artist/01.flac");
    t1.current_tags.track = "1".to_string();
    t1.current_tags.year = "2024".to_string();
    let refs = vec![&t1];

    let tag_rows = preview_tag_to_tag(&refs, "ALBUMARTIST", "%artist%", &[]);
    assert_eq!(tag_rows.len(), 1);
    assert!(tag_rows[0].changed);
    assert_eq!(tag_rows[0].new_value, "Artist A");

    let fname_rows = preview_tag_to_tag(&refs, "_FILENAME", "%track% - %title%", &[]);
    assert_eq!(fname_rows.len(), 1);
    assert!(fname_rows[0].changed);
    assert_eq!(fname_rows[0].old_value, "01.flac");
    assert_eq!(fname_rows[0].new_value, "01 - Song One.flac");

    let dir_rows = preview_tag_to_tag(&refs, "_DIRECTORY", "%year% - %album%", &[]);
    assert_eq!(dir_rows.len(), 1);
    assert!(dir_rows[0].changed);
    assert!(dir_rows[0].new_value.ends_with("2024 - Album X"));

    let sample_act = BatchAction::ChangeCaseCustom {
        target: FieldTarget::AllTextFields,
        mode: CaseMode::TitleCase,
        word_delimiters: String::new(),
        preserve_uppercase: false,
        sentence_first_only: false,
    };
    let groups = vec![
        ActionGroup {
            name: "Cleanup # Trim".to_string(),
            actions: vec![sample_act.clone()],
            enabled: true,
            disabled_steps: Vec::new(),
        },
        ActionGroup {
            name: "Cleanup # Case".to_string(),
            actions: vec![sample_act.clone()],
            enabled: true,
            disabled_steps: Vec::new(),
        },
        ActionGroup {
            name: "Standalone".to_string(),
            actions: vec![sample_act],
            enabled: true,
            disabled_steps: Vec::new(),
        },
    ];
    let grouped = group_action_groups_by_folder(&groups);
    assert_eq!(grouped.folders.get("Cleanup").map(Vec::len), Some(2));
    assert_eq!(grouped.root_groups.len(), 1);
    assert_eq!(grouped.root_groups[0].name, "Standalone");
}

#[test]
fn case_options_zip_backup_and_cli_parsing_work() {
    use krate::core::actions::{
        ActionGroup, preview_action_group, to_sentence_case_with_options,
        to_title_case_with_options,
    };
    use krate::core::platform::parse_cli_args;
    use krate::core::zip_io::{read_zip_entries, write_zip_stored};

    let dir = tempfile::tempdir().expect("tempdir");

    assert_eq!(
        to_title_case_with_options("dj tiesto in USA", "", true),
        "Dj Tiesto In USA"
    );
    assert_eq!(
        to_sentence_case_with_options("hello. world", true),
        "Hello. world"
    );
    let broken_utf8 = String::from_utf8(
        "Árvíztűrő"
            .as_bytes()
            .iter()
            .flat_map(|&b| char::from(b).to_string().into_bytes())
            .collect::<Vec<u8>>(),
    )
    .unwrap();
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

    let entries = vec![
        ("krate_settings.json".to_string(), b"{\"ok\":true}".to_vec()),
        ("export/demo.txt".to_string(), b"%title%\n".to_vec()),
    ];
    let zip_bytes = write_zip_stored(&entries);
    let parsed_entries = read_zip_entries(&zip_bytes).unwrap();
    assert_eq!(parsed_entries, entries);

    let cli_file = dir.path().join("sample.flac");
    fs::write(&cli_file, b"fLaC").unwrap();
    let cli = parse_cli_args([
        "--portable".to_string(),
        "--append".to_string(),
        "--folder".to_string(),
        dir.path().display().to_string(),
        "--file".to_string(),
        cli_file.display().to_string(),
    ]);
    assert!(cli.portable);
    assert!(cli.append);
    assert_eq!(cli.paths, vec![dir.path().to_path_buf(), cli_file]);
}

#[test]
fn quick_actions_full_parity_tests() {
    use krate::core::actions::{
        BatchAction, CoverBatchAction, CoverExportOverwrite, FieldTarget,
        apply_batch_action, convert_codepage_str, preview_batch_action,
    };
    use krate::core::cover_files::resolve_cover_import_path;
    use krate::core::cover_ops::{CoverTargetFormat, adjust_cover_image_with_budget};
    use krate::core::export::{
        PlaylistFormat, PlaylistOptions, export_metadata_with_options,
        generate_playlists_with_options,
    };
    use krate::core::model::{CoverArt, CoverEdit, CoverKind, FieldKey};
    use krate::worker::{WorkerCommand, WorkerEvent, WorkerHandle};

    let dir = tempfile::tempdir().expect("tempdir");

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

    tr.current_tags
        .set_any("GENRE", r"Rock\\Pop\\rock\\Jazz".to_string());
    let merge_dedup = BatchAction::MergeDuplicateFields {
        field_name: "GENRE".to_string(),
        separator: "; ".to_string(),
        remove_duplicates: true,
    };
    apply_batch_action(std::slice::from_mut(&mut tr), &sel, &merge_dedup).unwrap();
    assert_eq!(tr.current_tags.genre, "Rock; Pop; Jazz");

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
    assert_eq!(tr.current_tags.get_any("UNSYNCEDLYRICS"), "Árvíztűrő sor");

    assert!(convert_codepage_str("hello", "system-ansi").is_ok());
    assert!(convert_codepage_str("hello", "gbk").is_ok());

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
        if let Some(ev) = worker.poll_event().unwrap() {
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
        if let Some(WorkerEvent::CoverBatchFinished { .. }) = worker.poll_event().unwrap() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(cov_dir.join("dup_out_1.png").exists());
    assert!(!cov_dir.join("dup_out_2.png").exists());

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
        },
        "%track%",
        false,
    )
    .unwrap();
    let pl_text = fs::read_to_string(&sorted_pl).unwrap();
    let pos_2 = pl_text.find("2:Beta").unwrap();
    let pos_10 = pl_text.find("10:Alpha").unwrap();
    assert!(pos_2 < pos_10);
}

#[test]
fn disabled_steps_auto_pad_numbering_and_cover_history_work() {
    use krate::core::actions::{
        ActionGroup, BatchAction, CaseMode, FieldTarget, apply_action_group,
        preview_action_group,
    };
    use krate::core::model::{
        CoverArt, CoverEdit, CoverKind, FieldKey, HistoryEntry, HistoryPayload, TrackSnapshot,
        UndoHistory,
    };
    use krate::core::numbering::{NumberingOptions, preview_track_numbering};
    use krate::core::settings::AppSettings;

    let legacy_json = r#"{"name":"Legacy","actions":[{"TrimWhitespace":{"target":{"Single":"Title"},"collapse_inner":true}}],"enabled":true}"#;
    assert!(serde_json::from_str::<ActionGroup>(legacy_json).is_err());

    let grp = ActionGroup {
        name: "Cleanup#TwoSteps".to_string(),
        enabled: true,
        disabled_steps: vec![1],
        actions: vec![
            BatchAction::TrimWhitespace {
                target: FieldTarget::Single(FieldKey::Title),
                collapse_inner: true,
            },
            BatchAction::ChangeCaseCustom {
                target: FieldTarget::Single(FieldKey::Title),
                mode: CaseMode::Upper,
                word_delimiters: String::new(),
                preserve_uppercase: false,
                sentence_first_only: false,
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
    assert_eq!(cfg_default.patterns.numbering_options.zero_pad, 2);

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
    t_ext
        .current_tags
        .set_any("GENRE", r"Synth\\Pop\\Synth".to_string());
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
fn fail_fast_and_logging_hardening() {
    use krate::core::actions::{CoverModifyOp, apply_cover_modify_to_list};
    use krate::core::config_backup::import_full_config_zip;
    use krate::core::date::format_unix_date;
    use krate::core::deezer::{parse_deezer_release_json, parse_deezer_search_json};
    use krate::core::filter::matches_filter;
    use krate::core::fs_ops::move_track_to_dir;
    use krate::core::io::compute_file_md5;
    use krate::core::library_db::LibraryDb;
    use krate::core::logging::redact_secrets;
    use krate::core::pattern::preview_tag_to_tag;
    use krate::core::websources::{WebSourceDef, parse_websource_release_json};
    use krate::core::zip_io::write_zip_stored;

    let dir = tempfile::tempdir().unwrap();

    // 1. move_track_to_dir fails fast instead of overwriting existing target
    let src_dir = dir.path().join("src_dir");
    let dest_dir = dir.path().join("dest_dir");
    fs::create_dir_all(&src_dir).unwrap();
    fs::create_dir_all(&dest_dir).unwrap();
    let src_file = src_dir.join("song.mp3");
    let existing_dest = dest_dir.join("song.mp3");
    fs::write(&src_file, b"source-data").unwrap();
    fs::write(&existing_dest, b"existing-data").unwrap();
    let move_err = move_track_to_dir(&src_file, &dest_dir).unwrap_err();
    assert!(move_err.contains("already exists"));
    assert_eq!(fs::read(&src_file).unwrap(), b"source-data");
    assert_eq!(fs::read(&existing_dest).unwrap(), b"existing-data");

    // 2. import_full_config_zip fails fast when krate_settings.json is missing or path is unsafe
    let no_settings_zip = dir.path().join("no_settings.zip");
    fs::write(
        &no_settings_zip,
        write_zip_stored(&[("notes/readme.txt".to_string(), b"hi".to_vec())]),
    )
    .unwrap();
    let missing_err = import_full_config_zip(&no_settings_zip).unwrap_err();
    assert!(missing_err.contains("krate_settings.json"));

    let unsafe_zip = dir.path().join("unsafe.zip");
    fs::write(
        &unsafe_zip,
        write_zip_stored(&[("../evil.txt".to_string(), b"x".to_vec())]),
    )
    .unwrap();
    let unsafe_err = import_full_config_zip(&unsafe_zip).unwrap_err();
    assert!(unsafe_err.contains("Unsafe"));

    // 3. CoverModifyOp::RemoveAt out-of-bounds preserves existing covers instead of clearing them
    let art = CoverArt::from_bytes_typed(CoverKind::Front, "image/jpeg", vec![1, 2, 3]);
    let mut covers = vec![art.clone(), art.clone()];
    assert!(!apply_cover_modify_to_list(&mut covers, &CoverModifyOp::RemoveAt(5)));
    assert_eq!(covers.len(), 2);
    assert!(apply_cover_modify_to_list(&mut covers, &CoverModifyOp::RemoveAt(0)));
    assert_eq!(covers.len(), 1);
    assert!(apply_cover_modify_to_list(&mut covers, &CoverModifyOp::RemoveAt(0)));
    assert!(covers.is_empty());

    // 4. Deezer API error payloads fail fast instead of returning empty success
    let dz_err = parse_deezer_search_json(r#"{"error":{"type":"OAuthException","message":"Quota limit","code":4}}"#).unwrap_err();
    assert!(dz_err.contains("Quota limit"));
    let dz_rel_err = parse_deezer_release_json(r#"{"error":{"type":"DataException","message":"no data","code":800}}"#).unwrap_err();
    assert!(dz_rel_err.contains("no data"));

    // 5. Malformed incomplete filter clause does not silently match everything
    let tr = make_track(99, "song.mp3", "Title", "Artist", "Album");
    assert!(!matches_filter(&tr, "artist IS", false));

    // 6. Secret redaction masks AcoustID/Discogs credentials
    let redacted = redact_secrets(
        "https://api.acoustid.org/v2/lookup?client=SECRET123&token=TOK456&format=json",
    );
    assert!(!redacted.contains("SECRET123"));
    assert!(!redacted.contains("TOK456"));
    assert!(redacted.contains("client=***"));
    assert!(redacted.contains("token=***"));

    // 7. LibraryDb::upsert_batch preserves cover hashes when covers is None
    let db_path = dir.path().join("batch_cov.db");
    let mut db = LibraryDb::open(&db_path).unwrap();
    let flac_p = dir.path().join("cov.flac");
    write_minimal_flac(&flac_p);
    let mut cov_tr = make_track(101, "cov.flac", "T", "A", "Alb");
    cov_tr.path = flac_p.clone();
    cov_tr.original_cover_count = 1;
    let art_png = CoverArt::from_bytes("image/png", minimal_1x1_png());
    db.upsert_batch(&[(&cov_tr, Some(std::slice::from_ref(&art_png)))]).unwrap();
    cov_tr.current_tags.title = "T2".to_string();
    db.upsert_batch(&[(&cov_tr, None)]).unwrap();
    assert_eq!(db.get_covers(&flac_p).unwrap().len(), 1);

    // 8. compute_file_md5 fails fast on missing file or WAV missing data chunk
    assert!(compute_file_md5(&dir.path().join("missing.flac"), false).is_err());
    let bad_wav = dir.path().join("bad.wav");
    fs::write(&bad_wav, b"RIFF\x04\x00\x00\x00WAVE").unwrap();
    assert!(compute_file_md5(&bad_wav, true).is_err());

    // 9. format_unix_date single-pass does not corrupt words containing 'mm'/'ss'
    assert_eq!(format_unix_date("Summer %Y", 1_700_000_000), "Summer 2023");

    // 10. AcoustID missing status fails fast; WebSource missing release_object_path fails fast
    assert!(parse_acoustid_json("{}").is_err());
    assert!(
        parse_acoustid_json(r#"{"status":"error","error":{"code":4,"message":"bad key"}}"#)
            .unwrap_err()
            .contains("bad key")
    );
    let ws = builtin_web_sources().into_iter().next().unwrap();
    let ws_bad = WebSourceDef {
        name: "TestWS".to_string(),
        ..ws
    };
    assert!(parse_websource_release_json(&ws_bad, "1", r#"{"other":{}}"#).is_err());

    // 11. Tag-to-Tag invalid _DIRECTORY surfaces error instead of silent fallback
    let mut t2t_tr = make_track(102, "x.flac", "T", "A", "Alb");
    t2t_tr.path = dir.path().join("x.flac");
    let rows = preview_tag_to_tag(&[&t2t_tr], "_DIRECTORY", "   ", &[]);
    assert!(rows[0].error.is_some());

    // 12. AppSettings favorite_directory roundtrip + move_selected_to_top + Mp3tag menu locales
    let mut fav_cfg = AppSettings::default();
    fav_cfg.presets.favorite_directory = Some(dir.path().display().to_string());
    let fav_json = fav_cfg.export_settings_json().unwrap();
    let fav_back = AppSettings::import_settings_json(&fav_json).unwrap();
    assert_eq!(
        fav_back.presets.favorite_directory,
        fav_cfg.presets.favorite_directory
    );

    let mut ws_move = krate::core::workspace::WorkspaceState {
        tracks: vec![
            make_track(1, "a.flac", "A", "Art", "Alb"),
            make_track(2, "b.flac", "B", "Art", "Alb"),
            make_track(3, "c.flac", "C", "Art", "Alb"),
        ],
        ..Default::default()
    };
    ws_move.rebuild_track_index();
    ws_move.refresh_visible_view(&fav_cfg, false);
    ws_move.selected_ids.insert(3);
    ws_move.move_selected_to_top();
    assert_eq!(ws_move.tracks[0].id, 3);

    assert_eq!(Locale::En.strings().menu_tag_sources, "Tag Sources");
    assert_eq!(Locale::Hu.strings().menu_tag_sources, "Tag Források");
}







