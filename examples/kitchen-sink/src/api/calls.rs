//! Carries what two devices have to tell each other before a call. They find each other by a number that
//! people choose; the sound and the picture do not come along here.

use uxide::rpc;
use uxv::Uxv;

#[rpc::server]
use super::context::App;

#[derive(Debug, Clone, PartialEq, Uxv)]
pub struct Note {
    #[uxv(min = 1000, max = 999999)]
    pub room: u32,
    /// Made up by the device at its start, so that it does not hear itself.
    #[uxv(max = 40)]
    pub from: String,
    /// A `CallSignal` as JSON.
    #[uxv(max = 60000)]
    pub signal: String,
}

#[rpc::mutation]
pub async fn send(app: App, note: Note) -> rpc::Result<()> {
    app.notes.send(note);
    Ok(())
}

#[rpc::subscription]
pub async fn heard(app: App, room: u32, me: String) -> rpc::Result<rpc::Feed<Note>> {
    Ok(app.notes.feed_of(move |note| note.room == room && note.from != me))
}
