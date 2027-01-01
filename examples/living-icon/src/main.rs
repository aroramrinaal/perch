//! An item that goes through a day's work by itself: at rest, at work on one thing and another,
//! waiting for an answer, and done. A click on the square goes back to rest; a right click quits.
//!
//! ```sh
//! cargo run -p living-icon
//! ```

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use perch::{Button, Ink, Look, Mark, MarkPart, Part, Path, Rgb, Sign, StatusItem, Style};

const LETTERS: [&str; 11] = [
    "#...#..###.",
    "##.##.#...#",
    "#.#.#.#....",
    "#...#.#...#",
    "#...#..###.",
    "...........",
    ".###.......",
    "#...#......",
    "#####......",
    "#...#......",
    "#...#.ooooo",
];

const CYAN: Ink = Ink::Own {
    on_dark: Rgb(0x4fc1d9),
    on_light: Rgb(0x0c7a94),
};
const AMBER: Ink = Ink::Own {
    on_dark: Rgb(0xf0b85c),
    on_light: Rgb(0xa86808),
};
const GREEN: Ink = Ink::Own {
    on_dark: Rgb(0x6ac88c),
    on_light: Rgb(0x1a7f48),
};

/// The letters in the bar's colour, and the cursor under them in `cursor`.
fn mark(cursor: Ink, breathes: bool) -> Mark {
    let dots = |on| Path::new().dots(&LETTERS, on, 1.0, 0.44);
    let cursor = MarkPart::new(dots('o'), cursor);
    Mark::new(11.0, 11.0)
        .part(MarkPart::new(dots('#'), Ink::Bar))
        .part(if breathes {
            cursor.breathe(0.35, 1.6)
        } else {
            cursor
        })
}

fn looks() -> Vec<(f64, Look)> {
    let working = |name: &str| {
        Look::new(mark(CYAN, true))
            .words(name)
            .stop()
            .keep_width()
            .says(format!("Working in {name}. Click the square to stop."))
    };
    vec![
        (2.5, Look::new(mark(Ink::Bar, false)).says("Resting")),
        (2.5, working("Session finder")),
        (2.5, working("Docs")),
        (2.5, working("2 working")),
        (
            3.0,
            Look::new(mark(AMBER, false))
                .words("Waiting for you")
                .says("Waiting for you"),
        ),
        (
            1.6,
            Look::new(mark(GREEN, false)).sign(Sign::Check).says("Done"),
        ),
    ]
}

fn main() {
    let item = Rc::new(RefCell::new(None::<StatusItem>));
    let step = Rc::new(Cell::new(0));
    let timer = Rc::new(RefCell::new(None));

    fn next(
        item: &Rc<RefCell<Option<StatusItem>>>,
        step: &Rc<Cell<usize>>,
        timer: &Rc<RefCell<Option<perch::Timer>>>,
    ) {
        let looks = looks();
        let (seconds, look) = looks[step.get() % looks.len()].clone();
        step.set(step.get() + 1);
        if let Some(item) = &*item.borrow() {
            item.show(look);
        }
        let (item, step, again) = (Rc::clone(item), Rc::clone(step), Rc::clone(timer));
        *timer.borrow_mut() = Some(perch::after(seconds, move || next(&item, &step, &again)));
    }

    let (held, at, ticking) = (Rc::clone(&item), Rc::clone(&step), Rc::clone(&timer));
    let ran = perch::run_in_menu_bar(move || {
        let made = StatusItem::new(Style::default(), Look::new(mark(Ink::Bar, false)))
            .expect("the menu bar takes an item");
        let (back, restart, clock) = (Rc::clone(&held), Rc::clone(&at), Rc::clone(&ticking));
        made.on_click(move |click| {
            println!("click: {click:?}");
            match (click.button, click.part) {
                (Button::Right, _) => perch::quit(),
                (_, Part::Stop) => {
                    restart.set(0);
                    next(&back, &restart, &clock);
                }
                _ => {}
            }
        });
        *held.borrow_mut() = Some(made);
        next(&held, &at, &ticking);
    });
    if let Err(error) = ran {
        eprintln!("living-icon: {error}");
    }
}
