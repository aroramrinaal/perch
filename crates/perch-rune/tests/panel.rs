//! Drive the real Metal surface without ordering the window onto the desktop.
#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;
    use perch::{FloatingPanel, Input, PanelStyle, PointerButton, Rect};
    use perch_rune::RunePanel;
    use rune::{App, AppSpec, Color, el};

    let _app = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
    let panel = FloatingPanel::new(PanelStyle::default()).unwrap();
    panel.show_under(Rect::new(-1e9, -1e9, 28.0, 22.0));
    assert!(!panel.is_shown());
    let surface = panel.surface();
    let spec = AppSpec::new(
        "probe",
        (340., 420.),
        || 0u32,
        |count: &u32, _| {
            el().key("button")
                .w_full()
                .h_full()
                .fill(if *count == 0 {
                    Color::BLACK
                } else {
                    Color::WHITE
                })
                .on_press(|count: &mut u32| *count += 1)
        },
    );
    let ui = RunePanel::attach(surface, App::new(spec)).unwrap();
    surface.send(Input::Resized {
        width: 340.,
        height: 420.,
        scale: 2.,
    });
    surface.send(Input::Shown);
    surface.send(Input::Frame);
    assert_eq!(ui.frames_drawn(), 1);
    let (x, y) = (60., 40.);
    let button = PointerButton::Primary;
    surface.send(Input::PointerMoved { x, y });
    surface.send(Input::PointerDown {
        x,
        y,
        button,
        clicks: 1,
    });
    surface.send(Input::PointerUp { x, y, button });
    surface.send(Input::Frame);
    assert_eq!(ui.read(|count| *count), 1);
    assert_eq!(ui.frames_drawn(), 2);

    surface.send(Input::Hidden);
    ui.update(|count, _| *count = 0);
    surface.send(Input::Frame);
    assert_eq!(ui.frames_drawn(), 2);
    surface.send(Input::Resized {
        width: 300.,
        height: 200.,
        scale: 2.,
    });
    surface.send(Input::Shown);
    surface.send(Input::Frame);
    assert_eq!(ui.frames_drawn(), 3);
    drop(ui);
    surface.send(Input::Frame);
    println!("Panel lifecycle, rendering and pointer forwarding passed");
}
