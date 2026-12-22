use ningora::prelude::*;

#[derive(Clone)]
enum Msg {
    Add,
    Reset,
}

fn main() -> ningora::Result<()> {
    App::new("计数器", 0)
        .size(400, 280)
        .view(|count| {
            View::center(
                col![
                    View::title(format!("计数：{count}")),
                    row![
                        View::primary_button("增加", Msg::Add),
                        View::button("重置", Msg::Reset),
                    ]
                    .gap(10.0),
                ]
                .gap(20.0),
            )
        })
        .update(|count, msg| match msg {
            Msg::Add => *count += 1,
            Msg::Reset => *count = 0,
        })
        .run()
}
