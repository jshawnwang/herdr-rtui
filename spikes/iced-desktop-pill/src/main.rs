use iced::widget::{button, column, row, text};

#[derive(Debug, Clone)]
enum Message { Observe, Stop }

fn update(state: &mut u32, message: Message) {
    match message { Message::Observe => *state += 1, Message::Stop => *state = 0 }
}

fn view(state: &u32) -> iced::Element<'_, Message> {
    column![
        text(format!("● Desktop · watching · ws4 · {state}")),
        text("target: example · 你好"),
        row![
            button("Observe").on_press(Message::Observe),
            button("Stop").on_press(Message::Stop),
        ].spacing(8),
    ].spacing(8).padding(12).into()
}

fn main() -> iced::Result {
    iced::application(u32::default, update, view)
        .window_size((320.0, 120.0))
        .run()
}
