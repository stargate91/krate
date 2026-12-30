use super::common::*;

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

    let out = eval_template_ctx(
        TemplateContext::from_tags(&t.current_tags, false),
        "$num(%track%, 3) - $upper($if(%albumartist%,%albumartist%,%artist%)) - $lower(%title%)",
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
        eval_template_ctx(
            TemplateContext::from_tags(&t.current_tags, false),
            "$if($grtr(%year%,1990),modern,classic)"
        ),
        "modern"
    );
    assert_eq!(
        eval_template_ctx(
            TemplateContext::from_tags(&t.current_tags, false),
            "$caps(hello-world/(remix),-/())"
        ),
        "Hello-World/(Remix)"
    );
    t.current_tags.set_any("GENRE", "Rock\\\\Electronic\\\\Indie".to_string());
    assert_eq!(
        eval_template_ctx(
            TemplateContext::from_tags(&t.current_tags, false),
            "$meta_sep(GENRE, ; ) | $meta(GENRE, 1)"
        ),
        "Rock ; Electronic ; Indie | Electronic"
    );
    assert_eq!(
        eval_template_ctx(TemplateContext::from_tags(&t.current_tags, false), "$pad(7, 3)"),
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
fn workspace_state_filter_sort_manual_order_remove_and_history_work() {
    use krate::core::model::HistoryPayload;
    use krate::core::settings::ColumnId;
    use krate::core::workspace::WorkspaceState;

    let mut ws = WorkspaceState::default();
    let settings = AppSettings::default();
    let t1 = make_track(1, "01.flac", "Zeta", "Artist B", "Alb");
    let t2 = make_track(2, "02.flac", "Alpha", "Artist A", "Alb");
    let t3 = make_track(3, "03.flac", "Beta", "Artist A", "Alb");

    ws.append_scanned_batch(vec![t1, t2, t3], settings.ui.show_filter_bar, settings.ui.show_only_dirty);
    assert_eq!(ws.tracks.len(), 3);
    assert_eq!(ws.visible_indices.len(), 3);

    // Sort by Title ascending
    let title_col = settings
        .ui
        .column_defs
        .iter()
        .find(|c| c.builtin_id == Some(ColumnId::Title))
        .unwrap()
        .clone();
    ws.push_sort_column(&title_col, false);
    ws.refresh_visible_view(&settings, false);
    let ordered_titles: Vec<&str> = ws
        .visible_indices
        .iter()
        .map(|&i| ws.tracks[i].current_tags.title.as_str())
        .collect();
    assert_eq!(ordered_titles, vec!["Alpha", "Beta", "Zeta"]);

    // Filter down to Artist A and verify target_tracks_for_tool
    ws.filter_query = "artist:\"Artist A\"".to_string();
    ws.refresh_visible_view(&settings, false);
    assert_eq!(ws.visible_indices.len(), 2);
    assert_eq!(ws.target_tracks_for_tool().len(), 2);

    // Clear filter, move bottom row up in manual mode
    ws.filter_query.clear();
    ws.refresh_visible_view(&settings, false);
    ws.selected_ids.insert(1); // "Zeta" (currently at vis_idx 2)
    ws.move_selected_rows(-1);
    assert!(ws.manual_order_mode);
    let titles_after_move: Vec<&str> = ws
        .visible_indices
        .iter()
        .map(|&i| ws.tracks[i].current_tags.title.as_str())
        .collect();
    assert_eq!(titles_after_move, vec!["Alpha", "Zeta", "Beta"]);

    // Remove selected from list and undo remove
    assert_eq!(ws.remove_selected_from_list(), 1);
    assert_eq!(ws.tracks.len(), 2);
    assert_eq!(ws.undo_remove_from_list(), Some(1));
    assert_eq!(ws.tracks.len(), 3);
    assert!(ws.track_by_id(1).is_some());

    // Snapshot history push & apply
    let before = ws.capture_snapshots(&[1]);
    ws.track_by_id_mut(1).unwrap().current_tags.title = "Edited".to_string();
    ws.push_tag_history("Edit Title", before, None);
    assert_eq!(ws.dirty_count(), 1);
    if let Some(entry) = ws.history.pop_undo()
        && let HistoryPayload::Tags { before, .. } = entry.payload
    {
        ws.apply_snapshots(&before);
    }
    assert_eq!(ws.track_by_id(1).unwrap().current_tags.title, "Zeta");
    assert_eq!(ws.dirty_count(), 0);
}

#[test]
fn scripting_functions_placeholders_rename_rules_and_natural_sort_work() {
    use krate::core::date::format_unix_date;
    use krate::core::export::{ExportRenderContext, render_export_script_with_context};
    use krate::core::fs_ops::move_companion_files_between_dirs;
    use krate::core::io::compute_tag_size_breakdown;
    use krate::core::pattern::{
        TemplateContext, decode_text_bytes_lossy, eval_template_ctx, levenshtein_distance,
        preview_filename_to_filename_with_rules, preview_tag_to_filename_with_rules,
        sanitize_segment_with_rules,
    };
    use krate::core::sort::compare_tracks_multi_with_options;

    let dir = tempfile::tempdir().expect("tempdir");

    assert_eq!(levenshtein_distance("kitten", "sitting"), 3);
    assert_eq!(
        format_unix_date("%Y-%m-%d %H:%M", 1_700_000_000),
        "2023-11-14 22:13"
    );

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

    // Custom illegal char replacement, companion files move, %1..%9 F2F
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
    let f2f_prev =
        preview_filename_to_filename(&[&f2f_tr], "%1 - %2 - %3", "%2 - %1 - %3").unwrap();
    assert!(
        f2f_prev[0]
            .new_name
            .starts_with("Artist Nine - 03 - Song Title")
    );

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

    // Natural sorting option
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
        std::cmp::Ordering::Greater
    );
    assert_eq!(
        compare_tracks_multi_with_options(&t_2, &t_10, &sort_spec, &[], true),
        std::cmp::Ordering::Less
    );
}

#[test]
fn mp3tag_filter_bar_functions_info_fields_and_history_work() {
    use krate::core::settings::{AppSettings, FilterHistoryEntry};

    let mut tr = make_track(100, "01.flac", "Bohemian Rhapsody", "Hidden Orchestra", "Archipelago");
    tr.current_tags.disc = "2".to_string();
    tr.current_tags.set_any("LYRICS", "Instrumental track".to_string());
    tr.current_tags.set_any("CONTENTGROUP", "Live Session".to_string());
    tr.file_size_bytes = 2_097_152; // 2048 KB / 2.00 MB

    // New functions: $fmtNum, $ord, $sort, $strrstr, $uuid, $getEnv
    assert_eq!(format_track_template(&tr, 1, 1, "$fmtNum(1234567)", false), "1,234,567");
    assert_eq!(format_track_template(&tr, 1, 1, "$fmtNum(-1234.50)", false), "-1,234.50");
    assert_eq!(format_track_template(&tr, 1, 1, "$ord(A)", false), "65");
    assert_eq!(format_track_template(&tr, 1, 1, "$sort(c;a;b,;)", false), "a;b;c");
    assert_eq!(format_track_template(&tr, 1, 1, "$strrstr(ababa,ba)", false), "4");
    let uid = format_track_template(&tr, 1, 1, "$uuid()", false);
    assert_eq!(uid.len(), 36);
    assert_eq!(uid.chars().nth(14), Some('4'));

    // New info placeholders
    assert_eq!(
        format_track_template(&tr, 1, 1, "%_file_size_bytes%|%_file_size_kb%|%_file_size_mb%", false),
        "2097152|2048|2.00"
    );
    assert_eq!(
        format_track_template(&tr, 1, 1, "%discnumber%|%unsyncedlyrics%|%grouping%", false),
        "2|Instrumental track|Live Session"
    );

    // Filter ABSENT, phrase HAS, boolean HAS, field aliases, info size fields
    assert!(CompiledFilter::parse("artist HAS \"Hidden Orchestra\"").matches(&tr, false));
    assert!(CompiledFilter::parse("artist HAS Orchestra AND artist HAS Hidden").matches(&tr, false));
    assert!(!CompiledFilter::parse("artist HAS \"Orchestra MissingWord\"").matches(&tr, false));
    assert!(CompiledFilter::parse("discnumber EQUAL 2").matches(&tr, false));
    assert!(CompiledFilter::parse("unsyncedlyrics PRESENT").matches(&tr, false));
    assert!(CompiledFilter::parse("grouping HAS session").matches(&tr, false));
    assert!(CompiledFilter::parse("composer ABSENT").matches(&tr, false));
    assert!(CompiledFilter::parse("ABSENT composer").matches(&tr, false));
    assert!(!CompiledFilter::parse("artist ABSENT").matches(&tr, false));
    assert!(CompiledFilter::parse("%_file_size_kb% GREATER 1000").matches(&tr, false));

    // FilterHistoryEntry + legacy migration + preset preservation
    let mut settings = AppSettings::default();
    settings.history.filter_history = vec!["artist IS Queen".to_string()];
    settings.normalize();
    assert_eq!(settings.history.filter_entries.len(), 1);
    assert_eq!(settings.history.filter_entries[0].filter, "artist IS Queen");

    settings.history.filter_entries.push(FilterHistoryEntry {
        name: "FLAC Lossless".to_string(),
        filter: "%_extension% IS flac".to_string(),
        description: "Only FLAC files".to_string(),
    });
    settings.record_filter_history("%_extension% IS flac");
    // Named preset retains its name, description, and manual position
    assert_eq!(settings.history.filter_entries[1].name, "FLAC Lossless");
    assert_eq!(settings.history.filter_entries[1].description, "Only FLAC files");
    settings.record_filter_history("bpm > 120");
    assert_eq!(settings.history.filter_entries[0].filter, "bpm > 120");
    assert_eq!(settings.history.filter_history[0], "bpm > 120");
}


