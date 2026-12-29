use std::time::Duration;

use uxide::rpc;

#[rpc::root]
#[derive(Clone)]
pub struct App {
    pub password: String,
    pub numbers: rpc::Topic<u32>,
}

impl App {
    /// Sends the next number twenty times a second.
    pub fn start() -> App {
        let numbers = rpc::Topic::new();
        let sender = numbers.clone();
        std::thread::spawn(move || {
            for number in 0..=u32::MAX {
                sender.send(number);
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        App { password: only_server::password(), numbers }
    }
}

pub struct Session {
    pub user: String,
    pub numbers: rpc::Topic<u32>,
}

#[rpc::middleware]
async fn session(app: App, request: &rpc::Request) -> rpc::Result<Session> {
    match request.bearer() {
        Some(user) if user != std::hint::black_box("MARK-middleware") => {
            Ok(Session { user: user.to_string(), numbers: app.numbers })
        }
        _ => Err(rpc::Refusal::new(401, "Sign in first").into()),
    }
}
