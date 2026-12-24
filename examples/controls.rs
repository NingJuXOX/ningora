//! Small utility demo showcasing Phase 2 declarative controls and overlays.
use ningora::prelude::*;

#[derive(Clone)]
enum Msg {
    ToggleAll,
    PickMode(usize),
    ToggleDropdown,
    PickFormat(usize),
    OpenModal,
    CloseModal,
    Rename(String),
}

struct State {
    all: CheckMark,
    mode: usize,
    dropdown_open: bool,
    format: usize,
    modal_open: bool,
    output_name: String,
}

impl Default for State {
    fn default() -> Self {
        Self {
            all: CheckMark::Mixed,
            mode: 1,
            dropdown_open: false,
            format: 0,
            modal_open: false,
            output_name: "report".to_owned(),
        }
    }
}

const MODES: [&str; 3] = ["Compact", "Balanced", "Detailed"];
const FORMATS: [&str; 3] = ["JSON", "CSV", "Markdown"];

fn view(state: &State) -> View<Msg> {
    let base = col![
        row![
            View::title("Export Utility"),
            View::spacer(),
            View::badge(FORMATS[state.format], BadgeTone::Accent).key("format-badge"),
        ]
        .align_items(Align::Center),
        View::card(
            col![
                View::checkbox_mark(state.all, "Include optional metadata", Msg::ToggleAll)
                    .key("meta")
                    .tooltip("Cycles Off / On / Mixed"),
                View::radio_group(
                    state.mode,
                    MODES
                        .iter()
                        .enumerate()
                        .map(|(i, label)| (*label, Msg::PickMode(i))),
                ),
                View::setting_row(
                    "Format",
                    "Floating dropdown does not shift rows below",
                    View::dropdown(
                        state.format,
                        state.dropdown_open,
                        Msg::ToggleDropdown,
                        FORMATS
                            .iter()
                            .enumerate()
                            .map(|(i, label)| (*label, Msg::PickFormat(i))),
                    )
                    .key("format")
                    .width(160.0),
                ),
            ]
            .gap(12.0),
        ),
        row![
            View::primary_button("Rename output...", Msg::OpenModal)
                .key("rename")
                .tooltip("Opens a reactive modal dialog"),
            View::text(format!("Output: {}", state.output_name)).key("output"),
        ]
        .gap(12.0)
        .align_items(Align::Center),
    ]
    .padding(24.0)
    .gap(16.0);

    base.with_modal(
        state.modal_open,
        Msg::CloseModal,
        col![
            View::title("Rename output"),
            View::text_input(&state.output_name, "File name", Msg::Rename).key("name-input"),
            row![
                View::spacer(),
                View::primary_button("Done", Msg::CloseModal).key("done"),
            ],
        ]
        .padding(20.0)
        .gap(12.0),
    )
}

fn update(state: &mut State, msg: Msg) {
    match msg {
        Msg::ToggleAll => {
            state.all = match state.all {
                CheckMark::Off => CheckMark::On,
                CheckMark::On => CheckMark::Mixed,
                CheckMark::Mixed => CheckMark::Off,
            };
        }
        Msg::PickMode(i) => state.mode = i,
        Msg::ToggleDropdown => state.dropdown_open = !state.dropdown_open,
        Msg::PickFormat(i) => {
            state.format = i;
            state.dropdown_open = false;
        }
        Msg::OpenModal => state.modal_open = true,
        Msg::CloseModal => state.modal_open = false,
        Msg::Rename(name) => state.output_name = name,
    }
}

fn app() -> BoxedApp<State, Msg> {
    App::new("Ningora Controls", State::default())
        .size(560, 420)
        .view(view)
        .update(update)
        .boxed()
}

fn main() -> ningora::Result<()> {
    app().run()
}

#[test]
fn controls_and_overlays_work_end_to_end() -> ningora::Result<()> {
    let mut app = app().test();
    app.click("meta")?;
    assert_eq!(app.state().all, CheckMark::Off);
    app.click("format")?;
    assert!(app.state().dropdown_open);
    app.click("rename").ok(); // Blocked by dropdown click-outside dismiss
    assert!(!app.state().dropdown_open);
    assert!(!app.state().modal_open);
    app.click("rename")?;
    assert!(app.state().modal_open);
    app.type_text("name-input", "-v2")?;
    app.click("done")?;
    assert!(!app.state().modal_open);
    assert_eq!(app.state().output_name, "report-v2");
    Ok(())
}
