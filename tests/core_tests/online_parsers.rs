use super::common::*;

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
fn parse_discogs_search_json_extracts_artist_title_and_metadata() {
    let json = r#"{
        "results": [
            {
                "id": 12345,
                "title": "Daft Punk - Discovery",
                "year": "2001",
                "country": "France",
                "catno": "7243 849606 1 2",
                "label": ["Virgin"]
            },
            {
                "id": 67890,
                "title": "Various Artists Compilation"
            }
        ]
    }"#;
    let res = krate::core::discogs::parse_discogs_search_json(json).expect("parse search");
    assert_eq!(res.len(), 2);
    assert_eq!(res[0].id, "12345");
    assert_eq!(res[0].artist, "Daft Punk");
    assert_eq!(res[0].title, "Discovery");
    assert_eq!(res[0].date, "2001");
    assert_eq!(res[0].country, "France");
    assert_eq!(res[0].label, "Virgin");
    assert_eq!(res[0].catalog_no, "7243 849606 1 2");
    assert_eq!(res[0].score, 100);
    assert_eq!(res[1].artist, "");
    assert_eq!(res[1].title, "Various Artists Compilation");
    assert_eq!(res[1].score, 97);
}

#[test]
fn extended_src_script_commands_and_title_auto_align_work() {
    use krate::core::online_match::auto_align_by_title;
    use krate::core::online_types::MbTrackEntry;
    use krate::core::src_script::execute_src_script_with_debug;
    use std::collections::HashMap;

    let dir = tempfile::tempdir().expect("tempdir");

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
    let res: HashMap<String, String> =
        execute_src_script_with_debug(script, json_input, Some(&dbg_dir));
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
}

