//! `pack --list-encoder-options`: the advanced options of one encoder (or of
//! every encoder), with the values each takes. Reads the built-in table only,
//! so it runs without ffmpeg.

use dvd_transcode::VideoCodec;
use dvd_transcode::encoder_option_spec::OptionKind;
use dvd_transcode::encoder_option_table::options_of;

/// Prints the options of `selected` (an encoder name, or `all`).
pub fn print_encoder_options(selected: &str) -> anyhow::Result<()> {
    let codecs: Vec<VideoCodec> = if selected == "all" {
        VideoCodec::ALL.to_vec()
    } else {
        vec![selected.parse::<VideoCodec>().map_err(anyhow::Error::msg)?]
    };
    for codec in codecs {
        let options = options_of(codec);
        if options.is_empty() {
            println!("{}: no advanced options", codec.name());
            continue;
        }
        println!("{} ({})", codec.name(), codec.spec().label);
        for option in options {
            let values = match option.kind {
                OptionKind::Int { min, max } => format!("whole number {min} to {max}"),
                OptionKind::Choice(items) => items
                    .iter()
                    .map(|(value, label)| format!("{value} ({label})"))
                    .collect::<Vec<_>>()
                    .join(", "),
            };
            println!("  {:<22} {}", option.id, option.label);
            println!("  {:<22} {values}", "");
            println!("  {:<22} {}", "", option.help);
        }
        println!();
    }
    println!(
        "Extra ffmpeg options: --encoder-option ffmpeg:NAME=VALUE. NAME must be listed by\n\
         `ffmpeg -h encoder=<encoder>` (or be bf, refs or threads). Names that move keyframes,\n\
         read or write files, or repeat a setting InterDVD makes are refused."
    );
    Ok(())
}
