use super::common::*;

#[test]
fn mp3tag_full_parity_phases1_to_7() {
    use krate::core::actions::{
        ActionGroup, delete_action_group_mta, load_mta_action_groups_from_dir,
        preview_action_group, sync_action_group_mta, to_sentence_case_with_options,
        to_title_case_with_options,
    };
    use krate::core::io::ape_ext::{
        is_ape_ext_path, read_ape_ext_tags, save_ape_ext_tags, strip_ape_ext_tags,
    };
    use krate::core::io::asf::{read_asf_tags_with_mappings, save_asf_tags_with_mappings};
    use krate::core::export::{ExportRenderContext, render_export_script_with_context};
    use krate::core::sort::compare_tracks_multi_with_options;
    use krate::core::fs_ops::{move_companion_files_between_dirs, optimize_flac_file};
    use krate::core::io::{ID3V1_GENRES, id3v1_truncation_warnings};
    use krate::core::io::matroska::{read_matroska_tags_with_mappings, save_matroska_tags_with_mappings};
    use krate::core::online_match::auto_align_by_title;
    use krate::core::online_types::MbTrackEntry;
    use krate::core::date::format_unix_date;
    use krate::core::io::compute_tag_size_breakdown;
    use krate::core::pattern::{
        TemplateContext, decode_text_bytes_lossy, eval_template_ctx, levenshtein_distance,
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

