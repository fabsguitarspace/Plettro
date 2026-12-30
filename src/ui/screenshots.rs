//! Draws the interface in memory, without a window or an audio stream:
//! `cargo test screenshots -- --ignored` updates the images in docs.
use super::*;
use rune::render::cpu_boot::{attach_text, CpuPainter, Scene, Target};
use rune::{Env, RendererKind, Runtime};

fn demo() -> App {
    let mut s = App {
        prefs: crate::Preferences {
            bpm: 80.,
            guide: true,
            gain: false,
            ..Default::default()
        },
        ..Default::default()
    };
    // A real handle is needed, but no device name ends up in the pictures.
    s.devices = crate::audio::devices(false);
    s.devices.truncate(1);
    if let Some(d) = s.devices.first_mut() {
        d.0 = "USB Audio".into();
        d.1 .1 = 2;
    }
    s.device = 0;
    s.check_channel();
    s.reset();
    s
}
fn played(s: &mut App) {
    for i in 0..128 {
        if i == 86 {
            continue;
        }
        let late = [4., 9., 7., 11., 3., 8., 2., 6.][i % 8]
            + if i % 23 == 9 {
                28.
            } else if i % 16 == 0 {
                -31.
            } else {
                0.
            };
        s.last = s.engine.hit(i as f64 * s.engine.step + late);
    }
    s.beat = 64.;
    s.done = true;
    s.status = M::Results;
}
fn picture(s: App, size: (f32, f32), path: &str) {
    let scale = 1.5;
    let mut rt = Runtime::new(s, view, size, Env::new(true, scale));
    rt.set_renderer_kind(RendererKind::Cpu);
    attach_text(&mut rt.text.atlas);
    rt.frame(0.);
    rt.settle_all();
    rt.frame(0.);
    let (w, h) = ((size.0 * scale) as u32, (size.1 * scale) as u32);
    let mut painter = CpuPainter::new(1);
    painter.fill_masks(&mut rt.text.atlas);
    let mut bgra = vec![0u8; (w * h * 4) as usize];
    let scene = Scene::new(
        &rt.instances,
        &rt.text.atlas,
        &rt.images,
        (w, h),
        [0., 0., 0., 1.],
    )
    .lcd(false);
    painter
        .paint(&scene, &mut Target::new(&mut bgra, w, h))
        .expect("paint");
    for px in bgra.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    rune::render::write_png(std::path::Path::new(path), w, h, &bgra).expect("write");
}

#[test]
#[ignore = "writes images"]
fn screenshots() {
    let dir = std::env::var("PLETTRO_SHOTS").unwrap_or_else(|_| "docs".into());
    picture(demo(), (902., 900.), &format!("{dir}/ingresso.png"));
    let mut s = demo();
    played(&mut s);
    picture(s, (902., 900.), &format!("{dir}/risultati.png"));
}
