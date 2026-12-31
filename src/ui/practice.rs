//! The guided exercises: the catalogue over the main window, and the window
//! with the scrolling tablature, the fretboard and the scores.
use super::*;
use crate::exercises::{Exercise, Note, Plan, CATALOGUE};
use crate::pitch::Verdict;
use crate::preferences::Practice as Settings;
use rune::{SharedWindowSpec, Tx};

const WRONG: Color = rgb(1., 0.08, 0.2);
const WINDOW: &str = "guided";
pub const SIZE: (f32, f32) = (1000., 900.);

fn open(s: &mut App, tx: &mut Tx) {
    s.practice.catalogue = false;
    if s.practice.open {
        tx.focus_window(WINDOW);
        return;
    }
    s.practice.open = true;
    let title = format!("Plettro · {}", s.prefs.language.text(M::Guided));
    tx.open_shared_window(
        SharedWindowSpec::new(WINDOW, title, SIZE, view)
            .min_size((860., 640.))
            .poll(crate::poll)
            .on_close(|s: &mut App, _| {
                s.stop_practice();
                s.practice.open = false;
                s.sync_clock();
            }),
    );
}

fn strings(e: &Exercise) -> usize {
    let notes = e.notes();
    (0..6)
        .filter(|i| notes.iter().any(|n| n.string == *i))
        .count()
}
fn subdivision(s: &App, e: &Exercise) -> &'static str {
    PATTERNS
        .iter()
        .find(|p| p.1 == e.division)
        .map_or("", |p| s.prefs.language.text(p.0))
}
fn title(s: &App, index: usize) -> String {
    let e = &CATALOGUE[index];
    let kind = s.prefs.language.text(e.kind);
    format!("{}. {} · {kind}", index + 1, e.chord)
}
fn details(s: &App, e: &Exercise) -> String {
    let tr = |k| s.prefs.language.text(k);
    format!(
        "{} · {}: {} · {}: {}",
        subdivision(s, e),
        tr(M::Bars),
        e.bars(),
        tr(M::StringCount),
        strings(e)
    )
}
/// The first bar, small.
fn preview(e: &Exercise, w: f32) -> El {
    let gap = 9.;
    let mut tab = el().size(w, 5. * gap + 12.);
    for i in 0..6 {
        tab = tab.child(
            el().size(w, 1.)
                .absolute(0., 6. + i as f32 * gap)
                .fill(LINE),
        );
    }
    let bar = 4 * e.division;
    for (i, n) in e.notes().iter().take(bar).enumerate() {
        let x = (i as f32 + 0.5) * w / bar as f32;
        tab = tab.child(
            el().size(13., gap)
                .absolute(x - 6.5, 6.5 + n.string as f32 * gap - gap / 2.)
                .center()
                .fill(CTRL)
                .child(label(n.fret, 10., WHITE)),
        );
    }
    tab
}
pub fn catalogue(s: &App, height: f32) -> El {
    let tr = |k| s.prefs.language.text(k);
    let close = |s: &mut App| s.practice.catalogue = false;
    let mut list = col()
        .key("catalogue-list")
        .gap(6.)
        .w_full()
        .h((height - 170.).min(710.))
        .scroll(ScrollSpec::default());
    for (i, e) in CATALOGUE.iter().enumerate() {
        let chosen = i == Exercise::find(&s.prefs.practice.exercise);
        let name = title(s, i);
        list = list.child(
            line()
                .key(format!("exercise-{i}"))
                .role("button")
                .label(format!("{name}. {}", details(s, e)))
                .focusable(true)
                .w_full()
                .h(65.)
                .px(14.)
                .radius(10.)
                .fill(CTRL)
                .border(1.5, if chosen { LIME } else { CTRL })
                .child(col().gap(3.).child(label(name, 15., WHITE)).child(label(
                    details(s, e),
                    12.,
                    GRAY,
                )))
                .child(space())
                .child(preview(e, 310.))
                .on_press(move |s: &mut App, tx: &mut Tx| {
                    s.change(|s| s.choose_exercise(i));
                    open(s, tx);
                }),
        );
    }
    let name = tr(M::Guided);
    el().key("catalogue-overlay")
        .absolute(0., 0.)
        .w_full()
        .h_full()
        .center()
        .fill(Color::BLACK.alpha(0.7))
        .child(
            col()
                .key("catalogue")
                .role("dialog")
                .label(name)
                .modal(true, close)
                .w(720.)
                .padding(18.)
                .gap(12.)
                .fill(PANEL)
                .radius(18.)
                .child(
                    line()
                        .w_full()
                        .child(label(name, 21., WHITE))
                        .child(space())
                        .child(label(tr(M::ChooseExercise), 13., GRAY)),
                )
                .child(list)
                .child(line().w_full().child(space()).child(button(
                    "close-catalogue",
                    tr(M::Close),
                    false,
                    true,
                    close,
                ))),
        )
}

/// Position of the music in subdivisions. At rest the first note is on the
/// playhead, ready to be read.
fn position(s: &App) -> f64 {
    let p = &s.practice;
    if p.status == M::Ready || (p.active() && p.status != M::CountIn && p.status != M::Playing) {
        return 0.;
    }
    let end = p.take.plan.beats().map_or(f64::MAX, |n| n as f64);
    p.beat.min(end) * p.take.plan.division as f64
}
/// The position being played, if the music is going.
fn current(s: &App) -> Option<usize> {
    let pos = position(s);
    (s.practice.session.is_some() && s.practice.status == M::Playing && pos >= 0.)
        .then_some(pos as usize)
}
fn rect(x: f32, y: f32, w: f32, h: f32, c: Color) -> El {
    el().size(w, h).absolute(x, y).fill(c)
}
/// Text centered on a point.
fn mark(x: f32, y: f32, text: impl ToString, size: f32, c: Color) -> El {
    el().size(60., 20.)
        .absolute(x - 30., y - 10.)
        .center()
        .child(label(text, size, c))
}

/// Vertical layout of the tablature.
const TOP: f32 = 52.;
const GAP: f32 = 21.;
const BOTTOM: f32 = TOP + 5. * GAP;
const TAB_HEIGHT: f32 = BOTTOM + 78.;
fn tablature(s: &App, w: f32) -> El {
    let take = &s.practice.take;
    let plan: &Plan = &take.plan;
    let e = &CATALOGUE[plan.exercise];
    let div = plan.division;
    let step = (150. / div as f32).clamp(34., 90.);
    let head = (w * 0.27).round();
    let pos = position(s);
    let x = |slot: usize| head + ((slot as f64 - pos) * step as f64) as f32;
    let now = current(s);
    let limit = take.limit();

    let mut tab = el()
        .key("tablature")
        .size(w, TAB_HEIGHT)
        .fill(BG)
        .radius(10.)
        .clip_rounded(10.);
    for i in 0..6 {
        tab = tab.child(rect(
            0.,
            TOP + i as f32 * GAP - 0.5,
            w,
            1.,
            GRAY.alpha(0.55),
        ));
    }
    // Under the notes, or it would hide the one being played.
    tab = tab.child(rect(head - 13., 0., 26., TAB_HEIGHT, LIME.alpha(0.09)));

    let back = (head / step) as f64 + 2.;
    // Start from a whole beat, so that its beam is complete.
    let first = ((pos - back).max(0.) as usize) / div * div;
    let last = (pos + ((w - head) / step) as f64 + 2.).max(0.) as usize;
    let end = plan.slots();
    for slot in first..=last {
        let cx = x(slot);
        let edge = cx - step / 2.;
        if Some(slot) == end {
            tab = tab
                .child(rect(edge - 6., TOP, 1.5, 5. * GAP, WHITE))
                .child(rect(edge - 2., TOP, 5., 5. * GAP, WHITE));
            break;
        }
        let (turn, index) = plan.locate(slot);
        let start = slot == plan.start(turn);
        if slot % plan.bar() == 0 {
            let wide = if start { 3. } else { 1.5 };
            tab = tab.child(rect(edge, TOP, wide, 5. * GAP, GRAY));
        }
        if start {
            let text = format!("{} {}", s.prefs.language.text(M::Loop), turn + 1);
            tab = tab.child(label(text, 12., LIME).absolute(edge + 6., 5.));
        }
        let Some(index) = index else {
            if slot % plan.bar() == 0 {
                let middle = edge + step * plan.bar() as f32 / 2.;
                // A whole rest hangs from the fourth line.
                tab = tab
                    .child(rect(middle - 9., TOP + GAP, 18., 8., WHITE))
                    .child(mark(middle, 28., s.prefs.language.text(M::Rest), 13., GRAY));
            }
            continue;
        };
        let note = plan.notes[index];
        let played = take.mark(slot);
        let over = slot < take.closed;
        let is_now = now == Some(slot);
        let color = if played.excluded {
            GRAY
        } else if played.offset.is_finite() {
            if played.offset.abs() <= limit {
                LIME
            } else if played.offset < 0. {
                EARLY
            } else {
                LATE
            }
        } else if over {
            GRAY
        } else {
            WHITE
        };

        // Alternate picking: down on the first note of the loop.
        if index % 2 == 0 {
            tab = tab
                .child(rect(cx - 5., 34., 10., 3., GRAY))
                .child(rect(cx - 5., 34., 1.5, 9., GRAY))
                .child(rect(cx + 3.5, 34., 1.5, 9., GRAY));
        } else {
            tab = tab.child(mark(cx, 38., "V", 12., GRAY));
        }
        if e.accents && index % div == 0 {
            tab = tab.child(mark(cx, 24., ">", 13., WHITE));
        }

        let y = TOP + note.string as f32 * GAP;
        let wide = if note.fret > 9 { 26. } else { 20. };
        let (fill, ink) = if is_now { (LIME, BG) } else { (BG, color) };
        tab = tab.child(
            el().size(wide, 19.)
                .absolute(cx - wide / 2., y - 9.5)
                .radius(6.)
                .center()
                .fill(fill)
                .child(label(note.fret, 16., ink)),
        );

        // Stems and beams show the subdivision.
        let stem = BOTTOM + 14.;
        tab = tab.child(rect(cx - 0.75, stem, 1.5, 15., GRAY));
        if index % div == 0 && div > 1 {
            let width = (div - 1) as f32 * step;
            for beam in 0..if div >= 4 { 2 } else { 1 } {
                tab = tab.child(rect(
                    cx - 0.75,
                    stem + 13. - 5. * beam as f32,
                    width + 1.5,
                    3.,
                    GRAY,
                ));
            }
            if div % 3 == 0 {
                tab = tab.child(mark(cx + width / 2., stem + 25., div, 12., GRAY));
            }
        }

        let y = BOTTOM + 62.;
        if played.excluded {
            continue;
        }
        tab = match played.pitch {
            Some(Verdict::Wrong(midi)) => tab.child(mark(cx, y, e.name(midi), 13., WRONG)),
            Some(Verdict::Right) => tab.child(dot(cx, y, 3.5, LIME)),
            Some(Verdict::Unclear) => tab.child(mark(cx, y, "?", 13., GRAY)),
            None if over && played.offset.is_nan() => {
                tab.child(rect(cx - 5., y - 1., 10., 2., LATE))
            }
            None => tab,
        };
    }
    tab.child(rect(head - 0.5, 0., 1., TAB_HEIGHT, LIME.alpha(0.6)))
}

const FRETS: usize = 12;
fn fretboard(s: &App, w: f32) -> El {
    let plan: &Plan = &s.practice.take.plan;
    let e = &CATALOGUE[plan.exercise];
    let (gap, top) = (25., 16.);
    let height = top + 5. * gap + 34.;
    let nut = 46.;
    let each = (w - nut - 14.) / FRETS as f32;
    let center = |n: Note| {
        let x = if n.fret == 0 {
            nut / 2.
        } else {
            nut + (n.fret as f32 - 0.5) * each
        };
        (x, top + n.string as f32 * gap)
    };
    let mut board = el()
        .key("fretboard")
        .size(w, height)
        .fill(BG)
        .radius(10.)
        .child(
            rect(
                nut,
                top - 8.,
                each * FRETS as f32,
                5. * gap + 16.,
                rgb(0.035, 0.025, 0.018),
            )
            .radius(3.),
        );
    for fret in 0..=FRETS {
        let x = nut + fret as f32 * each;
        let wide = if fret == 0 { 4. } else { 1.5 };
        board = board.child(rect(x - wide / 2., top - 8., wide, 5. * gap + 16., GRAY));
        if fret > 0 {
            let marked = [3, 5, 7, 9, 12].contains(&fret);
            let c = if marked { WHITE } else { GRAY };
            board = board.child(mark(x - each / 2., top + 5. * gap + 22., fret, 12., c));
            if marked {
                let rows: &[f32] = if fret == 12 { &[1.5, 3.5] } else { &[2.5] };
                for row in rows {
                    board = board.child(dot(x - each / 2., top + row * gap, 4., LINE));
                }
            }
        }
    }
    for string in 0..6 {
        let thick = 1. + string as f32 * 0.4;
        let y = top + string as f32 * gap - thick / 2.;
        board = board.child(rect(8., y, w - 22., thick, GRAY.alpha(0.8)));
    }
    let name = |n: Note| {
        let name = e.name(n.midi());
        name.trim_end_matches(|c: char| c.is_ascii_digit())
            .to_owned()
    };
    let mut seen: Vec<Note> = Vec::new();
    for &n in &plan.notes {
        if seen.contains(&n) {
            continue;
        }
        seen.push(n);
        let (x, y) = center(n);
        board = board
            .child(dot(x, y, 10.5, CTRL).border(1., LINE))
            .child(mark(x, y, name(n), 11., GRAY));
    }
    let slot = current(s);
    // Show in advance where the hand goes next.
    let from = slot.map_or(0, |slot| slot + 1);
    if s.practice.session.is_some() {
        let now = slot.and_then(|slot| plan.note(slot));
        let next = (from..from + plan.bar() + 1).find_map(|i| plan.note(i));
        if let Some(n) = next.filter(|n| Some(*n) != now) {
            let (x, y) = center(n);
            board = board.child(dot(x, y, 12., Color::BLACK.alpha(0.)).border(2., LIME.alpha(0.6)));
        }
    }
    if let Some(n) = slot.and_then(|slot| plan.note(slot)) {
        // Fade within the note, so that repeated ones flash every time.
        let light = 1. - 0.75 * position(s).fract() as f32;
        let (x, y) = center(n);
        board = board
            .child(dot(x, y, 19., LIME.alpha(0.35 * light)))
            .child(dot(x, y, 13., LIME.alpha(0.3 + 0.7 * light)).key("lit"))
            .child(mark(
                x,
                y,
                name(n),
                13.,
                if light > 0.45 { BG } else { WHITE },
            ));
    }
    board
}

fn percent(v: f64) -> String {
    if v.is_finite() {
        format!("{v:.0}%")
    } else {
        "—".into()
    }
}
fn scores(s: &App) -> El {
    let lang = s.prefs.language;
    let tr = |k| lang.text(k);
    let take = &s.practice.take;
    let total = take.total();
    let big = |key: &'static str, name, value, detail: String| {
        col()
            .grow(1.)
            .gap(1.)
            .child(label(tr(name), 13., GRAY))
            .child(label(percent(value), 34., LIME).key(key))
            .child(label(detail, 12., GRAY))
    };
    let last = take.last.map(|slot| take.mark(slot).offset);
    let (value, color) = match last.filter(|d| d.is_finite()) {
        Some(d) if d.abs() <= take.limit() => (format!("{d:+.0} ms"), LIME),
        Some(d) => (format!("{d:+.0} ms"), if d < 0. { EARLY } else { LATE }),
        None => ("— ms".into(), WHITE),
    };
    let mean = if total.mean.is_finite() {
        lang.decimal(format!("{:+.1} ms", total.mean))
    } else {
        "—".into()
    };
    let turn = take.last_loop();
    let recent = |name, f: fn(&crate::exercises::Stats) -> f64| {
        line()
            .w_full()
            .child(label(tr(name), 12., GRAY))
            .child(space())
            .child(label(
                percent(turn.as_ref().map_or(f64::NAN, f)),
                17.,
                WHITE,
            ))
    };
    row()
        .w_full()
        .gap(14.)
        .child(big(
            "timing-score",
            M::Accuracy,
            total.timing(),
            format!(
                "{} / {}  ·  {} {} / {}",
                total.on_time,
                total.expected,
                tr(M::Missed),
                total.missed,
                total.extra
            ),
        ))
        .child(big(
            "pitch-score",
            M::NoteAccuracy,
            total.pitch(),
            format!(
                "{} / {}  ·  {} {}",
                total.right,
                total.judged,
                tr(M::Unclear),
                total.unclear
            ),
        ))
        .child(
            col()
                .w(170.)
                .gap(1.)
                .child(label(tr(M::Last), 13., GRAY))
                .child(label(value, 34., color))
                .child(label(format!("{}  {mean}", tr(M::Mean)), 12., GRAY)),
        )
        .child(
            col()
                .w(190.)
                .gap(4.)
                .child(label(tr(M::LastLoop), 13., GRAY))
                .child(recent(M::Count, |t| t.timing()))
                .child(recent(M::NoteAccuracy, |t| t.pitch())),
        )
}

fn settings(s: &App, w: f32) -> El {
    let lang = s.prefs.language;
    let tr = |k| lang.text(k);
    let p = &s.prefs.practice;
    let idle = !s.practice.active();
    let cw = (w - 24. - 2. * 14.) / 3.;
    let name = |key| label(tr(key), 12., GRAY);
    let within = |v: f64, min: f64, max: f64, on: bool| [on && v > min, on && v < max];
    let tempo = Cell {
        key: "guided-tempo",
        title: name(M::Tempo),
        value: format!("{} BPM", p.bpm),
        steps: within(p.bpm, 40., 200., idle),
        delta: |s, d| {
            let bpm = &mut s.prefs.practice.bpm;
            *bpm = (*bpm + d as f64).clamp(40., 200.)
        },
        range: slider(
            "guided-tempo-slider",
            tr(M::Tempo),
            cw,
            s,
            idle,
            Scale {
                min: 40.,
                max: 200.,
                unit: " BPM",
                get: |s| s.prefs.practice.bpm,
                set: |s, v| s.prefs.practice.bpm = v,
            },
        ),
    };
    let most = Settings::LOOPS as f64;
    let loops = Cell {
        key: "loops",
        title: line()
            .w_full()
            .child(name(M::Loop))
            .child(space())
            .child(chip(
                "endless",
                tr(M::Continuous),
                Some(Icon::Infinity),
                p.endless,
                idle,
                |s| s.prefs.practice.endless = !s.prefs.practice.endless,
            )),
        value: if p.endless {
            "∞".into()
        } else {
            p.loops.to_string()
        },
        steps: within(p.loops as f64, 1., most, idle && !p.endless),
        delta: |s, d| {
            let n = &mut s.prefs.practice.loops;
            *n = (*n as i32 + d).clamp(1, Settings::LOOPS as i32) as usize
        },
        range: slider(
            "loops-slider",
            tr(M::Loop),
            cw,
            s,
            idle && !p.endless,
            Scale {
                min: 1.,
                max: most,
                unit: "",
                get: |s| s.prefs.practice.loops as f64,
                set: |s, v| s.prefs.practice.loops = v as usize,
            },
        ),
    };
    let most = Settings::PAUSE as f64;
    let pause = Cell {
        key: "pause",
        title: name(M::BarRest),
        value: match p.pause {
            0 => tr(M::Never).into(),
            1 => tr(M::EveryLoop).into(),
            n => tr(M::EveryLoops).replace('#', &n.to_string()),
        },
        steps: within(p.pause as f64, 0., most, idle),
        delta: |s, d| {
            let n = &mut s.prefs.practice.pause;
            *n = (*n as i32 + d).clamp(0, Settings::PAUSE as i32) as usize
        },
        range: slider(
            "pause-slider",
            tr(M::BarRest),
            cw,
            s,
            idle,
            Scale {
                min: 0.,
                max: most,
                unit: "",
                get: |s| s.prefs.practice.pause as f64,
                set: |s, v| s.prefs.practice.pause = v as usize,
            },
        ),
    };
    let [click, guide] = volumes(s, cw);
    let melody = Cell {
        key: "melody",
        title: chip(
            "melody",
            tr(if s.prefs.melody {
                M::MelodyOn
            } else {
                M::MelodyOff
            }),
            Some(if s.prefs.melody {
                Icon::SpeakerHigh
            } else {
                Icon::SpeakerSlash
            }),
            s.prefs.melody,
            true,
            |s| s.prefs.melody = !s.prefs.melody,
        ),
        value: format!("{}%", s.prefs.melody_percent),
        steps: within(s.prefs.melody_percent as f64, 1., 100., s.prefs.melody),
        delta: |s, d| {
            let v = &mut s.prefs.melody_percent;
            *v = (*v as i32 + 5 * d).clamp(1, 100) as u32
        },
        range: slider(
            "melody-slider",
            tr(M::Melody),
            cw,
            s,
            s.prefs.melody,
            Scale {
                min: 1.,
                max: 100.,
                unit: "%",
                get: |s| s.prefs.melody_percent as f64,
                set: |s, v| s.prefs.melody_percent = v as u32,
            },
        ),
    };
    let grid = |cells: [Cell; 3]| {
        cells
            .into_iter()
            .fold(row().gap(14.), |r, cell| r.child(cell.view(cw)))
    };
    col()
        .w_full()
        .padding(12.)
        .radius(16.)
        .fill(PANEL)
        .gap(8.)
        .child(grid([tempo, loops, pause]))
        .child(grid([melody, guide, click]))
}

pub fn view(s: &App, cx: &mut Cx<App>) -> El {
    let tr = |k| s.prefs.language.text(k);
    let p = &s.practice;
    let plan: &Plan = &p.take.plan;
    let index = plan.exercise;
    let active = p.active();
    let w = (cx.window_size().0 - 40.).clamp(820., 1500.);
    let inner = w - 32.;

    let step = |key: &str, sign: &str, by: isize| {
        let to = index
            .checked_add_signed(by)
            .filter(|i| *i < CATALOGUE.len());
        button(key, sign, false, !active && to.is_some(), move |s| {
            if let Some(i) = to {
                s.choose_exercise(i)
            }
        })
    };
    let header = line()
        .w_full()
        .child(step("previous", "‹", -1))
        .child(step("next", "›", 1))
        .child(
            col()
                .gap(2.)
                .child(label(title(s, index), 21., WHITE).key("exercise-title"))
                .child(label(details(s, &CATALOGUE[index]), 13., GRAY)),
        )
        .child(space())
        .child(
            action(
                "guided-start",
                tr(if active { M::Stop } else { M::Start }),
                Some(if active { Icon::Stop } else { Icon::Play }),
                true,
                active || !s.practice_blocked(),
                |s| s.toggle_practice(),
            )
            .w(168.)
            .h(39.),
        );

    let slot = position(s).max(0.) as usize;
    let slot = plan.slots().map_or(slot, |n| slot.min(n - 1));
    let (turn, note) = plan.locate(slot);
    let of = plan.loops.map_or("∞".into(), |n| n.to_string());
    let bar = match note {
        Some(i) => format!(
            "{} {} / {}",
            tr(M::Bar),
            i / plan.bar() + 1,
            plan.notes.len() / plan.bar()
        ),
        None => tr(M::Rest).into(),
    };
    let ticking = p.session.is_some() && matches!(p.status, M::CountIn | M::Playing);
    let beat = p.beat.floor() as i64;
    let mut status = line().w_full().child(label(tr(p.status), 15., LIME));
    if ticking && p.status == M::CountIn {
        status = status.child(label(beat + 5, 15., WHITE));
    }
    status = status.child(space()).child(label(
        format!("{} {} / {of}   ·   {bar}", tr(M::Loop), turn + 1),
        14.,
        WHITE,
    ));
    let mut beats = line();
    for i in 0..4 {
        let lit = ticking && beat.rem_euclid(4) == i;
        beats = beats.child(el().size((inner - 24.) / 4., 5.).radius(3.).fill(if lit {
            LIME
        } else {
            LINE
        }));
    }
    let mut main = col()
        .w_full()
        .padding(16.)
        .radius(18.)
        .fill(PANEL)
        .gap(10.)
        .child(status)
        .child(beats)
        .child(tablature(s, inner))
        .child(fretboard(s, inner))
        .child(scores(s));
    if p.take.excluded() > 0 {
        main = main.child(label(
            format!("Xrun · {} {}", tr(M::Excluded), p.take.excluded()),
            13.,
            GRAY,
        ));
    }
    let body = col()
        .w(w)
        .gap(10.)
        .pt(14.)
        .pb(10.)
        .child(header)
        .child(main)
        .child(settings(s, w))
        .child(label(tr(M::GuidedHint), 12., GRAY).w_full().wrap());
    col()
        .key("guided-page")
        .fill(BG)
        .w_full()
        .h_full()
        .items_center()
        .scroll(ScrollSpec::default())
        .child(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    fn state(language: Language) -> App {
        let mut s = App::default();
        s.prefs = crate::Preferences {
            language,
            ..Default::default()
        };
        s.scan = None;
        s.reset();
        s.reset_practice();
        s
    }
    fn press(rt: &mut Runtime<App>, key: &str, size: (f32, f32)) {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("missing {key}"));
        assert!(
            x > 0. && x < size.0 && y > 0. && y < size.1,
            "{:?} {key} {x} {y}",
            rt.state.prefs.language
        );
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.02);
    }
    #[test]
    fn choose_from_the_catalogue() {
        for language in Language::ALL {
            let size = (800., 570.);
            let mut rt = Runtime::new(
                state(language),
                super::super::view,
                size,
                Env::new(true, 1.),
            );
            rt.frame(0.);
            press(&mut rt, "guided", size);
            assert!(rt.find("catalogue").is_some());
            press(&mut rt, "close-catalogue", size);
            assert!(rt.find("catalogue").is_none());
            press(&mut rt, "guided", size);
            press(&mut rt, "exercise-2", size);
            assert_eq!(rt.state.prefs.practice.exercise, CATALOGUE[2].id);
            assert_eq!(rt.state.practice.take.plan.exercise, 2);
            assert!(rt.state.practice.open && !rt.state.practice.catalogue);
        }
    }
    #[test]
    fn every_setting_is_reachable_in_every_language() {
        for language in Language::ALL {
            let mut rt = Runtime::new(state(language), view, SIZE, Env::new(true, 1.));
            rt.frame(0.);
            for key in [
                "guided-start",
                "tablature",
                "fretboard",
                "timing-score",
                "pitch-score",
                "click-plus",
                "guide",
                "guide-slider",
                "melody",
                "melody-slider",
            ] {
                let (x, y) = rt.find(key).unwrap_or_else(|| panic!("{language:?} {key}"));
                assert!(
                    x > 0. && x < SIZE.0 && y > 0. && y < SIZE.1,
                    "{key} {x} {y}"
                );
            }
            let mut set = |key: &str| {
                press(&mut rt, key, SIZE);
                let plan = &rt.state.practice.take.plan;
                (plan.exercise, plan.bpm, plan.loops, plan.pause)
            };
            assert_eq!(set("next"), (1, 60., Some(4), 0));
            assert_eq!(set("previous"), (0, 60., Some(4), 0));
            assert_eq!(set("previous"), (0, 60., Some(4), 0));
            assert_eq!(set("guided-tempo-plus"), (0, 61., Some(4), 0));
            assert_eq!(set("loops-plus"), (0, 61., Some(5), 0));
            assert_eq!(set("pause-plus"), (0, 61., Some(5), 1));
            assert_eq!(set("pause-plus"), (0, 61., Some(5), 2));
            assert_eq!(set("endless"), (0, 61., None, 2));
            assert_eq!(set("loops-plus"), (0, 61., None, 2));
            assert_eq!(set("endless"), (0, 61., Some(5), 2));
            // The free exercise keeps its own tempo and duration.
            assert_eq!(rt.state.prefs.bpm, 90.);
            assert!(!rt.state.prefs.continuous);
        }
    }
    #[test]
    fn the_melody_changes_while_playing_and_keeps_the_score() {
        use std::sync::atomic::Ordering::Relaxed;
        let mut s = state(Language::It);
        s.practice.session = Some(crate::audio::Session::idle(1.));
        s.practice.take.hit(0.);
        let mut rt = Runtime::new(s, view, SIZE, Env::new(true, 1.));
        rt.frame(0.);
        let mut set = |key: &str| {
            press(&mut rt, key, SIZE);
            assert_eq!(rt.state.practice.take.last, Some(0));
            let session = rt.state.practice.session.as_ref().unwrap();
            session.melody_volume.load(Relaxed)
        };
        // On from the start; the volume is locked while it is off.
        assert_eq!(set("melody-plus"), 65);
        assert_eq!(set("melody-minus"), 60);
        assert_eq!(set("melody"), 0);
        assert_eq!(set("melody-plus"), 0);
        assert_eq!(set("melody"), 60);
        // Not even after the end, when the settings are free again.
        rt.state.practice.session = None;
        press(&mut rt, "melody", SIZE);
        assert_eq!(rt.state.practice.take.last, Some(0));
    }
    #[test]
    fn the_fretboard_lights_the_note_being_played() {
        let mut s = state(Language::It);
        s.prefs.practice.exercise = "am7-scale-two-strings".into();
        s.prefs.practice.loops = 2;
        s.prefs.practice.pause = 1;
        s.reset_practice();
        s.practice.session = Some(crate::audio::Session::idle(1.));
        let plan = s.practice.take.plan.clone();
        let mut rt = Runtime::new(s, view, SIZE, Env::new(true, 1.));
        let mut lit = |beat: f64| {
            rt.state.practice.beat = beat;
            rt.state.practice.status = if beat < 0. { M::CountIn } else { M::Playing };
            rt.invalidate();
            rt.frame(0.02);
            // The application draws without transitions while it plays.
            rt.settle_all();
            rt.find("lit")
        };
        assert!(lit(-0.01).is_none());
        let spots: Vec<_> = (0..24)
            .map(|i| lit((i as f64 + 0.1) / 3.).unwrap())
            .collect();
        for (i, a) in spots.iter().enumerate() {
            for (j, b) in spots.iter().enumerate() {
                let same = plan.notes[i] == plan.notes[j];
                let near = (a.0 - b.0).abs() < 0.5 && (a.1 - b.1).abs() < 0.5;
                assert_eq!(same, near, "{i} {j}");
            }
        }
        // Higher frets are on the right, thicker strings below.
        assert!(spots[0].0 < spots[1].0 && spots[0].1 > spots[3].1);
        // Dark in the pause, then again from the first note.
        assert!(lit(8.1).is_none() && lit(11.9).is_none());
        assert_eq!(lit(12.05).unwrap(), spots[0]);
    }
    #[test]
    fn the_free_exercise_waits_for_the_guided_one() {
        let mut s = state(Language::It);
        s.practice.session = Some(crate::audio::Session::idle(1.));
        let size = (902., 900.);
        let mut rt = Runtime::new(s, super::super::view, size, Env::new(true, 1.));
        rt.frame(0.);
        for key in ["start", "guided", "tuner"] {
            press(&mut rt, key, size);
        }
        assert!(rt.state.session.is_none() && !rt.state.tuning && !rt.state.practice.catalogue);
        assert!(rt.state.practice.active());
    }
}
