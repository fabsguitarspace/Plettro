use super::{App, Relaxed, PATTERNS};
use crate::i18n::{Language, Message as M};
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
    let b = el()
        .key(key.to_string())
        .role("button")
        .label(title.to_owned())
        .focusable(enabled)
        .center()
        .h(31.)
        .px(11.)
        .radius(8.)
        .fill(if selected { LIME } else { CTRL })
        .child(label(title, 13., if selected { BG } else { WHITE }));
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
fn slider(key: &str, w: f32, value: f32, enabled: bool, set: fn(&mut App, f32)) -> El {
    let x = value * (w - 12.);
    let track = el()
        .key(key.to_owned())
        .role("slider")
        .label(key.to_owned())
        .size(w, 28.)
        .child(el().size(w, 5.).absolute(0., 12.).radius(3.).fill(LINE))
        .child(
            el().size(x + 6., 5.)
                .absolute(0., 12.)
                .radius(3.)
                .fill(LIME),
        )
        .child(el().size(12., 12.).absolute(x, 8.5).radius(6.).fill(WHITE));
    if enabled {
        track.on_drag(move |s: &mut App, d: &mut Drag, tx| {
            tx.instant();
            s.change(|s| set(s, ((d.x - 6.) / (w - 12.)).clamp(0., 1.)))
        })
    } else {
        track.opacity(0.45)
    }
}
fn status_label(s: &App) -> El {
    let key = if s.save_error {
        M::SaveError
    } else if s.scan.is_some() {
        M::Scanning
    } else if s.router.is_none() {
        M::JackOffline
    } else if s.route_error
        || s.router
            .as_ref()
            .is_some_and(|r| r.devices.catalogue.failed)
    {
        M::RouteError
    } else if s
        .router
        .as_ref()
        .is_some_and(|r| r.devices.catalogue.pending)
    {
        M::Scanning
    } else {
        s.status
    };
    label(
        s.prefs.language.text(key),
        14.,
        if matches!(
            key,
            M::SaveError | M::JackOffline | M::RouteError | M::AudioError
        ) {
            LATE
        } else {
            LIME
        },
    )
}
fn jack_info(s: &App) -> String {
    s.router
        .as_ref()
        .map(|r| format!("JACK   ·   {} Hz   ·   {} fr", r.rate, r.buffer))
        .unwrap_or_else(|| "JACK   ·   —".into())
}
fn signal_path(s: &App, r: &crate::routing::Router, w: f32) -> El {
    let compact = w < 560.;
    let width = if compact { w } else { (w - 160.) / 2. };
    let node = |i: usize| {
        let links = &r.links[i];
        let value = if links.is_empty() {
            s.prefs.language.text(M::Unlinked).to_owned()
        } else {
            r.summary(i)
        };
        line()
            .w(width)
            .h(31.)
            .px(10.)
            .radius(8.)
            .fill(CTRL)
            .child(
                label(
                    ["IN", "L", "R"][i],
                    13.,
                    if links.is_empty() { GRAY } else { LIME },
                )
                .w(24.),
            )
            .child(label(value, 13., WHITE).w(width - 56.).truncate_fade())
    };
    let outputs = col().gap(4.).child(node(1)).child(node(2));
    if compact {
        return col().gap(4.).child(node(0)).child(outputs);
    }
    line()
        .child(node(0))
        .child(
            el().w(136.).h(66.).center().radius(10.).fill(PANEL).child(
                col()
                    .items_center()
                    .gap(6.)
                    .child(label("→   Plettro", 15., LIME))
                    .child(label(
                        format!("{}   →", s.prefs.language.text(M::Click)),
                        13.,
                        WHITE,
                    )),
            ),
        )
        .child(outputs)
}
fn routing_panel(s: &App, width: f32, height: f32) -> El {
    let tr = |key| s.prefs.language.text(key);
    let w = (width - 32.).min(940.);
    let small = w < 560.;
    let mut body = col()
        .w(w)
        .gap(8.)
        .pt(16.)
        .pb(16.)
        .child(
            line()
                .child(label("Routing", 22., LIME))
                .child(space())
                .child(button(
                    "refresh",
                    tr(M::Refresh),
                    false,
                    s.scan.is_none(),
                    App::refresh,
                ))
                .child(button("close-routing", tr(M::Close), false, true, |s| {
                    s.routing = false;
                    s.route_error = false;
                })),
        )
        .child(
            line()
                .h(32.)
                .child(label(jack_info(s), 13., GRAY))
                .child(space()),
        )
        .child(line().h(36.).child(status_label(s)));
    if let Some(r) = &s.router {
        let ports = &r.ports[s.outputs as usize];
        body = body.child(signal_path(s, r, w));
        let count =
            (((height - if small { 404. } else { 320. }) / 39.).floor() as usize).clamp(4, 20);
        let pages = ports.len().div_ceil(count).max(1);
        let page = s.page.min(pages - 1);
        let tabs = line()
            .child(button("inputs", tr(M::Input), !s.outputs, true, |s| {
                s.outputs = false;
                s.page = 0;
            }))
            .child(button("outputs", tr(M::Output), s.outputs, true, |s| {
                s.outputs = true;
                s.page = 0;
            }));
        let nav = if small {
            body = body.child(tabs);
            line()
        } else {
            tabs.child(space())
        };
        body = body.child(
            nav.child(button("previous", "‹", false, page > 0, move |s| {
                s.page = page - 1
            }))
            .child(label(format!("{} / {}", page + 1, pages), 13., WHITE))
            .child(button("next", "›", false, page + 1 < pages, move |s| {
                s.page = page + 1
            })),
        );
        for group in ports.iter().skip(page * count).take(count) {
            let peer = &group[0];
            let mut name = r.devices.catalogue.label(peer);
            let mut actions = Vec::new();
            if let [left, right] = group.as_slice() {
                let other = r.devices.catalogue.label(right);
                let detail = other
                    .rsplit_once(" · ")
                    .map_or(other.as_str(), |(_, ch)| ch);
                name.push_str(&format!("–{detail}"));
                actions.push(("Stereo", vec![(1, left.clone()), (2, right.clone())]));
                // Keep pre-existing reversed or duplicated routes removable.
                for (i, port) in [(2, left), (1, right)] {
                    if r.links[i].contains(port) || s.prefs.links[i].contains(port) {
                        actions.push((if i == 1 { "L↔" } else { "R↔" }, vec![(i, port.clone())]));
                    }
                }
            } else if s.outputs {
                actions.push(("L", vec![(1, peer.clone())]));
                actions.push(("R", vec![(2, peer.clone())]));
            } else {
                actions.push(("IN", vec![(0, peer.clone())]));
            }
            let width = if actions.len() == 1 { 104. } else { 68. };
            let mut row = line()
                .key(format!("port-{peer}"))
                .w_full()
                .h(31.)
                .radius(8.)
                .fill(PANEL)
                .px(6.)
                .child(
                    label(&name, 13., WHITE)
                        .w(w - 20. - actions.len() as f32 * (width + 8.))
                        .truncate_fade(),
                )
                .child(space());
            for (caption, routes) in actions {
                let linked = routes.iter().all(|(i, p)| r.links[*i].contains(p));
                let on = routes.iter().all(|(i, p)| {
                    r.links[*i].contains(p)
                        || (!r.available(*i, p) && s.prefs.links[*i].contains(p))
                });
                let partial = routes.iter().any(|(i, p)| r.links[*i].contains(p));
                let symbol = if linked {
                    "✓"
                } else if on {
                    "…"
                } else if partial {
                    "±"
                } else {
                    "+"
                };
                let title = format!("{caption} {symbol}");
                let key = format!("route-{}-{}", routes[0].1, routes[0].0);
                row = row.child(
                    button(&key, &title, on, true, move |s| s.connect(&routes, !on))
                        .w(width)
                        .label(format!("{name} {title}")),
                );
            }
            body = body.child(row);
        }
        let mut legend = if small { col().gap(4.) } else { line() };
        for i in if s.outputs { 1..3 } else { 0..1 } {
            let n = r.links[i].len();
            legend = legend.child(label(
                format!(
                    "●  {}  ·  {}",
                    crate::routing::LOCAL[i],
                    if n == 0 {
                        tr(M::Unlinked).to_string()
                    } else {
                        n.to_string()
                    }
                ),
                12.,
                if n > 0 { LIME } else { GRAY },
            ));
        }
        body = body.child(legend);
    }
    col()
        .key("routing-panel")
        .w_full()
        .h_full()
        .fill(BG)
        .items_center()
        .scroll(ScrollSpec::default())
        .child(body)
}
fn input_panel(s: &App, w: f32, enabled: bool) -> El {
    let lang = s.prefs.language;
    let tr = |key| lang.text(key);
    let p = &s.prefs;
    let input = s
        .router
        .as_ref()
        .map(|r| r.summary(0))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| tr(M::Unlinked).into());
    let panel = col()
        .w_full()
        .gap(10.)
        .padding(16.)
        .radius(16.)
        .fill(PANEL)
        .child(
            line()
                .child(button("routing", "Routing", false, true, |s| {
                    s.languages = false;
                    s.routing = true;
                    s.page = 0;
                }))
                .child(label(tr(M::Input), 13., GRAY))
                .child(label(input, 13., WHITE).w(w - 465.).truncate_fade())
                .child(space())
                .child(label(jack_info(s), 13., GRAY)),
        );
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
    let mut settings = line().child(label(tr(M::Sound), 13., GRAY));
    for (name, gain) in [(tr(M::Clean), false), (tr(M::Distorted), true)] {
        settings = settings.child(button(
            if gain { "distorted" } else { "clean" },
            name,
            gain == p.gain,
            enabled,
            move |s| s.prefs.gain = gain,
        ))
    }
    settings = settings
        .child(space())
        .child(label(tr(M::Sensitivity), 13., GRAY));
    for (i, name) in [tr(M::High), tr(M::Medium), tr(M::Low)]
        .into_iter()
        .enumerate()
    {
        settings = settings.child(button(
            &format!("sense-{i}"),
            name,
            p.sense == i,
            enabled,
            move |s| s.prefs.sense = i,
        ));
    }
    panel
        .child(
            line()
                .child(
                    button(
                        "preview",
                        if test { tr(M::StopTest) } else { tr(M::Test) },
                        test,
                        enabled && s.router.is_some(),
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
                .child(label(volume, 13., if on && clip { LATE } else { WHITE })),
        )
        .child(settings)
}
fn controls(s: &App, enabled: bool) -> El {
    let lang = s.prefs.language;
    let tr = |key| lang.text(key);
    let p = &s.prefs;
    let mut patterns = line().child(label(tr(M::Subdivision), 13., GRAY));
    for (i, (name, _)) in PATTERNS.iter().enumerate() {
        patterns = patterns.child(button(
            &format!("pattern-{i}"),
            tr(*name),
            i == p.pattern,
            enabled,
            move |s| s.prefs.pattern = i,
        ));
    }
    col()
        .gap(9.)
        .w_full()
        .padding(16.)
        .radius(16.)
        .fill(PANEL)
        .child(patterns.child(space()).child(label(
            format!("{} {}", 4 * PATTERNS[p.pattern].1, tr(M::PerBar)),
            12.,
            GRAY,
        )))
        .child(
            line()
                .child(label(tr(M::Tempo), 13., GRAY))
                .child(stepper(
                    "tempo",
                    format!("{} BPM", p.bpm),
                    enabled,
                    |s, d| s.prefs.bpm = (s.prefs.bpm + d as f64).clamp(40., 200.),
                ))
                .child(slider(
                    "BPM",
                    135.,
                    (p.bpm as f32 - 40.) / 160.,
                    enabled,
                    |s, v| s.prefs.bpm = (40. + 160. * v).round() as f64,
                ))
                .child(space())
                .child(label(tr(M::Offset), 13., GRAY))
                .child(stepper(
                    "offset",
                    format!("{} ms", p.offset),
                    enabled,
                    |s, d| s.prefs.offset = (s.prefs.offset + d as f64).clamp(-200., 500.),
                ))
                .child(slider(
                    tr(M::Offset),
                    105.,
                    (p.offset as f32 + 200.) / 700.,
                    enabled,
                    |s, v| s.prefs.offset = (700. * v - 200.).round() as f64,
                )),
        )
        .child(
            line()
                .child(label(tr(M::ClickVolume), 13., GRAY))
                .child(slider(
                    tr(M::Click),
                    150.,
                    p.click_percent as f32 / 100.,
                    true,
                    |s, v| s.prefs.click_percent = (100. * v).round() as u32,
                ))
                .child(label(format!("{}%", p.click_percent), 13., WHITE))
                .child(space())
                .child(
                    button(
                        "guide",
                        if p.guide {
                            tr(M::GuideOn)
                        } else {
                            tr(M::GuideOff)
                        },
                        p.guide,
                        true,
                        |s| s.prefs.guide = !s.prefs.guide,
                    )
                    .w(155.),
                )
                .child(slider(
                    tr(M::Guide),
                    145.,
                    (p.guide_percent - 1) as f32 / 99.,
                    p.guide,
                    |s, v| s.prefs.guide_percent = 1 + (99. * v).round() as u32,
                ))
                .child(label(format!("{}%", p.guide_percent), 13., WHITE).w(42.)),
        )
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
    let playing = s.session.is_some() && (-4. ..64.).contains(&s.beat);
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
        );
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
            .child(label(detail, 13., GRAY).absolute(w - 94., y - 8.))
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
fn results(s: &App, width: f32) -> El {
    let lang = s.prefs.language;
    let tr = |key| lang.text(key);
    let w = width - 40.;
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
    let mut status = line().h(36.).child(status_label(s)).child(space());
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
            format!(
                "{} {} / 16",
                tr(M::Bar),
                ((s.beat / 4.).floor() as i32 + 1).clamp(0, 16)
            ),
            14.,
            GRAY,
        ));
    }
    let mut beats = line();
    for i in 0..4 {
        let lit = s.session.is_some()
            && (-4. ..64.).contains(&s.beat)
            && (s.beat.floor() as i32).rem_euclid(4) == i;
        beats = beats.child(el().size((w - 24.) / 4., 5.).radius(3.).fill(if lit {
            LIME
        } else {
            LINE
        }));
    }
    let mut scale = el().size(w, 48.).child(
        el().size(w * limit / range, 48.)
            .absolute(w * (1. - limit / range) / 2., 0.)
            .fill(LIME.alpha(0.10))
            .radius(5.),
    );
    for i in 0..=20 {
        let h = if i % 5 == 0 { 34. } else { 14. };
        scale = scale.child(
            el().size(1., h)
                .absolute((w - 1.) * i as f32 / 20., 24. - h / 2.)
                .fill(if i == 10 { LIME } else { LINE }),
        );
    }
    if d.is_finite() {
        let x = (w / 2. * (1. + d / range)).clamp(7., w - 7.);
        scale = scale.child(
            el().size(16., 16.)
                .radius(8.)
                .fill(color(d))
                .absolute(x - 8., 16.),
        )
    }
    let mut chart = el()
        .size(w, 70.)
        .fill(BG)
        .radius(7.)
        .child(
            el().size(w, 62. * limit / range)
                .absolute(0., 35. - 31. * limit / range)
                .fill(LIME.alpha(0.08)),
        )
        .child(el().size(w, 1.).fill(LINE).absolute(0., 35.));
    for i in 1..16 {
        chart = chart.child(
            el().size(1., 70.)
                .fill(CTRL)
                .absolute(w * i as f32 / 16., 0.),
        );
    }
    let progress = if s.done {
        1.
    } else {
        ((s.beat - s.prefs.offset * s.prefs.bpm / 60000.) / 64.).clamp(0., 1.) as f32
    };
    for (i, &hit) in s.engine.notes.iter().enumerate() {
        let f = (i as f32 + 0.5) / s.engine.notes.len() as f32;
        if hit.is_finite() {
            chart = chart.child(
                el().size(5., 5.)
                    .radius(2.5)
                    .absolute(
                        f * w - 2.5,
                        32.5 - 30. * (hit as f32 / range).clamp(-1., 1.),
                    )
                    .fill(color(hit as f32)),
            );
        } else if f < progress {
            chart = chart.child(el().size(1.5, 9.).absolute(f * w, 31.).fill(LATE));
        }
    }
    if s.session.is_some() {
        chart = chart.child(el().size(1., 70.).absolute(w * progress, 0.).fill(WHITE))
    }
    let [score, good, missing, extra, mean] = s.engine.result();
    let mut stats = line().justify_between();
    for (i, (name, value)) in [
        (tr(M::Accuracy), format!("{score}%")),
        (tr(M::OnTime), format!("{good} / {}", s.engine.notes.len())),
        (tr(M::Missed), format!("{missing} / {extra}")),
        (
            tr(M::Mean),
            if mean.is_finite() {
                lang.decimal(format!("{mean:+.1} ms"))
            } else {
                "—".into()
            },
        ),
    ]
    .into_iter()
    .enumerate()
    {
        stats = stats.child(col().gap(4.).child(label(name, 13., GRAY)).child(label(
            if s.done { &value } else { "—" },
            23.,
            if i == 0 { LIME } else { WHITE },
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
    col()
        .w_full()
        .padding(20.)
        .radius(18.)
        .fill(PANEL)
        .gap(6.)
        .child(status)
        .child(beats)
        .child(oscillators(s, w))
        .child(
            col()
                .items_center()
                .w_full()
                .child(label(value, 34., tint))
                .child(label(hint, 13., GRAY)),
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
        )
        .child(
            line()
                .pt(5.)
                .child(label(tr(M::History), 15., WHITE))
                .child(label(format!("{}  {}", tr(M::Count), s.count), 13., GRAY))
                .child(space())
                .child(label(tr(M::Above), 12., GRAY)),
        )
        .child(chart)
        .child(stats)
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
                .child(label(format!("Plettro  ·  {title}"), 14., GRAY))
                .child(label("Fabrizio's Guitar Space", 23., WHITE))
                .child(
                    button(
                        "youtube",
                        "YouTube  ·  @fabsguitarspace  ↗",
                        true,
                        true,
                        |_| {
                            if let Err(err) = std::process::Command::new("xdg-open")
                                .arg("https://www.youtube.com/@fabsguitarspace")
                                .status()
                            {
                                eprintln!("YouTube: {err}");
                            }
                        },
                    )
                    .h(38.),
                )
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
    let lang = s.prefs.language;
    let tr = |key| lang.text(key);
    if s.routing {
        let (w, h) = cx.window_size();
        return routing_panel(s, w, h);
    }
    let w = (cx.window_size().0 - 48.).clamp(752., 1060.);
    let active = s.session.is_some();
    let ready = s.scan.is_none();
    let mut body = col().w(w).gap(10.).pt(25.).pb(14.).child(
        line()
            .child(el().key("logo").size(36., 36.).pixels(&s.logo))
            .child(label("Plettro", 27., LIME))
            .child(if w >= 900. {
                label(tr(M::Title), 14., GRAY)
            } else {
                el()
            })
            .child(space())
            .child(button(
                "credits",
                tr(M::Credits),
                false,
                !active && ready,
                |s| {
                    s.languages = false;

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
                button(
                    "start",
                    if active { tr(M::Stop) } else { tr(M::Start) },
                    true,
                    ready && s.router.is_some(),
                    |s| s.toggle(),
                )
                .w(168.)
                .h(31.),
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
        .child(input_panel(s, w, !active && ready))
        .child(controls(s, !active && ready))
        .child(results(s, w));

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
    if s.credits {
        root.child(credits_dialog(s))
    } else {
        root
    }
}

#[test]
fn rune_controls_update_exercise_and_levels() {
    use rune::{Env, Runtime};
    let mut state = App {
        prefs: Default::default(),
        ..Default::default()
    };
    state.reset();
    let mut rt = Runtime::new(
        state,
        view,
        (800., 780.),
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
        "Clic",
        "clean",
        "sense-0",
        "offset-minus",
        "routing",
    ] {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
        assert!((0. ..800.).contains(&x) && (0. ..780.).contains(&y));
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
    assert!(rt.state.routing);
}

#[test]
fn independent_visual_switches() {
    use rune::{Env, Runtime};
    let mut state = App {
        prefs: Default::default(),
        ..Default::default()
    };
    state.prefs.guide = true;
    state.reset();
    let mut rt = Runtime::new(
        state,
        view,
        (800., 780.),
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
    let mut state = App {
        prefs: Default::default(),
        ..Default::default()
    };
    state.reset();
    state.status = M::Results;
    state.done = true;
    state.engine.hit(5.);
    let mut rt = Runtime::new(
        state,
        view,
        (800., 780.),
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
            "routing",
        ] {
            let (x, y) = rt.find(key).unwrap();
            assert!(
                (0. ..800.).contains(&x) && (0. ..780.).contains(&y),
                "{lang:?} {key}"
            );
        }
    }
}

#[test]
fn credits_open_and_close() {
    use rune::{Env, Runtime};
    let mut rt = Runtime::new(
        App::default(),
        view,
        (800., 780.),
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
    }
}

#[test]
#[ignore = "requires an isolated JACK dummy server"]
fn jack_routing_matrix() {
    use crate::routing::Router;
    use rune::{Env, Runtime};
    assert!(std::env::var("JACK_DEFAULT_SERVER")
        .unwrap()
        .starts_with("plettro_test_"));
    let _other_client = Router::open(Default::default()).unwrap();
    for size in [(902., 862.), (390., 720.)] {
        let state = App {
            prefs: Default::default(),
            router: Some(Router::open(Default::default()).unwrap()),
            routing: true,
            ..Default::default()
        };
        let mut rt = Runtime::new(
            state,
            view,
            size,
            Env {
                system_dark: true,
                scale: 1.,
            },
        );
        rt.frame(0.);
        let mut time = 0.;
        let mut press = |rt: &mut Runtime<App>, key: &str| {
            let (x, y) = rt.find(key).unwrap_or_else(|| panic!("{key}"));
            assert!(x > 0. && x < size.0 && y > 0. && y < size.1);
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            time += 0.1;
            rt.frame(time);
        };
        for key in [
            "route-system:capture_1-0",
            "outputs",
            "route-system:playback_1-1",
        ] {
            press(&mut rt, key);
        }
        let saved = rt.state.prefs.links.clone();
        assert_eq!(
            saved,
            [
                vec!["system:capture_1".to_string()],
                vec!["system:playback_1".into()],
                vec!["system:playback_2".into()]
            ]
        );
        assert_eq!(rt.state.router.as_ref().unwrap().links, saved);
        press(&mut rt, "route-system:playback_1-1");
        assert!(rt.state.router.as_ref().unwrap().links[1..]
            .iter()
            .all(Vec::is_empty));
        assert!(rt.state.prefs.links[1..].iter().all(Vec::is_empty));
        assert!(rt.find("route-system:playback_2-2").is_none());
        drop(rt);
        let mut router = Router::open(saved.clone()).unwrap();
        assert_eq!(router.links, saved);
        router.set(0, &saved[0][0], false).unwrap();
        router.restore(&saved);
        assert!(router.links[0].is_empty());
    }
}
