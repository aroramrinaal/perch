//! A menu bar item with a panel of glass under it, and a small Rune app in the panel: three rows
//! to pick from and a counter. A right click on the item quits.
//!
//! ```sh
//! cargo run -p rune-panel
//! ```

use perch::{
    FloatingPanel, Ink, Look, Mark, MarkPart, MenuBarApp, PanelStyle, Path, StatusItem, Style,
};
use perch_rune::RunePanel;
use rune::tok::{self, radius, space, type_};
use rune::{App, AppSpec, Cx, El, Tx, col, row, text};

const ROWS: [(&str, &str); 3] = [
    ("Fix tray click", "Waiting for you"),
    ("Session finder", "Working"),
    ("Update docs", "Finished 5m ago"),
];

struct Panel {
    picked: usize,
    presses: u32,
}

fn line(index: usize, picked: bool, t: tok::Theme) -> El {
    let (title, status) = ROWS[index];
    col()
        .key(format!("row-{index}"))
        .role("button")
        .label(title)
        .w_full()
        .px(space::S3)
        .py(space::S2)
        .radius(radius::MD)
        .fill(if picked {
            t.card
        } else {
            rune::Color::TRANSPARENT
        })
        .hover_fill(t.card)
        .on_press(move |s: &mut Panel, _: &mut Tx| {
            s.picked = index;
            s.presses += 1;
        })
        .child(text(title).font(type_::LABEL).color(t.text))
        .child(text(status).font(type_::BODY).color(t.text_secondary))
}

fn view(s: &Panel, cx: &mut Cx<Panel>) -> El {
    let t = tok::theme(cx.system_dark());
    let mut rows = col().key("rows").w_full().gap(space::S1);
    for index in 0..ROWS.len() {
        rows = rows.child(line(index, s.picked == index, t));
    }
    col()
        .key("panel")
        .w_full()
        .h_full()
        .px(space::S3)
        .py(space::S3)
        .gap(space::S3)
        .child(
            text("Sessions")
                .key("title")
                .font(type_::TITLE)
                .color(t.text),
        )
        .child(rows)
        .child(
            row().key("foot").w_full().child(
                text(format!(
                    "{} picked, {} presses",
                    ROWS[s.picked].0, s.presses
                ))
                .key("count")
                .font(type_::BODY)
                .color(t.text_secondary),
            ),
        )
}

fn mark() -> Mark {
    let letters = ["#...#", "##.##", "#.#.#", "#...#", "#...#"];
    Mark::new(5.0, 5.0).part(MarkPart::new(
        Path::new().dots(&letters, '#', 1.0, 0.44),
        Ink::Bar,
    ))
}

fn main() {
    let mut kept = None;
    let ran = perch::run_in_menu_bar(|| {
        let item = StatusItem::new(Style::default(), Look::new(mark()).says("Rune panel"))
            .expect("the menu bar takes an item");
        let style = PanelStyle {
            size: (320.0, 300.0),
            material: match std::env::var("PERCH_MATERIAL").as_deref() {
                Ok("clear") => perch::Material::Clear,
                Ok("popover") => perch::Material::Popover,
                Ok("hud") => perch::Material::Hud,
                _ => perch::Material::Glass,
            },
            fade: if std::env::var_os("PERCH_NO_FADE").is_some() {
                0.0
            } else {
                0.12
            },
            ..PanelStyle::default()
        };
        let panel = FloatingPanel::new(style).expect("a panel");
        let spec = AppSpec::new(
            "Panel",
            (320.0, 300.0),
            || Panel {
                picked: 0,
                presses: 0,
            },
            view,
        );
        let rune = RunePanel::attach(panel.surface(), App::new(spec)).expect("Rune in the panel");
        let app = MenuBarApp::new(item, panel);
        app.on_secondary(|_| perch::quit());
        app.on_toggle(|open| println!("panel open: {open}"));
        app.on_close(|why| println!("panel closed: {why:?}"));
        println!(
            "panel window: {} at {:?}",
            app.panel().window_number(),
            app.panel().rect()
        );
        let app = std::rc::Rc::new(app);
        // `--open` opens the panel by itself, once the item has its place in the menu bar.
        let opener = std::rc::Rc::clone(&app);
        let open = std::env::args().any(|arg| arg == "--open").then(|| {
            perch::after(0.5, move || {
                opener.open();
                println!(
                    "item at {:?}, panel at {:?}",
                    opener.item().rect(),
                    opener.panel().rect()
                );
            })
        });
        let rune = std::rc::Rc::new(rune);
        let counted = std::rc::Rc::clone(&rune);
        // `--poke` presses the second row as a pointer would, and says what came of it.
        let surface = app.panel().surface().clone();
        let poke = std::env::args().any(|arg| arg == "--poke").then(|| {
            let press = perch::after(1.5, move || {
                let (x, y) = (60.0, 118.0);
                let button = perch::PointerButton::Primary;
                surface.send(perch::Input::PointerMoved { x, y });
                surface.send(perch::Input::PointerDown {
                    x,
                    y,
                    button,
                    clicks: 1,
                });
                surface.send(perch::Input::PointerUp { x, y, button });
            });
            let say = perch::after(2.5, move || {
                let (picked, presses) = counted.read(|s| (s.picked, s.presses));
                println!(
                    "picked row {picked} after {presses} press, {} frames",
                    counted.frames_drawn()
                );
            });
            (press, say)
        });
        kept = Some((app, rune, poke, open));
    });
    if let Err(error) = ran {
        eprintln!("rune-panel: {error}");
    }
    drop(kept);
}
