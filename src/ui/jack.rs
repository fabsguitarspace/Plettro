use super::*;
fn status_label(s: &App) -> El {
    let key = if s.save_error {
        M::SaveError
    } else if s.jack_scan.is_some() {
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
pub(super) fn routing_panel(s: &App, width: f32, height: f32) -> El {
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
                    s.jack_scan.is_none(),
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
        let ports = &r.ports[s.routing_outputs as usize];
        body = body.child(signal_path(s, r, w));
        let count =
            (((height - if small { 404. } else { 320. }) / 39.).floor() as usize).clamp(4, 20);
        let pages = ports.len().div_ceil(count).max(1);
        let page = s.page.min(pages - 1);
        let tabs = line()
            .child(button(
                "inputs",
                tr(M::Input),
                !s.routing_outputs,
                true,
                |s| {
                    s.routing_outputs = false;
                    s.page = 0;
                },
            ))
            .child(button(
                "outputs",
                tr(M::Outputs),
                s.routing_outputs,
                true,
                |s| {
                    s.routing_outputs = true;
                    s.page = 0;
                },
            ));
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
            } else if s.routing_outputs {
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
        for i in if s.routing_outputs { 1..3 } else { 0..1 } {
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
pub(super) fn input_panel(s: &App, w: f32, enabled: bool) -> El {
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
                .child(button("routing", "Routing", false, enabled, |s| {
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
            prefs: crate::Preferences {
                jack: true,
                ..Default::default()
            },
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
        rt.state.preview_input();
        assert!(rt.state.preview.take().is_some());
        rt.state.tuning = true;
        rt.state.preview_input();
        assert!(rt.state.preview.take().is_some());
        rt.state.tuning = false;
        rt.state.begin_calibration();
        assert!(rt.state.cal.stream.is_some());
        let route = rt.state.router.as_ref().unwrap().route();
        assert_eq!(rt.state.trace.timing.route.get(), Some(&route));
        rt.state.cal = Default::default();
        rt.state.toggle();
        assert!(rt.state.session.is_some());
        for _ in 0..100 {
            if rt.state.trace.clicks.load(Relaxed) > 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(rt.state.trace.clicks.load(Relaxed) > 0);
        assert!(rt.state.trace.report().contains("JACK"));
        rt.state.toggle();
        assert!(rt.state.session.is_none());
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
