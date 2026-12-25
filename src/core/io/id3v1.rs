use lofty::id3::v1::Id3v1Tag;
use lofty::tag::Accessor;
use lofty::tag::items::Timestamp;

use super::generic::parse_u32_field;
use crate::core::model::{TagData, Track};

pub const ID3V1_GENRES: &[&str] = &[
    "Blues", "Classic Rock", "Country", "Dance", "Disco", "Funk", "Grunge", "Hip-Hop", "Jazz",
    "Metal", "New Age", "Oldies", "Other", "Pop", "R&B", "Rap", "Reggae", "Rock", "Techno",
    "Industrial", "Alternative", "Ska", "Death Metal", "Pranks", "Soundtrack", "Euro-Techno",
    "Ambient", "Trip-Hop", "Vocal", "Jazz+Funk", "Fusion", "Trance", "Classical", "Instrumental",
    "Acid", "House", "Game", "Sound Clip", "Gospel", "Noise", "AlternRock", "Bass", "Soul",
    "Punk", "Space", "Meditative", "Instrumental Pop", "Instrumental Rock", "Ethnic", "Gothic",
    "Darkwave", "Techno-Industrial", "Electronic", "Pop-Folk", "Eurodance", "Dream",
    "Southern Rock", "Comedy", "Cult", "Gangsta", "Top 40", "Christian Rap", "Pop/Funk", "Jungle",
    "Native American", "Cabaret", "New Wave", "Psychedelic", "Rave", "Showtunes", "Trailer",
    "Lo-Fi", "Tribal", "Acid Punk", "Acid Jazz", "Polka", "Retro", "Musical", "Rock & Roll",
    "Hard Rock", "Folk", "Folk-Rock", "National Folk", "Swing", "Fast Fusion", "Bebop", "Latin",
    "Revival", "Celtic", "Bluegrass", "Avantgarde", "Gothic Rock", "Progressive Rock",
    "Psychedelic Rock", "Symphonic Rock", "Slow Rock", "Big Band", "Chorus", "Easy Listening",
    "Acoustic", "Humour", "Speech", "Chanson", "Opera", "Chamber Music", "Sonata", "Symphony",
    "Booty Bass", "Primus", "Porn Groove", "Satire", "Slow Jam", "Club", "Tango", "Samba",
    "Folklore", "Ballad", "Power Ballad", "Rhythmic Soul", "Freestyle", "Duet", "Punk Rock",
    "Drum Solo", "A capella", "Euro-House", "Dance Hall", "Goa", "Drum & Bass", "Club-House",
    "Hardcore", "Terror", "Indie", "BritPop", "Negerpunk", "Polsk Punk", "Beat",
    "Christian Gangsta Rap", "Heavy Metal", "Black Metal", "Crossover", "Contemporary Christian",
    "Christian Rock", "Merengue", "Salsa", "Thrash Metal", "Anime", "JPop", "Synthpop",
    "Abstract", "Art Rock", "Baroque", "Bhangra", "Big Beat", "Breakbeat", "Chillout", "Downtempo",
    "Dub", "EBM", "Eclectic", "Electro", "Electroclash", "Emo", "Experimental", "Garage", "Global",
    "IDM", "Illbient", "Industro-Goth", "Jam Band", "Krautrock", "Leftfield", "Lounge",
    "Math Rock", "New Romantic", "Nu-Breakz", "Post-Punk", "Post-Rock", "Psytrance", "Shoegaze",
    "Space Rock", "Trop Rock", "World Music", "Neoclassical", "Audiobook", "Audio Theatre",
    "Neue Deutsche Welle", "Podcast", "Indie Rock", "G-Funk", "Dubstep", "Garage Rock", "Psybient",
];

pub fn id3v1_truncation_warnings(track: &Track) -> Vec<String> {
    let mut warnings = Vec::new();
    let t = &track.current_tags;
    let first_len = |s: &str| s.split(r"\\").next().unwrap_or("").trim().chars().count();
    if first_len(&t.title) > 30 {
        warnings.push("Title (>30)".to_string());
    }
    if first_len(&t.artist) > 30 {
        warnings.push("Artist (>30)".to_string());
    }
    if first_len(&t.album) > 30 {
        warnings.push("Album (>30)".to_string());
    }
    let max_comment = if t.track.trim().is_empty() { 30 } else { 28 };
    if first_len(&t.comment) > max_comment {
        warnings.push(format!("Comment (>{max_comment})"));
    }
    warnings
}

pub(super) fn populate_id3v1(id3v1: &mut Id3v1Tag, track: &Track) {
    let tags = &track.current_tags;
    let first_part = |s: &str| -> String { s.split(r"\\").next().unwrap_or("").trim().to_string() };

    let title = first_part(&tags.title);
    if title.is_empty() {
        id3v1.remove_title();
    } else {
        id3v1.set_title(title);
    }
    let artist = first_part(&tags.artist);
    if artist.is_empty() {
        id3v1.remove_artist();
    } else {
        id3v1.set_artist(artist);
    }
    let album = first_part(&tags.album);
    if album.is_empty() {
        id3v1.remove_album();
    } else {
        id3v1.set_album(album);
    }
    let comment = first_part(&tags.comment);
    if comment.is_empty() {
        id3v1.remove_comment();
    } else {
        id3v1.set_comment(comment);
    }
    let genre = first_part(&tags.genre);
    if genre.is_empty() {
        id3v1.remove_genre();
    } else {
        id3v1.set_genre(genre);
    }
    let year_num = tags
        .year
        .trim()
        .chars()
        .take(4)
        .collect::<String>()
        .parse::<u16>()
        .ok();
    if let Some(y) = year_num {
        id3v1.set_date(Timestamp {
            year: y,
            ..Default::default()
        });
    } else {
        if !tags.year.trim().is_empty() {
            tracing::debug!(year = %tags.year, "Non-numeric year omitted from ID3v1");
        }
        id3v1.remove_date();
    }
    match parse_u32_field(&tags.track) {
        Ok(Some(tr)) => id3v1.set_track(tr),
        Ok(None) => id3v1.remove_track(),
        Err(e) => {
            tracing::warn!(track = %tags.track, error = %e, "Invalid track number for ID3v1; removing ID3v1 track");
            id3v1.remove_track();
        }
    }
}

pub(crate) fn read_id3v1_slice(slice: &[u8], tags: &mut TagData) {
    if slice.len() != 128 || &slice[0..3] != b"TAG" {
        return;
    }
    let clean = |b: &[u8]| -> String {
        let end = b.iter().position(|&x| x == 0).unwrap_or(b.len());
        let (cow, _, _) = encoding_rs::WINDOWS_1252.decode(&b[..end]);
        cow.trim().to_string()
    };
    tags.title = clean(&slice[3..33]);
    tags.artist = clean(&slice[33..63]);
    tags.album = clean(&slice[63..93]);
    tags.year = clean(&slice[93..97]);
    if slice[125] == 0 && slice[126] != 0 {
        tags.comment = clean(&slice[97..125]);
        tags.track = slice[126].to_string();
    } else {
        tags.comment = clean(&slice[97..127]);
    }
    if let Some(&g) = ID3V1_GENRES.get(slice[127] as usize) {
        tags.genre = g.to_string();
    }
}

pub(crate) fn build_id3v1_slice(tags: &TagData) -> [u8; 128] {
    let mut out = [0u8; 128];
    out[0..3].copy_from_slice(b"TAG");
    let put = |dst: &mut [u8], s: &str| {
        let first = s.split(r"\\").next().unwrap_or("").trim();
        let (bytes, _, _) = encoding_rs::WINDOWS_1252.encode(first);
        let n = bytes.len().min(dst.len());
        dst[..n].copy_from_slice(&bytes[..n]);
    };
    put(&mut out[3..33], &tags.title);
    put(&mut out[33..63], &tags.artist);
    put(&mut out[63..93], &tags.album);
    put(
        &mut out[93..97],
        &tags.year.chars().take(4).collect::<String>(),
    );
    if let Ok(tr) = tags.track.trim().parse::<u8>()
        && tr > 0
    {
        put(&mut out[97..125], &tags.comment);
        out[125] = 0;
        out[126] = tr;
    } else {
        put(&mut out[97..127], &tags.comment);
    }
    let genre_idx = ID3V1_GENRES
        .iter()
        .position(|g| g.eq_ignore_ascii_case(tags.genre.trim()))
        .unwrap_or(255) as u8;
    out[127] = genre_idx;
    out
}

