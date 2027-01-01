# perch

A living menu bar item and a floating panel for macOS apps written in Rust.

An ordinary menu bar item is an image and a title. This one is drawn with Core Animation layers
inside the menu bar's own button, so it can be a mark in a pill with words beside it, in the
app's own colours on a light bar and on a dark one, easing from one state to the next. Under it
hangs a panel of glass that any GPU renderer can draw into.

| Crate | What it is |
|---|---|
| [`perch`](crates/perch) | The item, the panel and the two together. AppKit through [`objc2`](https://github.com/madsmtm/objc2), and nothing else. |
| [`perch-rune`](crates/perch-rune) | [Rune](https://github.com/anomalyco/rune) drawing in the panel. |

macOS only. On other systems `perch` builds and is empty.

## The item

```rust
use perch::{Ink, Look, Mark, MarkPart, Path, Rgb, StatusItem, Style};

let cyan = Ink::Own { on_dark: Rgb(0x4fc1d9), on_light: Rgb(0x0c7a94) };
let mark = Mark::new(18.0, 18.0)
    .part(MarkPart::new(Path::new().circle(9.0, 9.0, 8.0), Ink::Bar))
    .part(MarkPart::new(Path::new().circle(9.0, 9.0, 3.0), cyan).breathe(0.35, 1.6));

let item = StatusItem::new(Style::default(), Look::new(mark.clone()))?;
item.show(Look::new(mark).words("Notes").stop().keep_width());
item.on_click(|click| println!("{click:?}"));
```

A [`Look`](crates/perch/src/look.rs) is plain data: a mark in parts, each with an ink and
perhaps a motion, and beside it words or a sign, a pill around both, and a square that stops.
The item draws the difference between one look and the next and is as wide as the look needs.

- **It costs nothing at rest.** Layers are composed and animated by the system. A breathing mark
  runs no code in the app, and an item that shows nothing new does nothing.
- **It follows the bar.** `Ink::Bar` is the menu bar's own text colour. An ink of the app's own
  has one colour for a dark bar and one for a light one, and changes with the wallpaper.
- **It keeps its neighbours still.** While one look that says `keep_width` follows another, the
  item only grows.
- **It never flickers.** [`Pacer`](crates/perch/src/pace.rs) holds back a state that may be over
  in a moment and lets an ending stay for one, by rules the app gives as a `Mood`.
- **It makes do without room.** Where macOS leaves the item out, as beside a notch, it drops its
  words for a sign until it rests again.
- **It tells clicks apart:** on the square or elsewhere, left or right.

For a second item that signals unread work, create a separate `StatusItem::black_pill(style, look)`.
It keeps a black background with light foreground ink even on a light menu bar. Its label is
available to VoiceOver without a hover tooltip. Keep it alive while there is work to review
and drop it when the last notification goes away.

## The panel

```rust
use perch::{FloatingPanel, MenuBarApp, PanelStyle};

let panel = FloatingPanel::new(PanelStyle::default())?;
let app = MenuBarApp::new(item, panel);
```

The panel hangs under the item, centred on it and wholly on its screen. It takes the keys
without bringing the app to the front, and goes away at a click outside it, at Escape, and when
another window is turned to. Behind its content is Liquid Glass where macOS has it and a blur
where it doesn't.

What is in the panel is not this crate's business. A [`Surface`](crates/perch/src/mac/surface.rs)
hands out a `CAMetalLayer` to draw into, every pointer and key event as an
[`Input`](crates/perch/src/input.rs), and a frame when one is due: with the display while
something moves, and never otherwise.

## Rune in the panel

```rust
use perch_rune::RunePanel;

let rune = RunePanel::attach(app.panel().surface(), rune::App::new(spec))?;
rune.update(|state, _| state.rows = rows);
```

An ordinary Rune app with a state of its own. `perch-rune` pins the Rune commit it is built
against; an app that uses Rune itself pins the same one.

## Examples

```sh
cargo run -p living-icon
```

```sh
cargo run -p rune-panel
```

`living-icon` goes through an item's states by itself. `rune-panel` opens a Rune panel under an
item. In both, a right click on the item quits.

## Threads

Everything here is for the main thread, and says so with an error instead of a crash.
`perch::on_main` brings work there from any other, and a surface's `waker` may be called from
anywhere.

### Native dismissal

For a panel using `Material::Clear`, `panel.add_dismiss_button("Dismiss", callback)` places
a native × over the upper-left corner of the renderer. Leave the first 24 points of that
corner clear for the hit target. The control uses a round `NSGlassEffectView` on macOS 26+
and a visual effect view on older systems. The callback decides whether to hide the panel
or clear its contents. If installation returns false, the renderer can draw its own control.
