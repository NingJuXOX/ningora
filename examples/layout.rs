//! Layout showcase: wrap_row, auto_grid, scroll_area, and a 10,000-row virtual_list.
//! Builds with `--no-default-features`.
use ningora::prelude::*;

#[derive(Default)]
struct State {
    selected_row: Option<usize>,
    clicks: usize,
}

#[derive(Clone)]
enum Msg {
    SelectRow(usize),
    Ping,
}

fn view(state: &State) -> View<Msg> {
    let tags = [
        "Rust",
        "Direct2D",
        "DirectWrite",
        "Fluent",
        "Windows",
        "IME",
        "UIA",
    ];
    let status = state.selected_row.map_or_else(
        || "No row selected".to_owned(),
        |i| format!("Selected row #{i}"),
    );
    col![
        View::title("Layout & Virtual List"),
        View::wrap_row()
            .gap(8.0)
            .row_gap(6.0)
            .children(tags.iter().map(|tag| View::badge(*tag, BadgeTone::Accent))),
        View::auto_grid(150.0)
            .gap(10.0)
            .row_gap(10.0)
            .child(View::card(View::text(status).key("status")))
            .child(View::card(
                View::button(format!("Clicks: {}", state.clicks), Msg::Ping).key("ping")
            )),
        View::scroll_area(
            col![
                View::caption("Local scroll_area keeps independent scroll state"),
                View::text("Line 1"),
                View::text("Line 2"),
                View::text("Line 3"),
                View::text("Line 4"),
            ]
            .gap(6.0)
            .padding(10.0),
        )
        .height(72.0)
        .key("notes"),
        View::caption("10,000 virtualized rows:"),
        View::virtual_list(10_000, 34.0, |i| {
            View::button(format!("Item #{i}"), Msg::SelectRow(i))
                .key(format!("row-{i}"))
                .height(34.0)
        })
        .grow(1.0)
        .key("items"),
    ]
    .padding(20.0)
    .gap(12.0)
}

fn update(state: &mut State, msg: Msg) {
    match msg {
        Msg::SelectRow(i) => state.selected_row = Some(i),
        Msg::Ping => state.clicks += 1,
    }
}

fn app() -> BoxedApp<State, Msg> {
    App::new("Ningora Layout", State::default())
        .size(560, 520)
        .view(view)
        .update(update)
        .boxed()
}

fn main() -> ningora::Result<()> {
    app().run()
}

#[test]
fn layout_example_interacts_without_a_window() -> ningora::Result<()> {
    let mut app = app().test();
    app.click("ping")?;
    assert_eq!(app.state().clicks, 1);
    app.click("row-0")?;
    assert_eq!(app.state().selected_row, Some(0));
    app.resize(360, 480);
    assert!(app
        .snapshot()
        .issues
        .iter()
        .all(|i| i.kind != ningora::debug::IssueKind::DuplicateKey));
    Ok(())
}
