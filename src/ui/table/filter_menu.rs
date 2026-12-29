use eframe::egui;

use crate::core::i18n::Strings;
use crate::ui::scrollbar::krate_scroll_vertical;

const COMMON_FILTER_FIELDS: &[&str] = &[
    "album",
    "albumartist",
    "artist",
    "comment",
    "composer",
    "discnumber",
    "genre",
    "title",
    "track",
    "year",
];

const EXTENDED_FILTER_FIELDS: &[&str] = &[
    "acoustid_fingerprint",
    "acoustid_id",
    "album",
    "albumartist",
    "albumartistsort",
    "albumsort",
    "artist",
    "artistsort",
    "bpm",
    "catalognumber",
    "comment",
    "compilation",
    "composer",
    "composersort",
    "conductor",
    "contentgroup",
    "copyright",
    "director",
    "discnumber",
    "encodedby",
    "encodersettings",
    "encodingtime",
    "fileowner",
    "filetype",
    "genre",
    "grouping",
    "initialkey",
    "involvedpeople",
    "isrc",
    "itunesadvisory",
    "itunesalbumid",
    "itunesartistid",
    "itunescatalogid",
    "itunescomposerid",
    "itunescountryid",
    "itunesgenreid",
    "itunesmediatype",
    "language",
    "length",
    "lyricist",
    "mediatype",
    "mixartist",
    "mood",
    "movement",
    "movementname",
    "movementtotal",
    "musicbrainz_albumartistid",
    "musicbrainz_albumid",
    "musicbrainz_albumreleasecountry",
    "musicbrainz_albumstatus",
    "musicbrainz_albumtype",
    "musicbrainz_artistid",
    "musicbrainz_discid",
    "musicbrainz_originalalbumid",
    "musicbrainz_originalartistid",
    "musicbrainz_releasegroupid",
    "musicbrainz_releasetrackid",
    "musicbrainz_trackid",
    "musicbrainz_trmid",
    "musicbrainz_workid",
    "netradioowner",
    "netradiostation",
    "origalbum",
    "origartist",
    "origfilename",
    "origlyricist",
    "origyear",
    "podcast",
    "podcastcategory",
    "podcastdesc",
    "podcastid",
    "podcastkeywords",
    "podcasturl",
    "popularimeter",
    "publisher",
    "rating",
    "rating mm",
    "rating winamp",
    "rating wmp",
    "releasetime",
    "setsubtitle",
    "showmovement",
    "subtitle",
    "taggingtime",
    "title",
    "titlesort",
    "track",
    "tvepisode",
    "tvepisodeid",
    "tvnetwork",
    "tvseason",
    "tvshow",
    "tvshowsort",
    "unsyncedlyrics",
    "work",
    "www",
    "wwwartist",
    "wwwaudiofile",
    "wwwaudiosource",
    "wwwcommercialinfo",
    "wwwcopyright",
    "wwwpayment",
    "wwwpublisher",
    "wwwradiopage",
    "year",
];

const INFO_FILTER_FIELDS: &[&str] = &[
    "bitrate",
    "bitspersample",
    "channels",
    "codec",
    "counter",
    "cover_description",
    "cover_height",
    "cover_mimetype",
    "cover_size",
    "cover_type",
    "cover_width",
    "covers",
    "date",
    "datetime",
    "directory",
    "extension",
    "file_create_date",
    "file_create_datetime",
    "file_create_datetime_raw",
    "file_mod_date",
    "file_mod_datetime",
    "file_mod_datetime_raw",
    "file_size",
    "file_size_bytes",
    "file_size_kb",
    "file_size_mb",
    "filename",
    "filename_ext",
    "folderpath",
    "id3v2_character_encoding",
    "id3v2_unknown_frames",
    "length",
    "length_seconds",
    "md5",
    "md5audio",
    "mode",
    "parent_directory",
    "path",
    "samplerate",
    "subsong",
    "subsong_count",
    "tag",
    "tag_read",
    "tag_size",
    "tag_size_appended",
    "tag_size_padding",
    "tag_size_prepended",
    "tool",
    "total",
    "total_files",
    "vbr",
    "video_height",
    "video_width",
    "video_bitrate",
];

const FILTER_FUNCTIONS: &[(&str, &str, usize)] = &[
    ("add(x,y)", "$add(,)", 2),
    ("and(x,y)", "$and(,)", 2),
    ("ansi(x)", "$ansi()", 1),
    ("caps(string,...)", "$caps()", 1),
    ("caps2(string,...)", "$caps2()", 1),
    ("caps3(string,...)", "$caps3()", 1),
    ("char(x)", "$char()", 1),
    ("dedup(x,y,c)", "$dedup(,,)", 3),
    ("distance(x,y)", "$distance(,)", 2),
    ("div(x,y)", "$div(,)", 2),
    ("eql(x,y)", "$eql(,)", 2),
    ("fmtDate(fmt,x)", "$fmtDate(,)", 2),
    ("fmtDuration(x,y,h,ms)", "$fmtDuration(,,,)", 4),
    ("fmtNum(x)", "$fmtNum()", 1),
    ("geql(x,y)", "$geql(,)", 2),
    ("getEnv(x)", "$getEnv()", 1),
    ("grtr(x,y)", "$grtr(,)", 2),
    ("if(x,y,z)", "$if(,,)", 3),
    ("if2(x,y)", "$if2(,)", 2),
    ("ifgreater(a,b,x,y)", "$ifgreater(,,,)", 4),
    ("iflonger(a,b,x,y)", "$iflonger(,,,)", 4),
    ("isdigit(x)", "$isdigit()", 1),
    ("left(x,n)", "$left(,)", 2),
    ("len(x)", "$len()", 1),
    ("leql(x,y)", "$leql(,)", 2),
    ("less(x,y)", "$less(,)", 2),
    ("lower(string)", "$lower()", 1),
    ("mid(x,i,n)", "$mid(,,)", 3),
    ("mod(x,y)", "$mod(,)", 2),
    ("mul(x,y)", "$mul(,)", 2),
    ("neql(x,y)", "$neql(,)", 2),
    ("not(x)", "$not()", 1),
    ("num(x,y)", "$num(,)", 2),
    ("odd(x)", "$odd()", 1),
    ("or(x,y)", "$or(,)", 2),
    ("ord(x)", "$ord()", 1),
    ("rand()", "$rand()", 0),
    ("repeat(x,n)", "$repeat(,)", 2),
    ("regexp(what,expr,repl)", "$regexp(,,)", 3),
    ("replace(string,from,to)", "$replace(,,)", 3),
    ("reverse(what)", "$reverse()", 1),
    ("right(x,n)", "$right(,)", 2),
    ("sort(x,y)", "$sort(,)", 2),
    ("strchr(x,y)", "$strchr(,)", 2),
    ("strrchr(x,y)", "$strrchr(,)", 2),
    ("strrstr(x,y)", "$strrstr(,)", 2),
    ("strstr(x,y)", "$strstr(,)", 2),
    ("sub(x,y)", "$sub(,)", 2),
    ("trim(x)", "$trim()", 1),
    ("upper(string)", "$upper()", 1),
    ("uuid()", "$uuid()", 0),
    ("validate(filename,to)", "$validate(,)", 2),
];

pub enum FilterMenuAction {
    Insert { text: String, cursor_back: usize },
    OpenManageHistory,
    ToggleAutoApply,
}

/// Inserts `snippet` into `buf` at the `TextEdit`'s stored cursor position (or at the end),
/// placing the caret `cursor_back` characters before the end of the inserted snippet.
pub fn insert_snippet_into_text_edit(
    ctx: &egui::Context,
    text_edit_id: egui::Id,
    buf: &mut String,
    snippet: &str,
    cursor_back: usize,
) {
    let char_len = buf.chars().count();
    let (start_char, end_char): (usize, usize) = egui::TextEdit::load_state(ctx, text_edit_id)
        .and_then(|st| st.cursor.char_range())
        .map(|range| {
            let [a, b] = range.sorted_cursors();
            let ai: usize = a.index.into();
            let bi: usize = b.index.into();
            (ai.min(char_len), bi.min(char_len))
        })
        .unwrap_or((char_len, char_len));

    let byte_start = buf
        .char_indices()
        .nth(start_char)
        .map(|(i, _)| i)
        .unwrap_or(buf.len());
    let byte_end = buf
        .char_indices()
        .nth(end_char)
        .map(|(i, _)| i)
        .unwrap_or(buf.len());

    buf.replace_range(byte_start..byte_end, snippet);

    let snippet_chars = snippet.chars().count();
    let new_cursor = start_char + snippet_chars.saturating_sub(cursor_back);
    let mut state = egui::TextEdit::load_state(ctx, text_edit_id).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::one(
            egui::text::CCursor::new(new_cursor),
        )));
    state.store(ctx, text_edit_id);
    ctx.memory_mut(|mem| mem.request_focus(text_edit_id));
}

pub fn render_filter_helper_menu_button(
    ui: &mut egui::Ui,
    s: &Strings,
    id_salt: &str,
    include_history_and_auto: bool,
    auto_apply: bool,
) -> Option<FilterMenuAction> {
    let mut action: Option<FilterMenuAction> = None;
    let resp = ui
        .menu_button("▸", |ui| {
            ui.set_min_width(185.0);

            for &field in COMMON_FILTER_FIELDS {
                if ui.button(field).clicked() {
                    action = Some(FilterMenuAction::Insert {
                        text: format!("%{field}%"),
                        cursor_back: 0,
                    });
                    ui.close();
                }
            }

            ui.separator();

            ui.menu_button(s.filter_extended_fields, |ui| {
                ui.set_min_width(210.0);
                krate_scroll_vertical(ui, (id_salt, "ext_fields_scroll"), Some(440.0), |ui| {
                    for &field in EXTENDED_FILTER_FIELDS {
                        if ui.button(field).clicked() {
                            action = Some(FilterMenuAction::Insert {
                                text: format!("%{field}%"),
                                cursor_back: 0,
                            });
                            ui.close();
                        }
                    }
                });
            });

            ui.menu_button(s.filter_info_fields, |ui| {
                ui.set_min_width(200.0);
                krate_scroll_vertical(ui, (id_salt, "info_fields_scroll"), Some(440.0), |ui| {
                    for &field in INFO_FILTER_FIELDS {
                        if ui.button(field).clicked() {
                            action = Some(FilterMenuAction::Insert {
                                text: format!("%_{field}%"),
                                cursor_back: 0,
                            });
                            ui.close();
                        }
                    }
                });
            });

            ui.menu_button(s.filter_functions, |ui| {
                ui.set_min_width(200.0);
                krate_scroll_vertical(ui, (id_salt, "functions_scroll"), Some(440.0), |ui| {
                    for &(label, snippet, cursor_back) in FILTER_FUNCTIONS {
                        if ui.button(label).clicked() {
                            action = Some(FilterMenuAction::Insert {
                                text: snippet.to_string(),
                                cursor_back,
                            });
                            ui.close();
                        }
                    }
                });
            });

            if include_history_and_auto {
                ui.separator();
                if ui.button(s.filter_manage_history).clicked() {
                    action = Some(FilterMenuAction::OpenManageHistory);
                    ui.close();
                }
                let mut auto_checked = auto_apply;
                if ui.checkbox(&mut auto_checked, s.filter_auto_apply).changed() {
                    action = Some(FilterMenuAction::ToggleAutoApply);
                    ui.close();
                }
            }
        })
        .response;
    resp.on_hover_text(s.filter_builder_tip);
    action
}

