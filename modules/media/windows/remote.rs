//! What is playing, for the system and the keys of a keyboard or a headset.

use std::cell::RefCell;

use windows_core::Interface;

use super::{act, film};
use crate::module::{Cancel, Reply};
use crate::windows::bindings::{
    IMediaPlayer2, ISystemMediaTransportControls, MediaPlaybackStatus, MediaPlaybackType,
    SystemMediaTransportControlsButton,
};
use crate::windows::from_afar;

thread_local! {
    /// The buttons that an app has a function for.
    static BUTTONS: RefCell<Vec<(u64, String, Reply<()>)>> = const { RefCell::new(Vec::new()) };
}

/// What Windows shows for a player.
fn shown(id: u64) -> Option<ISystemMediaTransportControls> {
    let film = film(id)?;
    film.player.cast::<IMediaPlayer2>().and_then(|player| player.SystemMediaTransportControls()?.cast()).ok()
}

pub(in super::super) fn show(id: u64, title: String, artist: String, reply: Reply<()>) {
    if let Some(shown) = shown(id) {
        // Without it the music plays all the same.
        let _ = begin(id, &shown, &title, &artist);
        tell(id);
    }
    reply(());
}

fn begin(id: u64, shown: &ISystemMediaTransportControls, title: &str, artist: &str) -> windows_core::Result<()> {
    if !shown.IsEnabled()? || !shown.IsPlayEnabled()? {
        let press = from_afar(move |button| press(id, button));
        let pressed = shown.ButtonPressed(move |_, button| {
            if let Some(button) = button.as_ref().and_then(|button| button.Button().ok()) {
                press(button);
            }
        })?;
        // It goes with the player.
        pressed.into_token();
    }
    shown.SetIsEnabled(true)?;
    shown.SetIsPlayEnabled(true)?;
    shown.SetIsPauseEnabled(true)?;
    let about = shown.DisplayUpdater()?;
    about.SetType(MediaPlaybackType::Music)?;
    let music = about.MusicProperties()?;
    music.SetTitle(title)?;
    music.SetArtist(artist)?;
    about.Update()
}

pub(in super::super) fn button(id: u64, name: String, reply: Reply<()>) -> Cancel {
    BUTTONS.with_borrow_mut(|buttons| buttons.push((id, name.clone(), reply)));
    tell(id);
    Box::new(move || {
        let _ = BUTTONS
            .try_with(|buttons| buttons.borrow_mut().retain(|(own, own_name, _)| (*own, own_name) != (id, &name)));
    })
}

fn has(id: u64, name: &str) -> bool {
    BUTTONS.with_borrow(|buttons| buttons.iter().any(|(own, own_name, _)| *own == id && own_name == name))
}

/// Tells Windows how the player is, if it is one that Windows shows.
pub(super) fn tell(id: u64) {
    let (Some(film), Some(shown)) = (film(id), shown(id).filter(|shown| shown.IsPlayEnabled().unwrap_or(false))) else {
        return;
    };
    let status = match film.told.borrow().0 {
        "playing" => MediaPlaybackStatus::Playing,
        "paused" => MediaPlaybackStatus::Paused,
        "ended" => MediaPlaybackStatus::Stopped,
        _ => MediaPlaybackStatus::Changing,
    };
    if shown.PlaybackStatus().is_ok_and(|told| told != status) {
        let _ = shown.SetPlaybackStatus(status);
    }
    let (next, previous) = (has(id, "next"), has(id, "previous"));
    if shown.IsNextEnabled().is_ok_and(|told| told != next) {
        let _ = shown.SetIsNextEnabled(next);
    }
    if shown.IsPreviousEnabled().is_ok_and(|told| told != previous) {
        let _ = shown.SetIsPreviousEnabled(previous);
    }
}

fn press(id: u64, button: SystemMediaTransportControlsButton) {
    let run = |what: &str| act(id, what.to_string(), 0.0, std::rc::Rc::new(|()| {}));
    let name = match button {
        SystemMediaTransportControlsButton::Play => return run("play"),
        SystemMediaTransportControlsButton::Pause => return run("pause"),
        SystemMediaTransportControlsButton::Next => "next",
        SystemMediaTransportControlsButton::Previous => "previous",
        _ => return,
    };
    let wanted: Vec<_> = BUTTONS.with_borrow(|buttons| {
        let own = buttons.iter().filter(|(own, own_name, _)| *own == id && own_name == name);
        own.map(|(_, _, reply)| reply.clone()).collect()
    });
    wanted.iter().for_each(|reply| reply(()));
}
