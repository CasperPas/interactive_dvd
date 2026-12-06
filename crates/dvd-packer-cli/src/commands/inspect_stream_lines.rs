//! Stream attribute lines (video, audio, subpicture) for the `inspect` tree.

use std::io::{self, Write};

use dvd_parser::model::{
    AudioAttributes, MenuStreamAttributes, SubpictureAttributes, TitleStreamAttributes,
    VideoAttributes,
};

pub fn write_menu_streams(
    out: &mut impl Write,
    indent: &str,
    s: &MenuStreamAttributes,
) -> io::Result<()> {
    writeln!(out, "{indent}video: {}", video(&s.video))?;
    write_audio(out, indent, &s.audio)?;
    write_subpictures(out, indent, s.subpicture.as_slice())
}

pub fn write_title_streams(
    out: &mut impl Write,
    indent: &str,
    s: &TitleStreamAttributes,
) -> io::Result<()> {
    writeln!(out, "{indent}video: {}", video(&s.video))?;
    write_audio(out, indent, &s.audio)?;
    write_subpictures(out, indent, &s.subpicture)
}

fn write_audio(out: &mut impl Write, indent: &str, audio: &[AudioAttributes]) -> io::Result<()> {
    for (i, a) in audio.iter().enumerate() {
        writeln!(
            out,
            "{indent}audio {i}: {:?} {} ch, {} Hz, language {}",
            a.coding,
            a.channels,
            a.sample_rate_hz.unwrap_or(0),
            a.language.as_deref().unwrap_or("-")
        )?;
    }
    Ok(())
}

fn write_subpictures(
    out: &mut impl Write,
    indent: &str,
    subs: &[SubpictureAttributes],
) -> io::Result<()> {
    for (i, s) in subs.iter().enumerate() {
        writeln!(
            out,
            "{indent}subpicture {i}: language {}",
            s.language.as_deref().unwrap_or("-")
        )?;
    }
    Ok(())
}

fn video(v: &VideoAttributes) -> String {
    format!(
        "{:?} {:?} {}x{} {:?}",
        v.coding, v.standard, v.width, v.height, v.aspect_ratio
    )
}
