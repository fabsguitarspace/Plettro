#[cfg(target_os = "linux")]
mod jack;
pub mod practice;
use super::{App, Relaxed, PATTERNS};
#[path = "icons.rs"]
mod icons;
#[cfg(test)]
mod screenshots;
use crate::i18n::{Language, Message as M};
use crate::updates::{self, State as Update};
use icons::Icon;
use rune::{col, el, row, text, Color, Cx, Drag, El, ScrollSpec, TextStyle};
const fn rgb(r: f32, g: f32, b: f32) -> Color {
    Color { r, g, b, a: 1. }
}
const BG: Color = rgb(0.005, 0.007, 0.009);
const PANEL: Color = rgb(0.013, 0.017, 0.021);
const CTRL: Color = rgb(0.033, 0.042, 0.052);
const LINE: Color = rgb(0.063, 0.078, 0.09);
const WHITE: Color = rgb(0.92, 0.95, 0.96);
const GRAY: Color = rgb(0.42, 0.48, 0.53);
const LIME: Color = rgb(0.58, 0.94, 0.16);
const EARLY: Color = rgb(0.17, 0.55, 1.);
const LATE: Color = rgb(1., 0.33, 0.15);
fn label(s: impl ToString, size: f32, c: Color) -> El {
    text(s.to_string())
        .font(TextStyle::new(size, if size > 18. { 650. } else { 500. }))
        .color(c)
}
fn line() -> El {
    row().center_y().gap(8.)
}
fn space() -> El {
    el().grow(1.)
}
fn button(
    key: &str,
    title: &str,
    selected: bool,
    enabled: bool,
    f: impl Fn(&mut App) + 'static,
) -> El {
    let icon = match key {
        "diagnostics" => Icon::Pulse,
        "credits" => Icon::Info,
        "language" => Icon::Translate,
        "tuner" => Icon::Fork,
        "source" => Icon::Strings,
        "refresh" | "check-updates" => Icon::ArrowsClockwise,
        "calibrate" => Icon::Crosshair,
        "cal-start" => Icon::Waveform,
        "cal-save" => Icon::FloppyDisk,
        "download-update" => Icon::DownloadSimple,
        "preview" => {
            if selected {
                Icon::Stop
            } else {
                Icon::Waveform
            }
        }
        _ => return action(key, title, None, selected, enabled, f),
    };
    action(key, title, Some(icon), selected, enabled, f)
}
fn action(
    key: &str,
    title: &str,
    icon: Option<Icon>,
    selected: bool,
    enabled: bool,
    f: impl Fn(&mut App) + 'static,
) -> El {
    let caption = label(title, 13., if selected { BG } else { WHITE });
    let content = if let Some(icon) = icon {
        line().gap(6.).child(icon.view(selected)).child(caption)
    } else {
        caption
    };
    let b = el()
        .key(key.to_string())
        .role("button")
        .label(title.to_owned())
        .focusable(enabled)
        .center()
        .h(31.)
        .px(if icon.is_some() { 8. } else { 11. })
        .radius(8.)
        .fill(if selected { LIME } else { CTRL })
        .child(content);
    if enabled {
        b.on_press(move |s: &mut App| s.change(&f))
    } else {
        b.opacity(0.55)
    }
}
fn stepper(key: &str, value: String, enabled: bool, delta: fn(&mut App, i32)) -> El {
    line()
        .gap(4.)
        .child(button(
            &format!("{key}-minus"),
            "−",
            false,
            enabled,
            move |s| delta(s, -1),
        ))
        .child(el().w(73.).h(30.).center().child(label(value, 14., WHITE)))
        .child(button(
            &format!("{key}-plus"),
            "+",
            false,
            enabled,
            move |s| delta(s, 1),
        ))
}
/// `min..=max` in whole units: arrows move by one, Page Up/Down by ten, Home/End to the ends.
struct Scale {
    min: f64,
    max: f64,
    unit: &'static str,
    get: fn(&App) -> f64,
    set: fn(&mut App, f64),
}
fn slider(key: &str, name: &str, w: f32, s: &App, enabled: bool, scale: Scale) -> El {
    let Scale {
        min,
        max,
        unit,
        get,
        set,
    } = scale;
    let value = get(s).clamp(min, max);
    let x = ((value - min) / (max - min)) as f32 * (w - 12.);
    let track = el()
        .key(key.to_owned())
        .role("slider")
        .label(name.to_owned())
        .range_value(value, min, max)
        .range_step(1.)
        .a11y_value(format!("{value}{unit}"))
        .size(w, 22.)
        .radius(6.)
        .child(el().size(w, 5.).absolute(0., 9.).radius(3.).fill(LINE))
        .child(el().size(x + 6., 5.).absolute(0., 9.).radius(3.).fill(LIME))
        .child(el().size(12., 12.).absolute(x, 5.5).radius(6.).fill(WHITE));
    if enabled {
        track
            .focusable(true)
            // macOS otherwise skips sliders unless system keyboard navigation is on.
            .tab_always(true)
            .focus_ring(2., 1., WHITE)
            .on_drag(move |s: &mut App, d: &mut Drag, tx| {
                tx.instant();
                let part = ((d.x - 6.) / (w - 12.)).clamp(0., 1.) as f64;
                s.change(|s| set(s, (min + part * (max - min)).round()))
            })
            .on_step(move |s: &mut App, by, tx| {
                tx.instant();
                s.change(|s| set(s, (get(s) + by as f64).clamp(min, max)))
            })
            .on_step_limit(move |s: &mut App, end, tx| {
                tx.instant();
                s.change(|s| set(s, if end { max } else { min }))
            })
            .on_set_value(move |s: &mut App, v, tx| {
                tx.instant();
                s.change(|s| set(s, v.round().clamp(min, max)))
            })
    } else {
        track.disabled(true).opacity(0.45)
    }
}
fn input_panel(s: &App, w: f32, enabled: bool) -> El {
    let lang = s.prefs.language;
    let tr = |key| lang.text(key);
    let p = &s.prefs;
    let name = s
        .devices
        .get(s.device)
        .map(|d| d.0.as_str())
        .unwrap_or(tr(M::Absent));
    // Input and output share one row when the window has room for both.
    let wide = w >= 840. && !p.use_asio();
    let short = |name: &str, max: usize| {
        let more = if name.chars().count() > max {
            "…"
        } else {
            ""
        };
        format!("{}{more}  ▾", name.chars().take(max).collect::<String>())
    };
    let title = short(name, if wide { 20 } else { 27 });
    let mut panel = col()
        .w_full()
        .gap(8.)
        .padding(12.)
        .radius(16.)
        .fill(PANEL)
        .child(
            line()
                .child(label(tr(M::Input), 13., GRAY))
                .child(button(
                    "source",
                    &title,
                    false,
                    enabled && !s.devices.is_empty(),
                    |s| {
                        s.output_menu = false;
                        s.menu = !s.menu
                    },
                ))
                .child(button("refresh", tr(M::Refresh), false, enabled, |s| {
                    s.refresh()
                }))
                .child(label(tr(M::Channel), 13., GRAY))
                .child(stepper(
                    "channel",
                    format!("{} / {}", p.channel, s.channels),
                    enabled && s.channels > 0,
                    |s, d| {
                        s.prefs.channel =
                            (s.prefs.channel as i32 + d).clamp(1, s.channels as i32) as usize
                    },
                ))
                .child(space())
                .child(if wide {
                    output_row(s, enabled, 22)
                } else {
                    el()
                }),
        );
    #[cfg(all(windows, feature = "asio"))]
    {
        let mut drivers = line().child(label("Driver", 13., GRAY));
        for (asio, title) in [(false, "WASAPI"), (true, "ASIO")] {
            drivers = drivers.child(button(
                title,
                title,
                p.use_asio() == asio,
                enabled,
                move |s| {
                    if s.prefs.use_asio() != asio {
                        s.prefs.set_asio(asio);
                        s.devices.clear();
                        s.device = usize::MAX;
                        s.channels = 0;
                        s.meter = Default::default();
                        s.refresh();
                    }
                },
            ));
        }
        panel = panel.child(drivers);
    }
    if !p.use_asio() && !wide {
        panel = panel.child(output_row(s, enabled, 50));
    }
    if s.scan.is_some() {
        panel = panel.child(label(tr(M::Scanning), 13., GRAY));
    } else if s.devices.get(s.device).is_none() {
        let message = if p.use_asio() && s.devices.is_empty() {
            M::NoAsio
        } else {
            M::Disconnected
        };
        panel = panel.child(label(tr(message), 13., LATE));
    }
    if (s.preview.is_some() || s.session.is_some()) && s.trace.alternate() != 0 {
        panel = panel.child(label(
            format!("{} {}", tr(M::OtherChannel), s.trace.alternate()),
            14.,
            LIME,
        ));
    }
    panel.child(level_row(s, w, enabled))
}
/// The list of inputs or outputs, over the page: the Audio panel sits at the
/// bottom, so the list opens towards the side with more room.
fn device_menu(s: &App) -> Option<El> {
    use rune::{Align, Side};
    let anchor = if s.menu {
        "source"
    } else if s.output_menu {
        "output"
    } else {
        return None;
    };
    let mut list = col()
        .key("device-menu")
        .role("dialog")
        .label(
            s.prefs
                .language
                .text(if s.menu { M::Input } else { M::Output }),
        )
        .modal(true, |s: &mut App| {
            s.menu = false;
            s.output_menu = false;
        })
        .anchored_fit(anchor, Side::Top, Align::Start, 6.)
        .gap(4.)
        .padding(8.)
        .radius(12.)
        .fill(PANEL)
        .border(1., LINE)
        .scroll(ScrollSpec::default());
    if s.menu {
        for (i, (name, _)) in s.devices.iter().enumerate() {
            list = list.child(button(
                &format!("source-{i}"),
                name,
                i == s.device,
                true,
                move |s| {
                    if i != s.device {
                        s.prefs.channel = 1;
                    }
                    s.prefs.input = Some(s.devices[i].0.clone());
                    s.device = i;
                    s.check_channel();
                    s.menu = false;
                },
            ));
        }
    } else {
        list = list.child(button(
            "output-default",
            s.prefs.language.text(M::SystemDefault),
            s.prefs.output.is_none(),
            true,
            |s| {
                s.prefs.output = None;
                s.output_menu = false;
            },
        ));
        for (i, (id, name)) in s.outputs.iter().enumerate() {
            list = list.child(button(
                &format!("output-{i}"),
                name,
                s.prefs.output.as_ref() == Some(id),
                true,
                move |s| {
                    s.prefs.output = Some(s.outputs[i].0.clone());
                    s.output_menu = false;
                },
            ));
        }
    }
    Some(list)
}
fn output_row(s: &App, enabled: bool, max: usize) -> El {
    let tr = |key| s.prefs.language.text(key);
    let selected = match &s.prefs.output {
        None => tr(M::SystemDefault),
        Some(id) => s
            .outputs
            .iter()
            .find(|(key, _)| key == id)
            .map(|(_, n)| n.as_str())
            .unwrap_or(tr(M::Absent)),
    };
    let more = if selected.chars().count() > max {
        "…"
    } else {
        ""
    };
    line().child(label(tr(M::Output), 13., GRAY)).child(button(
        "output",
        &format!(
            "{}{more}  ▾",
            selected.chars().take(max).collect::<String>()
        ),
        false,
        enabled,
        |s| {
            s.menu = false;
            s.output_menu = !s.output_menu;
        },
    ))
}
fn level_row(s: &App, w: f32, enabled: bool) -> El {
    let lang = s.prefs.language;
    let tr = |key| lang.text(key);
    let test = s.preview.is_some();
    let on = test || s.session.is_some();
    let (level, peak, clip) = s.meter.values();
    let width = w - 32. - 250.;
    let mut meter = el().size(width, 28.);
    for i in 0..60 {
        let d = i as f32 - 60.;
        let c = if !on || level <= d {
            LINE
        } else if d >= -3. {
            LATE
        } else if d >= -12. {
            rgb(1., 0.65, 0.14)
        } else {
            LIME
        };
        meter = meter.child(
            el().size(width / 60. - 2., 10.)
                .radius(2.)
                .fill(c)
                .absolute(i as f32 * width / 60., 1.),
        );
    }
    if on && peak.is_finite() {
        meter = meter.child(
            el().size(2., 13.)
                .fill(WHITE)
                .absolute(width * (1. + peak / 60.).clamp(0., 1.), 0.),
        );
    }
    for d in [-60, -48, -36, -24, -12, -6, 0] {
        meter = meter.child(label(d, 10., GRAY).absolute(
            ((1. + d as f32 / 60.) * width - 8.).clamp(0., width - 9.),
            15.,
        ));
    }
    let volume = if !on {
        "— dBFS".into()
    } else if clip {
        "CLIP".into()
    } else if peak < -60. {
        "< −60 dBFS".into()
    } else {
        lang.decimal(format!("{peak:.1} dBFS"))
    };
    line()
        .child(
            button(
                "preview",
                if test { tr(M::StopTest) } else { tr(M::Test) },
                test,
                enabled,
                |s| {
                    if s.preview.take().is_some() {
                        s.status = if s.done { M::Results } else { M::Ready }
                    } else {
                        s.preview_input()
                    }
                },
            )
            .w(132.),
        )
        .child(meter)
        .child(space())
        .child(label(volume, 13., if on && clip { LATE } else { WHITE }))
}
/// Small button for the line above a control.
fn chip(
    key: &str,
    title: &str,
    icon: Option<Icon>,
    selected: bool,
    enabled: bool,
    f: impl Fn(&mut App) + 'static,
) -> El {
    let mut content = line().gap(4.);
    if let Some(icon) = icon {
        content = content.child(icon.view(selected));
    }
    let b = el()
        .key(key.to_owned())
        .role("button")
        .label(title.to_owned())
        .focusable(enabled)
        .center()
        .h(22.)
        .px(7.)
        .radius(6.)
        .fill(if selected { LIME } else { CTRL })
        .child(content.child(label(title, 12., if selected { BG } else { WHITE })));
    if enabled {
        b.on_press(move |s: &mut App| s.change(&f))
    } else {
        b.opacity(0.55)
    }
}
/// One control of the grid: title, − value +, and below it the whole range,
/// as a slider or as one mark per choice.
struct Cell {
    key: &'static str,
    title: El,
    value: String,
    /// Which of − and + still have somewhere to go.
    steps: [bool; 2],
    delta: fn(&mut App, i32),
    range: El,
}
impl Cell {
    fn view(self, w: f32) -> El {
        let step = |sign: &str, name: &str, on: bool, by: i32| {
            let delta = self.delta;
            let b = el()
                .key(format!("{}-{name}", self.key))
                .role("button")
                .label(sign.to_owned())
                .focusable(on)
                .center()
                .size(34., 34.)
                .radius(8.)
                .child(label(sign, 17., LIME));
            if on {
                b.on_press(move |s: &mut App| s.change(|s| delta(s, by)))
            } else {
                b.opacity(0.35)
            }
        };
        let size = if self.value.chars().count() > 11 {
            12.
        } else {
            14.
        };
        col()
            .w(w)
            .gap(2.)
            .child(line().w_full().h(22.).child(self.title))
            .child(
                row()
                    .center_y()
                    .w(w)
                    .h(34.)
                    .radius(8.)
                    .fill(CTRL)
                    .child(step("−", "minus", self.steps[0], -1))
                    .child(
                        el().grow(1.)
                            .center()
                            .child(label(&self.value, size, WHITE)),
                    )
                    .child(step("+", "plus", self.steps[1], 1)),
            )
            .child(self.range)
    }
}
/// Every choice stays one press away, without a button per name.
fn marks(
    w: f32,
    options: &[(String, &'static str)],
    selected: usize,
    enabled: bool,
    set: fn(&mut App, usize),
) -> El {
    let gap = 4.;
    let each = (w - gap * (options.len() - 1) as f32) / options.len() as f32;
    let mut marks = row().gap(gap).w(w).h(22.);
    for (i, (key, name)) in options.iter().enumerate() {
        let mark = el()
            .key(key.clone())
            .role("button")
            .label(*name)
            .a11y_selected(i == selected)
            .focusable(enabled)
            .size(each, 22.)
            .radius(6.)
            .child(
                el().size(each, 5.)
                    .absolute(0., 9.)
                    .radius(3.)
                    .fill(if i == selected { LIME } else { LINE }),
            );
        marks = marks.child(if enabled {
            mark.on_press(move |s: &mut App| s.change(|s| set(s, i)))
        } else {
            mark.opacity(0.45)
        });
    }
    marks
}
// Both volumes also work during the exercise.
fn volumes(s: &App, cw: f32) -> [Cell; 2] {
    let tr = |key| s.prefs.language.text(key);
    let p = &s.prefs;
    let title = |key| label(tr(key), 12., GRAY);
    let within = |v: f64, min: f64, max: f64, on: bool| [on && v > min, on && v < max];
    let click = Cell {
        key: "click",
        title: title(M::ClickVolume),
        value: format!("{}%", p.click_percent),
        steps: within(p.click_percent as f64, 0., 100., true),
        delta: |s, d| {
            s.prefs.click_percent = (s.prefs.click_percent as i32 + 5 * d).clamp(0, 100) as u32
        },
        range: slider(
            "click-slider",
            tr(M::ClickVolume),
            cw,
            s,
            true,
            Scale {
                min: 0.,
                max: 100.,
                unit: "%",
                get: |s| s.prefs.click_percent as f64,
                set: |s, v| s.prefs.click_percent = v as u32,
            },
        ),
    };
    let guide = Cell {
        key: "guide",
        title: chip(
            "guide",
            tr(if p.guide { M::GuideOn } else { M::GuideOff }),
            Some(if p.guide {
                Icon::SpeakerHigh
            } else {
                Icon::SpeakerSlash
            }),
            p.guide,
            true,
            |s| s.prefs.guide = !s.prefs.guide,
        ),
        value: format!("{}%", p.guide_percent),
        steps: within(p.guide_percent as f64, 1., 100., p.guide),
        delta: |s, d| {
            s.prefs.guide_percent = (s.prefs.guide_percent as i32 + 5 * d).clamp(1, 100) as u32
        },
        range: slider(
            "guide-slider",
            tr(M::Guide),
            cw,
            s,
            p.guide,
            Scale {
                min: 1.,
                max: 100.,
                unit: "%",
                get: |s| s.prefs.guide_percent as f64,
                set: |s, v| s.prefs.guide_percent = v as u32,
            },
        ),
    };
    [click, guide]
}
fn controls(s: &App, w: f32, enabled: bool) -> El {
    let lang = s.prefs.language;
    let tr = |key| lang.text(key);
    let p = &s.prefs;
    let cw = (w - 24. - 3. * 14.) / 4.;
    let title = |key| label(tr(key), 12., GRAY);
    let within = |v: f64, min: f64, max: f64, on: bool| [on && v > min, on && v < max];
    let choice = |i: usize, n: usize| [enabled && i > 0, enabled && i + 1 < n];

    let tempo = Cell {
        key: "tempo",
        title: title(M::Tempo),
        value: format!("{} BPM", p.bpm),
        steps: within(p.bpm, 40., 200., enabled),
        delta: |s, d| s.prefs.bpm = (s.prefs.bpm + d as f64).clamp(40., 200.),
        range: slider(
            "tempo-slider",
            tr(M::Tempo),
            cw,
            s,
            enabled,
            Scale {
                min: 40.,
                max: 200.,
                unit: " BPM",
                get: |s| s.prefs.bpm,
                set: |s, v| s.prefs.bpm = v,
            },
        ),
    };
    let names: Vec<_> = PATTERNS
        .iter()
        .enumerate()
        .map(|(i, (name, _))| (format!("pattern-{i}"), tr(*name)))
        .collect();
    let pattern = Cell {
        key: "pattern",
        title: title(M::Subdivision),
        value: tr(PATTERNS[p.pattern].0).into(),
        steps: choice(p.pattern, PATTERNS.len()),
        delta: |s, d| {
            s.prefs.pattern =
                (s.prefs.pattern as i32 + d).clamp(0, PATTERNS.len() as i32 - 1) as usize
        },
        range: marks(cw, &names, p.pattern, enabled, |s, i| s.prefs.pattern = i),
    };
    let names = [
        ("duration-16".into(), tr(M::Fixed16)),
        ("duration-loop".into(), tr(M::Continuous)),
    ];
    let duration = Cell {
        key: "duration",
        title: line()
            .gap(4.)
            .child(
                if p.continuous {
                    Icon::Infinity
                } else {
                    Icon::Metronome
                }
                .view(false),
            )
            .child(title(M::Duration)),
        value: names[p.continuous as usize].1.into(),
        steps: choice(p.continuous as usize, 2),
        delta: |s, d| s.prefs.continuous = d > 0,
        range: marks(cw, &names, p.continuous as usize, enabled, |s, i| {
            s.prefs.continuous = i == 1
        }),
    };
    let reset = !p.automatic && p.offset != 0.;
    let offset = Cell {
        key: "offset",
        title: line()
            .w_full()
            .gap(0.)
            .child(title(M::Offset))
            .child(space())
            .child(if reset {
                chip(
                    "reset-offset",
                    tr(M::ResetOffset),
                    None,
                    false,
                    enabled,
                    |s| s.prefs.offset = 0.,
                )
            } else {
                el()
            }),
        value: if p.automatic {
            "Auto".into()
        } else {
            lang.decimal(format!("{} ms", p.offset))
        },
        steps: within(p.offset, -200., 500., enabled && !p.automatic),
        delta: |s, d| s.prefs.offset = (s.prefs.offset + d as f64).clamp(-200., 500.),
        range: slider(
            "offset-slider",
            tr(M::Offset),
            cw,
            s,
            enabled && !p.automatic,
            Scale {
                min: -200.,
                max: 500.,
                unit: " ms",
                get: |s| s.prefs.offset,
                set: |s, v| s.prefs.offset = v,
            },
        ),
    };
    let names = [
        ("clean".into(), tr(M::Clean)),
        ("distorted".into(), tr(M::Distorted)),
    ];
    let sound = Cell {
        key: "sound",
        title: title(M::Sound),
        value: names[p.gain as usize].1.into(),
        steps: choice(p.gain as usize, 2),
        delta: |s, d| s.prefs.gain = d > 0,
        range: marks(cw, &names, p.gain as usize, enabled, |s, i| {
            s.prefs.gain = i == 1
        }),
    };
    // Stored from high to low, shown so that + hears more.
    let names = [
        ("sense-2".into(), tr(M::Low)),
        ("sense-1".into(), tr(M::Medium)),
        ("sense-0".into(), tr(M::High)),
    ];
    let shown = 2 - p.sense.min(2);
    let sense = Cell {
        key: "sense",
        title: title(M::Sensitivity),
        value: names[shown].1.into(),
        steps: choice(shown, 3),
        delta: |s, d| s.prefs.sense = (s.prefs.sense as i32 - d).clamp(0, 2) as usize,
        range: marks(cw, &names, shown, enabled, |s, i| s.prefs.sense = 2 - i),
    };
    let [click, guide] = volumes(s, cw);
    let grid = |cells: [Cell; 4]| {
        let mut r = row().gap(14.);
        for c in cells {
            r = r.child(c.view(cw));
        }
        r
    };
    let mut panel = col()
        .gap(6.)
        .w_full()
        .padding(12.)
        .radius(16.)
        .fill(PANEL)
        .child(grid([tempo, pattern, duration, offset]))
        .child(grid([click, guide, sound, sense]));
    // Without a saved calibration there is nothing to choose.
    if p.automatic || !p.profiles.is_empty() {
        let mut calibration = line()
            .child(label(tr(M::Offset), 13., GRAY))
            .child(button(
                "manual-offset",
                tr(M::Manual),
                !p.automatic,
                enabled,
                |s| s.prefs.automatic = false,
            ))
            .child(button(
                "profiles",
                tr(M::Profiles),
                p.automatic,
                enabled && !p.profiles.is_empty(),
                |s| s.prefs.automatic = true,
            ));
        if p.automatic {
            if let Some(ms) = s
                .trace
                .timing
                .applied
                .get()
                .filter(|_| s.session.is_some() || s.done)
            {
                calibration = calibration.child(if s.trace.timing.matched.load(Relaxed) {
                    label(lang.decimal(format!("{ms:+.2} ms")), 14., LIME)
                } else {
                    label(tr(M::NoProfile), 14., LATE)
                });
            } else if let Some(last) = p.profiles.last() {
                calibration = calibration.child(label(
                    lang.decimal(format!("{} · {:+.2} ms", tr(M::LastSaved), last.ms)),
                    14.,
                    GRAY,
                ));
            }
        }
        panel = panel.child(calibration);
    }
    panel
}
// Each half-period is one event. Both cursors pass the same vertical line
// on every quarter, including the first beat of the count-in.
fn swing(beat: f64, division: usize) -> f32 {
    ((beat * division as f64).rem_euclid(2.) * std::f64::consts::PI).sin() as f32
}
// Use the nearest crossing in either direction, including negative count-in beats.
fn center_light(beat: f64, division: usize, period: f64) -> f32 {
    let phase = beat * division as f64;
    let distance = (phase - phase.round()).abs() * period;
    let u = (1. - distance / (period * 0.36).min(0.055)).clamp(0., 1.);
    (u * u * (3. - 2. * u)) as f32
}

fn dot(x: f32, y: f32, r: f32, c: Color) -> El {
    el().size(2. * r, 2. * r)
        .absolute(x - r, y - r)
        .radius(r)
        .fill(c)
}

fn oscillators(s: &App, w: f32) -> El {
    let lang = s.prefs.language;
    let tr = |key| lang.text(key);
    let playing = s.session.is_some() && s.beat >= -4. && (s.prefs.continuous || s.beat < 64.);
    let mid = w / 2.;
    let switches = line()
        .child(label(tr(M::Visuals), 13., GRAY))
        .child(
            button(
                "show-click",
                if s.prefs.show_click {
                    tr(M::ClickOn)
                } else {
                    tr(M::ClickOff)
                },
                s.prefs.show_click,
                true,
                |s| s.prefs.show_click = !s.prefs.show_click,
            )
            .w(94.),
        )
        .child(
            button(
                "show-guide",
                if s.prefs.show_guide {
                    tr(M::AttackOn)
                } else {
                    tr(M::AttackOff)
                },
                s.prefs.show_guide,
                true,
                |s| s.prefs.show_guide = !s.prefs.show_guide,
            )
            .w(159.),
        )
        .child(space())
        .child(label(
            format!("{} {}", 4 * PATTERNS[s.prefs.pattern].1, tr(M::PerBar)),
            12.,
            GRAY,
        ));
    let count = s.prefs.show_click as usize + s.prefs.show_guide as usize;
    if count == 0 {
        return switches;
    }
    let height = 6. + 36. * count as f32;
    let mut panel = el().key("oscillators").size(w, height).fill(BG).radius(10.);
    let reach = mid - 135.;
    let div = PATTERNS[s.prefs.pattern].1;
    for (i, (_, key, name, detail, n, tint)) in [
        (
            s.prefs.show_click,
            "click-cursor",
            tr(M::Click),
            format!("{} BPM", s.prefs.bpm),
            1,
            LIME,
        ),
        (
            s.prefs.show_guide,
            "guide-cursor",
            tr(M::Attack),
            tr(PATTERNS[s.prefs.pattern].0).to_owned(),
            div,
            EARLY,
        ),
    ]
    .into_iter()
    .filter(|item| item.0)
    .enumerate()
    {
        let y = 21. + i as f32 * 36.;
        let period = 60. / s.prefs.bpm / n as f64;
        let phase = swing(s.beat, n);
        // Keep fast sextuplets within a shorter visual travel distance.
        let amplitude = reach * (period as f32 / 0.55).clamp(0.18, 1.).sqrt();
        let x = mid + amplitude * phase;
        panel = panel
            .child(label(name, 13., tint).absolute(14., y - 8.))
            .child(
                col()
                    .w(116.)
                    .items_end()
                    .absolute(w - 130., y - 8.)
                    .child(label(detail, 13., GRAY)),
            )
            .child(
                el().size(2. * reach, 2.)
                    .absolute(mid - reach, y - 1.)
                    .fill(LINE),
            )
            .child(
                el().size(22., 22.)
                    .absolute(mid - 11., y - 11.)
                    .radius(11.)
                    .border(1.5, tint),
            );
        for sign in [-1., 1.] {
            panel = panel.child(
                el().size(2., 10.)
                    .absolute(mid + sign * amplitude - 1., y - 5.)
                    .fill(LINE),
            );
        }
        if playing {
            let light = center_light(s.beat, n, period);
            let elapsed = (s.beat * n as f64).rem_euclid(1.) * period;
            // Keep a brief afterglow on the target if the display skips the exact crossing.
            let echo = (1. - elapsed / (period * 0.55).min(0.085)).clamp(0., 1.) as f32;
            let radius = 7. + 3. * light;
            panel = panel
                .child(dot(mid, y, 17., tint.alpha(0.48 * echo)))
                .child(dot(mid, y, 10., tint.alpha(0.72 * echo)))
                .child(dot(x, y, 17., tint.alpha(0.28 * light)))
                .child(dot(x, y, 13., tint.alpha(0.55 * light)))
                .child(dot(x, y, radius, tint).key(key))
                .child(dot(x, y, radius - 1., Color::WHITE.alpha(light)));
        }
    }
    col().gap(6.).child(switches).child(
        panel.child(
            el().size(1., height - 10.)
                .fill(WHITE.alpha(0.65))
                .absolute(mid - 0.5, 5.),
        ),
    )
}

#[test]
fn cursors_cross_on_the_grid() {
    for div in [1, 2, 3, 4, 6] {
        for i in -4 * div..64 * div {
            let beat = i as f64 / div as f64;
            assert!(swing(beat, div as usize).abs() < 0.00001);
            assert!(swing(beat - 0.001, div as usize) * swing(beat + 0.001, div as usize) < 0.);
            assert_eq!(swing(beat, 1).abs() < 0.00001, i % div == 0);
        }
    }
}
/// Panels to show on the left, tools on the right.
fn toolbar(s: &App, enabled: bool) -> El {
    let p = &s.prefs;
    let tr = |k| p.language.text(k);
    let fold = |hidden| {
        Some(if hidden {
            Icon::CaretRight
        } else {
            Icon::CaretDown
        })
    };
    line()
        .w_full()
        .child(action(
            "toggle-history",
            tr(M::History),
            fold(p.hide_history),
            false,
            true,
            |s| s.prefs.hide_history = !s.prefs.hide_history,
        ))
        .child(action(
            "toggle-controls",
            tr(M::ExerciseSettings),
            fold(p.hide_controls),
            false,
            true,
            |s| s.prefs.hide_controls = !s.prefs.hide_controls,
        ))
        .child(action(
            "toggle-input",
            tr(M::Audio),
            fold(p.hide_input),
            false,
            true,
            |s| {
                s.prefs.hide_input = !s.prefs.hide_input;
                s.menu = false;
                s.output_menu = false;
            },
        ))
        .child(space())
        .child(action(
            "guided",
            tr(M::Guided),
            Some(Icon::ClipboardText),
            false,
            enabled,
            |s| {
                s.menu = false;
                s.output_menu = false;
                s.languages = false;
                s.practice.catalogue = true;
            },
        ))
        .child(button("calibrate", tr(M::Calibrate), false, enabled, |s| {
            s.preview = None;
            s.menu = false;
            s.output_menu = false;
            s.languages = false;
            s.status = if s.done { M::Results } else { M::Ready };
            s.cal = crate::calibration::Dialog {
                open: true,
                ..Default::default()
            };
        }))
        .child(button("tuner", tr(M::Tuner), false, enabled, |s| {
            s.menu = false;
            s.languages = false;
            s.output_menu = false;
            s.tuning = true;
            s.preview_input();
        }))
}
fn tuner_dialog(s: &App) -> El {
    let tr = |k| s.prefs.language.text(k);
    let close = |s: &mut App| {
        s.tuning = false;
        s.preview_wait = false;
        s.preview = None;
        s.meter = Default::default();
        s.status = if s.done { M::Results } else { M::Ready };
    };
    let hz = s
        .preview
        .as_ref()
        .map(|p| f32::from_bits(p.pitch.load(Relaxed)) as f64)
        .unwrap_or(0.);
    let (name, cents) = if hz > 0. {
        crate::tuner::note(hz)
    } else {
        ("—".into(), 0.)
    };
    let color = if hz == 0. {
        GRAY
    } else if cents.abs() <= 3. {
        LIME
    } else if cents < 0. {
        EARLY
    } else {
        LATE
    };
    let mut scale = el().size(500., 76.).fill(BG).radius(10.).child(
        el().size(28., 76.)
            .absolute(236., 0.)
            .fill(LIME.alpha(0.13)),
    );
    for i in -10i32..=10 {
        let h = if i % 5 == 0 { 34. } else { 15. };
        scale = scale.child(
            el().size(2., h)
                .absolute(249. + 23. * i as f32, 38. - h / 2.)
                .fill(if i == 0 { LIME } else { GRAY }),
        );
    }
    if hz > 0. {
        let x = 250. + 4.6 * cents as f32;
        scale = scale
            .child(
                el().size(4., 54.)
                    .absolute(x - 2., 11.)
                    .fill(color)
                    .radius(2.),
            )
            .child(dot(x, 38., 7., color));
    }
    let msg = if s.preview.is_none() || s.status == M::OpeningInput {
        tr(s.status).to_owned()
    } else if s.trace.alternate() != 0 {
        format!("{} {}", tr(M::OtherChannel), s.trace.alternate())
    } else if hz == 0. {
        tr(M::Pluck).to_owned()
    } else {
        s.prefs
            .language
            .decimal(format!("{hz:.1} Hz    {cents:+.1} cent"))
    };
    let title = tr(M::Tuner);
    let panel = col()
        .key("tuner-dialog")
        .role("dialog")
        .label(title)
        .modal(true, close)
        .w(560.)
        .padding(24.)
        .gap(12.)
        .items_center()
        .fill(PANEL)
        .radius(18.)
        .child(
            line()
                .w_full()
                .child(Icon::Gauge.view(false))
                .child(label(title, 22., WHITE))
                .child(space())
                .child(label("A4 · 440 Hz", 14., GRAY)),
        )
        .child(label(name, 68., color))
        .child(label(msg, 17., WHITE))
        .child(scale)
        .child(
            line()
                .w(500.)
                .child(label("−50", 14., EARLY))
                .child(space())
                .child(label("0", 14., LIME))
                .child(space())
                .child(label("+50", 14., LATE)),
        )
        .child(label(
            format!(
                "{} {}   ·   E2   A2   D3   G3   B3   E4",
                tr(M::Channel),
                s.prefs.channel
            ),
            14.,
            GRAY,
        ))
        .child(button("close-tuner", tr(M::Close), true, true, close));
    el().key("tuner-overlay")
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .center()
        .fill(Color::BLACK.alpha(0.7))
        .child(panel)
}

fn results(s: &App, width: f32) -> El {
    let lang = s.prefs.language;
    let tr = |key| lang.text(key);
    let w = width - 32.;
    let range = (s.engine.step as f32 / 2.).min(150.);
    let limit = s.engine.limit() as f32;
    let color = |d: f32| {
        if d.abs() <= limit {
            LIME
        } else if d < 0. {
            EARLY
        } else {
            LATE
        }
    };
    let d = s.last as f32;
    let mut status = line().child(label(tr(s.status), 15., LIME)).child(space());
    if let Some(test) = &s.preview {
        status = status
            .child(label(
                format!("{}  {}", tr(M::Trial), test.count.load(Relaxed)),
                14.,
                WHITE,
            ))
            .child(button("clear", tr(M::Clear), false, true, |s| {
                if let Some(t) = &s.preview {
                    t.count.store(0, Relaxed)
                }
            }));
    } else {
        status = status.child(label(
            if s.prefs.continuous {
                format!(
                    "{} {} · ∞",
                    tr(M::Bar),
                    ((s.beat / 4.).floor() as i64 + 1).max(0)
                )
            } else {
                format!(
                    "{} {} / 16",
                    tr(M::Bar),
                    ((s.beat / 4.).floor() as i32 + 1).clamp(0, 16)
                )
            },
            14.,
            GRAY,
        ));
    }
    let mut beats = line();
    for i in 0..4 {
        let lit = s.session.is_some()
            && s.beat >= -4.
            && (s.prefs.continuous || s.beat < 64.)
            && (s.beat.floor() as i32).rem_euclid(4) == i;
        beats = beats.child(el().size((w - 24.) / 4., 5.).radius(3.).fill(if lit {
            LIME
        } else {
            LINE
        }));
    }
    let mut scale = el().size(w, 38.).child(
        el().size(w * limit / range, 38.)
            .absolute(w * (1. - limit / range) / 2., 0.)
            .fill(LIME.alpha(0.10))
            .radius(5.),
    );
    for i in 0..=20 {
        let h = if i % 5 == 0 { 28. } else { 12. };
        scale = scale.child(
            el().size(1., h)
                .absolute((w - 1.) * i as f32 / 20., 19. - h / 2.)
                .fill(if i == 10 { LIME } else { LINE }),
        );
    }
    if d.is_finite() {
        let x = (w / 2. * (1. + d / range)).clamp(7., w - 7.);
        scale = scale.child(
            el().size(16., 16.)
                .radius(8.)
                .fill(color(d))
                .absolute(x - 8., 11.),
        )
    }
    let mut chart = el()
        .size(w, 60.)
        .fill(BG)
        .radius(7.)
        .child(
            el().size(w, 52. * limit / range)
                .absolute(0., 30. - 26. * limit / range)
                .fill(LIME.alpha(0.08)),
        )
        .child(el().size(w, 1.).fill(LINE).absolute(0., 30.));
    let per_bar = s.engine.notes.len() / 16;
    let shift = s.rolling.first % per_bar;
    for i in 1..=16 {
        let index = i * per_bar - shift;
        if index >= s.engine.notes.len() {
            break;
        }
        chart = chart.child(
            el().size(1., 60.)
                .fill(CTRL)
                .absolute(w * index as f32 / s.engine.notes.len() as f32, 0.),
        );
    }
    let scored = s.scored_notes();
    let progress = if s.prefs.continuous {
        scored as f32 / s.engine.notes.len() as f32
    } else if s.done {
        1.
    } else {
        ((s.beat - s.effective_ms() * s.prefs.bpm / 60000.) / 64.).clamp(0., 1.) as f32
    };
    for (i, &hit) in s.engine.notes.iter().enumerate() {
        let f = (i as f32 + 0.5) / s.engine.notes.len() as f32;
        if s.engine.excluded(i) {
            chart = chart.child(el().size(2., 16.).absolute(f * w, 22.).fill(GRAY));
        } else if hit.is_finite() {
            chart = chart.child(
                el().size(5., 5.)
                    .radius(2.5)
                    .absolute(
                        f * w - 2.5,
                        27.5 - 25. * (hit as f32 / range).clamp(-1., 1.),
                    )
                    .fill(color(hit as f32)),
            );
        } else if f < progress {
            chart = chart.child(el().size(1.5, 9.).absolute(f * w, 25.5).fill(LATE));
        }
    }
    if s.session.is_some() {
        chart = chart.child(el().size(1., 60.).absolute(w * progress, 0.).fill(WHITE))
    }
    let [score, good, missing, extra, mean] = s.engine.result_until(scored);
    let mut stats = line().gap(28.);
    for (name, value) in [
        (tr(M::Missed), format!("{missing} / {extra}")),
        (
            tr(M::Mean),
            if mean.is_finite() {
                lang.decimal(format!("{mean:+.1} ms"))
            } else {
                "—".into()
            },
        ),
    ] {
        stats = stats.child(line().child(label(name, 13., GRAY)).child(label(
            if scored > 0 { &value } else { "—" },
            18.,
            WHITE,
        )));
    }
    let (value, hint, tint) = if !d.is_finite() {
        (
            "— ms".to_owned(),
            if s.prefs.show_guide {
                tr(M::BlueHint)
            } else if s.prefs.show_click {
                tr(M::GreenHint)
            } else {
                tr(M::Last)
            },
            WHITE,
        )
    } else {
        (
            format!("{d:+.0} ms"),
            if d.abs() <= limit {
                tr(M::OnTime)
            } else if d < 0. {
                tr(M::Early)
            } else {
                tr(M::Late)
            },
            color(d),
        )
    };
    // With the other panels closed the score is readable from a distance.
    let compact = s.prefs.hide_input && s.prefs.hide_controls;
    let side = 190.;
    let main = col()
        .w_full()
        .padding(16.)
        .radius(18.)
        .fill(PANEL)
        .gap(6.)
        .child(status)
        .child(beats)
        .child(oscillators(s, w))
        .child(
            line()
                .w_full()
                .child(
                    col()
                        .w(side)
                        .child(line().gap(5.).child(Icon::Pick.view(false)).child(label(
                            tr(M::Accuracy),
                            13.,
                            GRAY,
                        )))
                        .child(
                            label(
                                if score.is_finite() {
                                    format!("{score:.0}%")
                                } else {
                                    "—".into()
                                },
                                if compact { 68. } else { 38. },
                                LIME,
                            )
                            .key("score"),
                        ),
                )
                .child(
                    col()
                        .grow(1.)
                        .items_center()
                        .child(label(value, 34., tint))
                        .child(label(hint, 13., GRAY)),
                )
                .child(
                    col()
                        .w(side)
                        .items_end()
                        .gap(2.)
                        .child(label(tr(M::OnTime), 13., GRAY))
                        .child(label(
                            format!("{good} / {}", s.engine.eligible_until(scored)),
                            23.,
                            WHITE,
                        ))
                        .child(label(
                            tr(if s.prefs.continuous {
                                M::Window16
                            } else {
                                M::Fixed16
                            }),
                            12.,
                            GRAY,
                        )),
                ),
        )
        .child(scale)
        .child(
            line()
                .justify_between()
                .child(label(
                    format!("{}  −{range:.0} ms", tr(M::Early)),
                    13.,
                    EARLY,
                ))
                .child(label(lang.decimal(format!("±{limit:.1} ms")), 13., LIME))
                .child(label(format!("+{range:.0} ms  {}", tr(M::Late)), 13., LATE)),
        );
    if s.prefs.hide_history {
        return main;
    }
    main.child(
        line()
            .pt(5.)
            .child(label(tr(M::History), 15., WHITE))
            .child(label(
                format!("{}  {}", tr(M::Count), s.engine.count()),
                13.,
                GRAY,
            ))
            .child(space())
            .child(label(tr(M::Above), 12., GRAY)),
    )
    .child(if s.engine.eligible() < s.engine.notes.len() {
        label(
            format!(
                "Xrun · {} {}",
                tr(M::Excluded),
                s.engine.notes.len() - s.engine.eligible()
            ),
            13.,
            GRAY,
        )
    } else {
        el()
    })
    .child(chart)
    .child(stats)
}
fn open_link(url: &'static str) {
    let program = if cfg!(windows) {
        "explorer.exe"
    } else if cfg!(target_os = "linux") {
        "xdg-open"
    } else {
        "/usr/bin/open"
    };
    std::thread::spawn(move || {
        if let Err(e) = std::process::Command::new(program).arg(url).status() {
            eprintln!("Open link: {e}");
        }
    });
}

fn report_dialog(s: &App, report: &str) -> El {
    let tr = |m| s.prefs.language.text(m);
    let close = |s: &mut App| s.report = None;
    let title = tr(M::Diagnostics);
    let copy_title = tr(match s.copy_ok {
        None => M::CopyReport,
        Some(true) => M::Copied,
        Some(false) => M::CopyError,
    });
    let copy = el()
        .key("copy-report")
        .role("button")
        .label(copy_title)
        .focusable(true)
        .center()
        .h(34.)
        .px(14.)
        .radius(8.)
        .fill(LIME)
        .child(
            line()
                .gap(6.)
                .child(
                    if s.copy_ok == Some(true) {
                        Icon::Check
                    } else {
                        Icon::ClipboardText
                    }
                    .view(true),
                )
                .child(label(copy_title, 14., BG)),
        )
        .on_press(|s: &mut App, tx: &mut rune::Tx| {
            if let Some(report) = s.report.clone() {
                tx.copy_then(report, |s: &mut App, result, _| {
                    s.copy_ok = Some(result.is_ok())
                });
            }
        });
    let mut preview = col().w_full().gap(6.).padding(14.).fill(BG).radius(10.);
    for line in report.lines() {
        preview = preview.child(label(line, 13., WHITE));
    }
    let issue = button("issue", tr(M::PublicIssue), false, true, |_| {
        open_link("https://github.com/fabsguitarspace/Plettro/issues/new?title=Audio%20-%20")
    });
    let actions = line().child(copy).child(issue).child(space()).child(button(
        "close-report",
        tr(M::Close),
        false,
        true,
        close,
    ));
    let dialog = col()
        .key("report-dialog")
        .role("dialog")
        .label(title)
        .modal(true, close)
        .w(640.)
        .padding(22.)
        .radius(16.)
        .gap(14.)
        .fill(PANEL)
        .child(label(title, 22., LIME))
        .child(label(tr(M::PrivacyHint), 14., GRAY))
        .child(preview)
        .child(label(tr(M::ShareHint), 14., WHITE).w_full().wrap())
        .child(actions);
    el().key("diagnostics-backdrop")
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .center()
        .fill(Color::BLACK.alpha(0.65))
        .child(dialog)
}

fn calibration_dialog(s: &App) -> El {
    use crate::calibration::{Failure, N, TOTAL};
    let lang = s.prefs.language;
    let tr = |k| lang.text(k);
    let cal = &s.cal;
    let busy = cal.busy();
    let close = |s: &mut App| s.cal = Default::default();
    let title = tr(M::Calibrate);
    let mut panel = col()
        .key("cal-dialog")
        .role("dialog")
        .label(title)
        .modal(true, close)
        .w(640.)
        .padding(22.)
        .radius(16.)
        .gap(12.)
        .fill(PANEL)
        .child(label(format!("{} · {}", title, tr(M::Offset)), 22., LIME));
    let input = s
        .devices
        .get(s.device)
        .map(|d| d.0.as_str())
        .unwrap_or(tr(M::Absent));
    let output = if s.prefs.use_asio() {
        input
    } else {
        match &s.prefs.output {
            None => tr(M::SystemDefault),
            Some(id) => s
                .outputs
                .iter()
                .find(|(k, _)| id == k)
                .map(|(_, n)| n.as_str())
                .unwrap_or(tr(M::Absent)),
        }
    };
    let ready = s.devices.get(s.device).is_some();
    let channel = s.prefs.channel;
    #[cfg(target_os = "linux")]
    let jack = s.router.as_ref().filter(|_| s.prefs.jack).map(|r| {
        let output = format!("L {} · R {}", r.summary(1), r.summary(2));
        [r.summary(0), output]
    });
    #[cfg(target_os = "linux")]
    let (input, output, ready, channel) = match &jack {
        Some([input, output]) => (input.as_str(), output.as_str(), true, 1),
        None if s.prefs.jack => (tr(M::Absent), tr(M::Absent), false, 1),
        None => (input, output, ready, channel),
    };
    let driver = if s.prefs.use_jack() {
        "JACK"
    } else if s.prefs.use_asio() {
        "ASIO"
    } else if cfg!(windows) {
        "WASAPI"
    } else if cfg!(target_os = "macos") {
        "Core Audio"
    } else {
        "ALSA"
    };
    panel = panel.child(
        label(
            format!(
                "{} · {} {} · {} → {}",
                driver,
                tr(M::Channel),
                channel,
                input,
                output
            ),
            14.,
            WHITE,
        )
        .w_full()
        .truncate_fade(),
    );
    let mut methods = line();
    for (key, name, acoustic) in [
        ("loopback", "Loopback", false),
        ("acoustic", tr(M::Acoustic), true),
    ] {
        methods = methods.child(button(
            key,
            name,
            cal.acoustic == acoustic,
            !busy,
            move |s| {
                s.cal = crate::calibration::Dialog {
                    open: true,
                    acoustic,
                    ..Default::default()
                };
            },
        ));
    }
    panel = panel
        .child(methods)
        .child(
            label(
                tr(if cal.acoustic {
                    M::AcousticHelp
                } else {
                    M::CableHelp
                }),
                15.,
                WHITE,
            )
            .w_full()
            .wrap(),
        )
        .child(label(tr(M::CalInfo), 14., GRAY));
    if let Some(route) = cal
        .route
        .clone()
        .or_else(|| if busy { s.trace.timing.ready() } else { None })
    {
        panel = panel.child(label(
            lang.decimal(format!(
                "IN  {} Hz · {} fr      OUT  {} Hz · {} fr    ·    {} {:+.2} ms",
                route.rates[0],
                route.buffers[0],
                route.rates[1],
                route.buffers[1],
                tr(M::Offset),
                s.prefs.correction(&route)
            )),
            14.,
            GRAY,
        ));
    }
    if let Some(f) = cal.failure {
        panel = panel.child(
            label(
                tr(match f {
                    Failure::Audio => M::AudioError,
                    Failure::Clipped => M::Clipped,
                    Failure::Weak => M::Weak,
                    Failure::Unstable => M::Unstable,
                }),
                15.,
                LATE,
            )
            .w_full()
            .wrap(),
        );
    } else if busy {
        let i = cal.probe.progress.load(Relaxed) as usize;
        let (key, k, total) = if i < N {
            (M::Measure, i, N)
        } else {
            (M::Verify, i - N, TOTAL - N)
        };
        panel = panel
            .child(label(format!("{}   {k}/{total}", tr(key)), 17., LIME))
            .child(
                el().w(590.)
                    .h(5.)
                    .fill(CTRL)
                    .child(el().w(590. * i as f32 / TOTAL as f32).h(5.).fill(LIME)),
            );
    } else if let Some(r) = cal.reading() {
        panel = panel
            .child(label(
                lang.decimal(format!(
                    "{}  {}/20    ·    {}  {:+.2} ms    ·    Jitter  {:.2} ms",
                    tr(M::Valid),
                    r.valid,
                    tr(M::Offset),
                    r.ms,
                    r.jitter
                )),
                15.,
                WHITE,
            ))
            .child(
                label(
                    lang.decimal(format!(
                        "{}  {:+.2} ms    ·    {}",
                        tr(M::Verify),
                        r.residual,
                        tr(if r.verified { M::Verified } else { M::Unstable })
                    )),
                    15.,
                    if r.verified { LIME } else { LATE },
                )
                .w_full()
                .wrap(),
            );
    }
    let mut actions = line()
        .child(button(
            "cal-close",
            tr(if busy { M::Stop } else { M::Close }),
            false,
            true,
            close,
        ))
        .child(space());
    if !busy {
        actions = actions.child(button(
            "cal-start",
            tr(M::Measure),
            false,
            ready,
            App::begin_calibration,
        ));
        if cal.failure.is_none() && cal.reading().is_some_and(|r| r.verified) {
            actions = actions.child(button(
                "cal-save",
                tr(M::ApplyCal),
                true,
                true,
                App::apply_calibration,
            ));
        }
    }
    el().key("cal-overlay")
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .center()
        .fill(Color::BLACK.alpha(0.7))
        .child(panel.child(actions))
}

fn credits_dialog(s: &App) -> El {
    let lang = s.prefs.language;
    let title = lang.text(M::Credits);
    let close = |s: &mut App| s.credits = false;
    el().key("credits-backdrop")
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .center()
        .fill(Color::BLACK.alpha(0.65))
        .child(
            col()
                .key("credits-dialog")
                .role("dialog")
                .label(title)
                .modal(true, close)
                .w(380.)
                .padding(24.)
                .gap(14.)
                .items_center()
                .fill(PANEL)
                .radius(18.)
                .border(1., LINE)
                .child(el().size(64., 64.).pixels(&s.logo))
                .child(label(
                    format!("Plettro {}  ·  {title}", updates::CURRENT),
                    14.,
                    GRAY,
                ))
                .child(label("Fabrizio's Guitar Space", 23., WHITE))
                .child(button(
                    "arcticons",
                    "Arcticons · CC BY-SA 4.0 ↗",
                    false,
                    true,
                    |_| open_link("https://github.com/Arcticons-Team/Arcticons"),
                ))
                .child(
                    button(
                        "youtube",
                        "YouTube  ·  @fabsguitarspace  ↗",
                        true,
                        true,
                        |_| open_link("https://www.youtube.com/@fabsguitarspace"),
                    )
                    .h(38.),
                )
                .child(match &s.updates {
                    Update::Available(v) => button(
                        "download-update",
                        &format!("{} v{v}", lang.text(M::DownloadUpdate)),
                        true,
                        true,
                        |_| open_link(updates::PAGE),
                    ),
                    Update::Checking(_) => label(lang.text(M::CheckingUpdates), 14., GRAY),
                    Update::Failed => label(lang.text(M::CheckFailed), 14., WHITE),
                    Update::Current => label(lang.text(M::UpToDate), 14., LIME),
                    Update::Idle => el(),
                })
                .child(button(
                    "check-updates",
                    lang.text(M::CheckUpdates),
                    false,
                    !s.updates.checking(),
                    |s| s.updates.start(),
                ))
                .child(button(
                    "close-credits",
                    lang.text(M::Close),
                    false,
                    true,
                    close,
                )),
        )
}

pub fn view(s: &App, cx: &mut Cx<App>) -> El {
    #[cfg(target_os = "linux")]
    if s.routing {
        let (w, h) = cx.window_size();
        return jack::routing_panel(s, w, h);
    }
    let lang = s.prefs.language;
    let tr = |key| lang.text(key);
    let w = (cx.window_size().0 - 48.).clamp(752., 1060.);
    let active = s.session.is_some();
    let ready = !s.waiting && !s.preview_wait && s.scan.is_none() && !s.practice.active();
    #[cfg(target_os = "linux")]
    let ready = ready && s.jack_scan.is_none();
    let mut body = col().w(w).gap(9.).pt(16.).pb(10.).child(
        line()
            .child(el().key("logo").size(36., 36.).pixels(&s.logo))
            .child(label("Plettro", 27., LIME))
            .child(if w >= 1060. {
                label(
                    if s.prefs.continuous {
                        tr(M::Continuous)
                    } else {
                        tr(M::Title)
                    },
                    14.,
                    GRAY,
                )
            } else {
                el()
            })
            .child(space())
            .child(button(
                "diagnostics",
                tr(M::Diagnostics),
                s.trace.failed(),
                true,
                |s| {
                    let age = if s.session.is_some() || s.preview.is_some() {
                        format!(" | elapsed={} ms", s.trace.ms())
                    } else {
                        String::new()
                    };
                    s.report = Some(format!("{}\nUI: {:?}{}", s.trace.report(), s.status, age));
                    s.copy_ok = None;
                    s.languages = false;
                    s.menu = false;
                },
            ))
            .child(button(
                "credits",
                &match &s.updates {
                    Update::Available(v) => format!("{} · v{v} ↑", tr(M::Credits)),
                    _ => tr(M::Credits).to_owned(),
                },
                matches!(s.updates, Update::Available(_)),
                !active && ready,
                |s| {
                    s.languages = false;
                    s.menu = false;
                    s.credits = true;
                },
            ))
            .child(button(
                "language",
                &format!("{}  ▾", lang.name()),
                false,
                true,
                |s| s.languages = !s.languages,
            ))
            .child(
                action(
                    "start",
                    if active { tr(M::Stop) } else { tr(M::Start) },
                    Some(if active { Icon::Stop } else { Icon::Play }),
                    true,
                    ready,
                    |s| {
                        s.menu = false;
                        s.toggle()
                    },
                )
                .w(168.)
                .h(39.),
            ),
    );
    if s.languages {
        let mut choices = line().key("languages").center();
        for (i, l) in Language::ALL.into_iter().enumerate() {
            choices = choices.child(button(
                &format!("lang-{i}"),
                l.name(),
                lang == l,
                true,
                move |s| {
                    s.prefs.language = l;
                    s.languages = false;
                },
            ));
        }
        body = body.child(choices);
    }
    body = body
        .child(toolbar(s, !active && ready))
        .child(results(s, w));
    if !s.prefs.hide_controls {
        body = body.child(controls(s, w, !active && ready));
    }
    #[cfg(target_os = "linux")]
    if !s.prefs.hide_input {
        body = body.child(
            line()
                .child(button(
                    "alsa",
                    "ALSA",
                    !s.prefs.jack,
                    !active && ready,
                    |s| s.select_driver(false),
                ))
                .child(button(
                    "jack",
                    "JACK",
                    s.prefs.jack,
                    !active && ready,
                    |s| s.select_driver(true),
                )),
        );
    }
    if !s.prefs.hide_input {
        #[cfg(target_os = "linux")]
        let input = if s.prefs.jack {
            jack::input_panel(s, w, !active && ready)
        } else {
            input_panel(s, w, !active && ready)
        };
        #[cfg(not(target_os = "linux"))]
        let input = input_panel(s, w, !active && ready);
        body = body.child(input);
    }
    if s.save_error {
        body = body.child(label(tr(M::SaveError), 13., LATE))
    }
    body = body.child(label(tr(M::Footer), 12., GRAY));
    let page = col()
        .key("page")
        .fill(BG)
        .w_full()
        .h_full()
        .items_center()
        .scroll(ScrollSpec::default())
        .child(body);
    let root = el().w_full().h_full().child(page);
    if s.tuning {
        root.child(tuner_dialog(s))
    } else if s.cal.open {
        root.child(calibration_dialog(s))
    } else if let Some(report) = s.report.as_deref() {
        root.child(report_dialog(s, report))
    } else if s.credits {
        root.child(credits_dialog(s))
    } else if s.practice.catalogue {
        root.child(practice::catalogue(s, cx.window_size().1))
    } else if let Some(menu) = device_menu(s).filter(|_| !active && ready && !s.prefs.hide_input) {
        root.child(menu)
    } else {
        root
    }
}

#[test]
fn rune_controls_update_exercise_and_levels() {
    use rune::{Env, Runtime};
    let mut state = App::default();
    state.prefs = super::Preferences::default();
    state.reset();
    let mut rt = Runtime::new(
        state,
        view,
        (800., 900.),
        Env {
            system_dark: true,
            scale: 2.,
        },
    );
    rt.frame(0.);
    for key in [
        "pattern-4",
        "tempo-plus",
        "guide",
        "click-slider",
        "clean",
        "sense-0",
        "offset-minus",
        "output",
    ] {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
        assert!((0. ..800.).contains(&x) && (0. ..900.).contains(&y));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1. / 60.);
    }
    assert_eq!(rt.state.engine.notes.len(), 384);
    assert_eq!(rt.state.prefs.bpm, 91.);
    assert!(rt.state.prefs.guide);
    assert_eq!(rt.state.prefs.click_percent, 50);
    assert!(!rt.state.prefs.gain);
    assert_eq!(rt.state.prefs.sense, 0);
    assert_eq!(rt.state.prefs.offset, -1.);
    assert!(rt.state.output_menu);
    // The list covers the page until it is dismissed.
    assert!(rt.find("device-menu").is_some());
    rt.key(rune::KeyEvent {
        key: rune::Key::Escape,
        mods: Default::default(),
    });
    rt.frame(1.);
    assert!(!rt.state.output_menu && rt.find("device-menu").is_none());
}

#[test]
fn independent_visual_switches() {
    use rune::{Env, Runtime};
    let mut state = App::default();
    state.prefs = super::Preferences::default();
    state.prefs.guide = true;
    state.reset();
    let mut rt = Runtime::new(
        state,
        view,
        (800., 900.),
        Env {
            system_dark: true,
            scale: 2.,
        },
    );
    rt.frame(0.);
    for (key, click, guide) in [
        ("show-click", false, true),
        ("show-guide", false, false),
        ("show-click", true, false),
        ("show-guide", true, true),
    ] {
        let (x, y) = rt.find(key).unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1. / 60.);
        let p = &rt.state.prefs;
        assert_eq!((p.show_click, p.show_guide), (click, guide));
        assert!(p.guide);
        assert_eq!((p.click_percent, p.guide_percent), (70, 60));
        assert_eq!(rt.find("oscillators").is_some(), click || guide);
    }
}

#[test]
fn strongest_light_at_each_crossing() {
    for div in [1, 2, 3, 4, 6] {
        for bpm in [40., 90., 200.] {
            let period = 60. / bpm / div as f64;
            for k in -4 * div..64 * div {
                let b = k as f64 / div as f64;
                assert_eq!(center_light(b, div as usize, period), 1.);
                assert_eq!(center_light(b + 0.5 / div as f64, div as usize, period), 0.);
                for ms in [-8., 8.] {
                    assert!(center_light(b + ms * bpm / 60000., div as usize, period) > 0.5);
                }
            }
        }
    }
}

#[test]
fn switch_languages_without_resetting_results() {
    use rune::{Env, Runtime};
    let mut state = App::default();
    state.prefs = super::Preferences::default();
    state.reset();
    state.status = M::Results;
    state.done = true;
    state.engine.hit(5.);
    let mut rt = Runtime::new(
        state,
        view,
        (800., 900.),
        Env {
            system_dark: true,
            scale: 2.,
        },
    );
    rt.frame(0.);
    for (i, lang) in Language::ALL.into_iter().enumerate() {
        for key in ["language".to_owned(), format!("lang-{i}")] {
            let (x, y) = rt.find(&key).unwrap();
            assert!(x > 0. && x < 800.);
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(1. / 60.);
        }
        assert_eq!(rt.state.prefs.language, lang);
        assert!(rt.state.done);
        assert_eq!(rt.state.engine.notes[0], 5.);
        assert_eq!(rt.state.status, M::Results);
        for key in [
            "start",
            "pattern-4",
            "show-guide",
            "guide",
            "offset-plus",
            "channel-plus",
        ] {
            let (x, y) = rt.find(key).unwrap();
            assert!(
                (0. ..800.).contains(&x) && (0. ..900.).contains(&y),
                "{lang:?} {key}"
            );
        }
    }
}

#[test]
fn credits_open_and_close() {
    use rune::{Env, Runtime};
    for updates in [
        Update::Current,
        Update::Available(semver::Version::new(0, 2, 2)),
    ] {
        let available = matches!(updates, Update::Available(_));
        let mut rt = Runtime::new(
            App {
                updates,
                ..App::default()
            },
            view,
            (800., 900.),
            Env {
                system_dark: true,
                scale: 2.,
            },
        );
        rt.frame(0.);
        for (key, visible) in [("credits", true), ("close-credits", false)] {
            let (x, y) = rt.find(key).unwrap();
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(1. / 60.);
            assert_eq!(rt.state.credits, visible);
            assert_eq!(rt.find("youtube").is_some(), visible);
            assert_eq!(rt.find("check-updates").is_some(), visible);
            assert_eq!(rt.find("download-update").is_some(), visible && available);
        }
    }
}

#[test]
fn show_only_supported_drivers() {
    let mut rt = rune::Runtime::new(
        App {
            prefs: Default::default(),
            ..Default::default()
        },
        view,
        (902., 862.),
        rune::Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.frame(0.);
    for key in ["alsa", "jack"] {
        assert_eq!(rt.find(key).is_some(), cfg!(target_os = "linux"));
    }
    for key in ["WASAPI", "ASIO"] {
        assert_eq!(rt.find(key).is_some(), cfg!(all(windows, feature = "asio")));
    }
}

#[test]
fn diagnostics_after_failure() {
    let mut state = App::default();
    state.status = M::AudioError;
    state
        .trace
        .fail("output.stream", Some(cpal::ErrorKind::DeviceNotAvailable));
    let mut rt = rune::Runtime::new(
        state,
        view,
        (800., 570.),
        rune::Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.frame(0.);
    for key in ["diagnostics", "copy-report", "close-report"] {
        let (x, y) = rt.find(key).unwrap();
        assert!((0. ..800.).contains(&x) && (0. ..570.).contains(&y));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1. / 60.);
        if key == "diagnostics" {
            assert!(rt
                .state
                .report
                .as_ref()
                .unwrap()
                .contains("output.stream DeviceNotAvailable"));
        }
    }
    assert!(rt.state.report.is_none());
    assert_eq!(rt.state.status, M::AudioError);
}

#[test]
fn output_selection_and_restore_default() {
    let mut state = App::default();
    state.prefs = super::Preferences::default();
    state.outputs = vec![("out-1".into(), "Headphones".into())];
    let mut rt = rune::Runtime::new(
        state,
        view,
        (902., 862.),
        rune::Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.frame(0.);
    for key in ["output", "output-0", "output", "output-default"] {
        let (x, y) = rt.find(key).unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1. / 60.);
        if key == "output-0" {
            assert_eq!(rt.state.prefs.output.as_deref(), Some("out-1"));
        }
    }
    assert!(rt.state.prefs.output.is_none());
}

#[test]
fn guided_calibration_requires_verified_measurement() {
    use crate::calibration::{Reading, Route};
    let mut state = App::default();
    state.prefs = super::Preferences::default();
    let mut rt = rune::Runtime::new(
        state,
        view,
        (800., 570.),
        rune::Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.frame(0.);
    let press = |rt: &mut rune::Runtime<App>, key: &str| {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("{key}"));
        assert!(x > 0. && y > 0. && x < 800. && y < 900., "{key} {x} {y}");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.02);
    };
    press(&mut rt, "calibrate");
    assert!(rt.find("cal-save").is_none());
    press(&mut rt, "acoustic");
    assert!(rt.state.cal.acoustic);
    press(&mut rt, "cal-close");
    assert!(!rt.state.cal.open);
    let mut state = App::default();
    state.prefs = super::Preferences::default();
    state.cal.open = true;
    state.cal.route = Some(Route {
        devices: ["a".into(), "b".into()],
        asio: false,
        channel: 1,
        rates: [48000; 2],
        buffers: [256; 2],
    });
    state
        .cal
        .probe
        .result
        .set(Ok(Reading {
            ms: 12.3,
            jitter: 0.1,
            valid: 20,
            residual: 0.1,
            verified: true,
        }))
        .unwrap();
    let mut rt = rune::Runtime::new(
        state,
        view,
        (800., 900.),
        rune::Env {
            system_dark: true,
            scale: 1.,
        },
    );
    rt.frame(0.);
    press(&mut rt, "cal-save");
    assert_eq!(rt.state.prefs.profiles[0].ms, 12.3);
    assert!(rt.state.prefs.automatic && !rt.state.cal.open);
    press(&mut rt, "manual-offset");
    assert!(!rt.state.prefs.automatic);
}
#[test]
fn continuous_dashboard_and_tuner() {
    for language in Language::ALL {
        let mut state = App::default();
        state.prefs = super::Preferences {
            language,
            ..Default::default()
        };
        state.devices.clear();
        state.reset();
        let mut rt = rune::Runtime::new(
            state,
            view,
            (800., 570.),
            rune::Env {
                system_dark: true,
                scale: 1.,
            },
        );
        rt.frame(0.);
        for key in [
            "start",
            "credits",
            "language",
            "diagnostics",
            "calibrate",
            "score",
        ] {
            let (x, y) = rt.find(key).unwrap();
            assert!(
                x > 0. && x < 800. && y > 0. && y < 570.,
                "{language:?} {key} {x} {y}"
            );
        }
        for key in [
            "toggle-input",
            "toggle-controls",
            "toggle-history",
            "tuner",
            "close-tuner",
        ] {
            let (x, y) = rt.find(key).unwrap_or_else(|| panic!("{language:?} {key}"));
            assert!(
                x > 0. && x < 800. && y > 0. && y < 570.,
                "{language:?} {key} {x} {y}"
            );
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.02);
            assert_eq!(rt.state.tuning, key == "tuner");
        }
        assert!(
            rt.state.prefs.hide_input
                && rt.state.prefs.hide_controls
                && rt.state.prefs.hide_history
        );
        assert!(rt.find("source").is_none() && rt.find("tempo-plus").is_none());
        assert!(rt.find("score").unwrap().0 < 800.);
        assert!(rt.state.preview.is_none());
    }
}

#[test]
fn sliders_work_from_keyboard_and_assistive_technology() {
    use rune::{
        a11y::{Action, ActionData},
        Env, Key, KeyEvent, Mods, Runtime,
    };
    let mut state = App::default();
    state.prefs = super::Preferences::default();
    state.prefs.automatic = false;
    state.prefs.offset = -13.5;
    state.prefs.guide = false;
    state.prefs.language = Language::It;
    state.reset();
    let mut rt = Runtime::new(
        state,
        view,
        (902., 1100.),
        Env {
            system_dark: true,
            scale: 2.,
        },
    );
    rt.frame(0.);
    fn press(rt: &mut Runtime<App>, key: Key) {
        rt.key(KeyEvent {
            key,
            mods: Mods::default(),
        });
        rt.frame(1. / 60.);
    }
    fn focus(rt: &mut Runtime<App>, key: &str) {
        for _ in 0..80 {
            press(rt, Key::Tab);
            if rt
                .elements()
                .iter()
                .any(|e| e.focused && e.key.as_deref() == Some(key))
            {
                return;
            }
        }
        panic!("Tab never reached {key}");
    }
    let slider = |rt: &Runtime<App>, key: &str| {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap()
    };

    focus(&mut rt, "tempo-slider");
    assert!(slider(&rt, "tempo-slider").focus_visible);
    let bpm = rt.state.prefs.bpm;
    press(&mut rt, Key::Right);
    assert_eq!(rt.state.prefs.bpm, bpm + 1.);
    press(&mut rt, Key::PageUp);
    assert_eq!(rt.state.prefs.bpm, bpm + 11.);
    press(&mut rt, Key::End);
    press(&mut rt, Key::Up);
    assert_eq!(rt.state.prefs.bpm, 200.);
    press(&mut rt, Key::Home);
    press(&mut rt, Key::Left);
    assert_eq!(rt.state.prefs.bpm, 40.);

    // A calibrated fraction survives single steps, as with the − and + buttons.
    focus(&mut rt, "offset-slider");
    press(&mut rt, Key::Right);
    assert_eq!(rt.state.prefs.offset, -12.5);

    focus(&mut rt, "click-slider");
    press(&mut rt, Key::Home);
    assert_eq!(rt.state.prefs.click_percent, 0);
    assert!(rt.accessibility_action(
        "click-slider",
        Action::SetValue,
        Some(ActionData::NumericValue(35.)),
    ));
    rt.frame(1. / 60.);
    assert_eq!(rt.state.prefs.click_percent, 35);
    assert!(rt.accessibility_action("click-slider", Action::Increment, None));
    rt.frame(1. / 60.);
    assert_eq!(rt.state.prefs.click_percent, 36);
    let info = slider(&rt, "click-slider");
    assert_eq!(
        (info.role, info.label.as_deref()),
        ("slider", Some("Volume clic"))
    );
    let tree = format!("{:?}", rt.accessibility_json());
    assert!(tree.contains("36%"), "missing spoken value: {tree}");

    // The guide volume is unavailable while the guide is off.
    let guide = slider(&rt, "guide-slider");
    assert!(guide.disabled && !guide.focusable);
    let before = rt.state.prefs.guide_percent;
    rt.accessibility_action("guide-slider", Action::Increment, None);
    rt.frame(1. / 60.);
    assert_eq!(rt.state.prefs.guide_percent, before);
}

/// Nothing may get lost when controls move: each one is there, in the window
/// and does its job, in every language.
#[test]
fn every_control_is_reachable_in_every_language() {
    for language in Language::ALL {
        let mut state = App::default();
        state.prefs = super::Preferences {
            language,
            offset: 12.5,
            guide: true,
            pattern: 2,
            ..Default::default()
        };
        state.reset();
        let mut rt = rune::Runtime::new(state, view, (800., 960.), rune::Env::new(true, 1.));
        rt.frame(0.);
        for key in [
            "diagnostics",
            "credits",
            "language",
            "start",
            "toggle-history",
            "toggle-controls",
            "toggle-input",
            "calibrate",
            "tuner",
            "show-click",
            "show-guide",
            "score",
            "tempo-minus",
            "tempo-plus",
            "tempo-slider",
            "pattern-minus",
            "pattern-plus",
            "pattern-0",
            "pattern-4",
            "duration-minus",
            "duration-plus",
            "duration-16",
            "duration-loop",
            "offset-minus",
            "offset-plus",
            "offset-slider",
            "reset-offset",
            "click-minus",
            "click-plus",
            "click-slider",
            "guide",
            "guide-minus",
            "guide-plus",
            "guide-slider",
            "sound-minus",
            "sound-plus",
            "clean",
            "distorted",
            "sense-minus",
            "sense-plus",
            "sense-0",
            "sense-1",
            "sense-2",
            "refresh",
            "channel-minus",
            "channel-plus",
            "output",
            "source",
            "preview",
        ] {
            let (x, y) = rt.find(key).unwrap_or_else(|| panic!("{language:?} {key}"));
            assert!(
                x > 0. && x < 800. && y > 0. && y < 960.,
                "{language:?} {key} {x} {y}"
            );
        }
        let mut press = |key: &str| {
            let (x, y) = rt.find(key).unwrap();
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.02);
            rt.state.prefs.clone()
        };
        assert_eq!(press("reset-offset").offset, 0.);
        assert_eq!(press("pattern-plus").pattern, 3);
        assert_eq!(press("pattern-0").pattern, 0);
        assert_eq!(press("pattern-minus").pattern, 0);
        assert!(press("duration-plus").continuous);
        assert!(!press("duration-16").continuous);
        assert!(press("duration-loop").continuous);
        assert!(!press("sound-minus").gain);
        assert!(press("distorted").gain);
        // More sensitivity is the lower index.
        assert_eq!(press("sense-plus").sense, 0);
        assert_eq!(press("sense-minus").sense, 1);
        assert_eq!(press("sense-2").sense, 2);
        assert_eq!(press("click-plus").click_percent, 75);
        assert_eq!(press("guide-minus").guide_percent, 55);
        assert!(!press("guide").guide);
        assert_eq!(press("guide-minus").guide_percent, 55);
    }
}
