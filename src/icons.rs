//! Arcticons (CC BY-SA 4.0), rendered from the official SVGs at 96 px with a 2.2 stroke.
//! Attribution included in the repository and embedded in the binary.
use super::{el, El};
use std::sync::OnceLock;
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
            ($name:literal) => {{
                static CACHE: [OnceLock<rune::Pixels>; 2] = [OnceLock::new(), OnceLock::new()];
                CACHE[dark as usize].get_or_init(|| {
                    let (w, h, mut data) = rune::image::png_rgba_bytes(include_bytes!(concat!(
                        "../assets/arcticons/",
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
            Self::Play => image!("mediaplayer_alt"),
            Self::Stop => image!("square2"),
            Self::Strings => image!("guitar"),
            Self::Fork => image!("tuner_pitched"),
            Self::Pick => image!("guitartuna"),
            Self::Gauge => image!("pro_guitar_tuner"),
            Self::Pulse => image!("pulse"),
            Self::Info => image!("deviceinfo"),
            Self::Translate => image!("translate_you"),
            Self::Infinity => image!("loop_infinity"),
            Self::Metronome => image!("metronome_alt"),
            Self::ArrowsClockwise => image!("update_me"),
            Self::Waveform => image!("audio_spectrum_analyzer"),
            Self::Crosshair => image!("target"),
            Self::ClipboardText => image!("clipboard"),
            Self::Check => image!("todo"),
            Self::DownloadSimple => image!("downloads"),
            Self::FloppyDisk => image!("saveto"),
            Self::SpeakerHigh => image!("volume"),
            Self::SpeakerSlash => image!("adsilence"),
            Self::CaretDown => image!("triangle"),
            Self::CaretRight => image!("triangle_right"),
        };
        let size = match self {
            Self::Gauge => 34.,
            Self::Pick => 24.,
            Self::Strings | Self::Fork | Self::Metronome => 21.,
            Self::CaretDown | Self::CaretRight => 12.,
            _ => 18.,
        };
        el().size(size, size).pixels(pixels)
    }
}
