//! Arcticons (CC BY-SA 4.0) and Phosphor Icons 2.1.1, rendered from the official SVGs at 3x.
//! MIT license included in the repository and embedded in the binary.
use super::{el, El};
use std::sync::OnceLock;
#[used]
static LICENSE: &[u8; include_bytes!("../assets/phosphor/LICENSE").len()] =
    include_bytes!("../assets/phosphor/LICENSE");

#[used]
static ARC_CREDITS: &[u8; include_bytes!("../assets/arcticons/NOTICE.txt").len()] =
    include_bytes!("../assets/arcticons/NOTICE.txt");
#[derive(Clone, Copy)]
pub enum Icon {
    Play,
    Stop,
    Strings,
    Pick,
    Fork,
    Gauge,
    Pulse,
    Info,
    Translate,
    Infinity,
    Metronome,
    ArrowsClockwise,
    Waveform,
    Crosshair,
    ClipboardText,
    Check,
    DownloadSimple,
    FloppyDisk,
    SpeakerHigh,
    SpeakerSlash,
    CaretDown,
    CaretRight,
}
impl Icon {
    pub fn view(self, dark: bool) -> El {
        macro_rules! image {
            ($name:literal) => {
                image!("phosphor", $name)
            };
            ($set:literal,$name:literal) => {{
                static CACHE: [OnceLock<rune::Pixels>; 2] = [OnceLock::new(), OnceLock::new()];
                CACHE[dark as usize].get_or_init(|| {
                    let (w, h, mut data) = rune::image::png_rgba_bytes(include_bytes!(concat!(
                        "../assets/",
                        $set,
                        "/",
                        $name,
                        ".png"
                    )))
                    .expect("embedded icon PNG");
                    for px in data.chunks_exact_mut(4) {
                        px[..3].fill(if dark { 16 } else { 246 });
                    }
                    rune::Pixels::from_rgba(w, h, data)
                })
            }};
        }
        let pixels = match self {
            Self::Play => image!("play"),
            Self::Stop => image!("stop"),
            Self::Strings => image!("arcticons", "guitar"),
            Self::Fork => image!("arcticons", "tuner_pitched"),
            Self::Pick => image!("arcticons", "guitartuna"),
            Self::Gauge => image!("arcticons", "pro_guitar_tuner"),
            Self::Pulse => image!("pulse"),
            Self::Info => image!("info"),
            Self::Translate => image!("translate"),
            Self::Infinity => image!("infinity"),
            Self::Metronome => image!("arcticons", "metronome_alt"),
            Self::ArrowsClockwise => image!("arrows-clockwise"),
            Self::Waveform => image!("waveform"),
            Self::Crosshair => image!("crosshair"),
            Self::ClipboardText => image!("clipboard-text"),
            Self::Check => image!("check"),
            Self::DownloadSimple => image!("download-simple"),
            Self::FloppyDisk => image!("floppy-disk"),
            Self::SpeakerHigh => image!("speaker-high"),
            Self::SpeakerSlash => image!("speaker-slash"),
            Self::CaretDown => image!("caret-down"),
            Self::CaretRight => image!("caret-right"),
        };
        let size = match self {
            Self::Gauge => 34.,
            Self::Pick => 24.,
            Self::Strings | Self::Fork | Self::Metronome => 21.,
            _ => 16.,
        };
        el().size(size, size).pixels(pixels)
    }
}
