//! Questions and messages in front of the app.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

use windows_core::Interface;

use super::bindings::{
    ContentControl, ContentDialog, ContentDialogButton, ContentDialogResult, FrameworkElement, Grid,
    HorizontalAlignment, ProgressRing, TextBlock, TextWrapping, UIElement,
};
use super::{base, did, shown, soon};
use crate::language::words;
use crate::platform::{Confirmed, Dialog, guard};
use crate::reactive::untrack;

struct Question {
    /// For whoever takes it back.
    id: u64,
    title: String,
    message: String,
    action: String,
    /// Nothing for a message that can only be closed.
    cancel: Option<String>,
    destructive: bool,
    /// Something to choose in it, below the message.
    content: Option<UIElement>,
    /// Gets whether the user has agreed.
    answered: Option<Answered>,
}

type Answered = Box<dyn FnOnce(bool)>;

thread_local! {
    /// WinUI shows one at a time, so the others wait.
    static WAITING: RefCell<VecDeque<Question>> = const { RefCell::new(VecDeque::new()) };
    static OPEN: RefCell<Option<(u64, ContentDialog, Option<Answered>)>> = const { RefCell::new(None) };
    static LAST: Cell<u64> = const { Cell::new(0) };
    /// Whether the window can show some already.
    static IS_READY: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn ask(dialog: &Dialog, confirmed: Option<Confirmed>) {
    let words = untrack(words);
    add(Question {
        id: next_id(),
        title: dialog.title.clone(),
        message: dialog.message.clone(),
        action: dialog.action.clone().unwrap_or(words.ok),
        cancel: confirmed.is_some().then(|| dialog.cancel.clone().unwrap_or(words.cancel)),
        destructive: dialog.destructive,
        content: None,
        answered: confirmed.map(|run| -> Answered {
            Box::new(move |agrees| {
                if agrees {
                    run();
                }
            })
        }),
    });
}

/// Shows something to choose, with a button to take it and one to leave it. `done` hears which.
pub(crate) fn ask_for(content: UIElement, done: impl FnOnce(bool) + 'static) {
    let words = untrack(words);
    add(Question {
        id: next_id(),
        title: String::new(),
        message: String::new(),
        action: words.ok,
        cancel: Some(words.cancel),
        destructive: false,
        content: Some(content),
        answered: Some(Box::new(done)),
    });
}

/// Waits for something outside of the window, or shows `content` with nothing but a button to leave
/// it. `left` hears of that button, and not of [`take_back`].
pub(crate) fn wait(content: Option<UIElement>, left: impl FnOnce() + 'static) -> u64 {
    let id = next_id();
    add(Question {
        id,
        title: String::new(),
        message: String::new(),
        action: untrack(words).cancel,
        cancel: None,
        destructive: false,
        content: Some(content.unwrap_or_else(|| base(&did(ProgressRing::new())))),
        answered: Some(Box::new(|_| left())),
    });
    id
}

/// Closes what [`wait`] has opened. One that is closed already is no harm.
pub(crate) fn take_back(id: u64) {
    WAITING.with_borrow_mut(|waiting| waiting.retain(|question| question.id != id));
    let open = OPEN.with_borrow_mut(|open| {
        let (_, dialog, answered) = open.as_mut().filter(|(own, ..)| *own == id)?;
        Some((dialog.clone(), answered.take()))
    });
    if let Some((dialog, _)) = open {
        did(dialog.Hide());
    }
}

fn next_id() -> u64 {
    LAST.set(LAST.get() + 1);
    LAST.get()
}

pub(super) fn error(message: &str) {
    // For whoever looks there, and for when no window can say it any more.
    eprintln!("uxide: {message}");
    add(Question {
        id: next_id(),
        title: "Something went wrong".to_string(),
        message: message.to_string(),
        action: untrack(words).ok,
        cancel: None,
        destructive: false,
        content: None,
        answered: None,
    });
}

fn add(question: Question) {
    WAITING.with_borrow_mut(|waiting| waiting.push_back(question));
    soon(show_next);
}

/// The window is there.
pub(super) fn begin() {
    IS_READY.set(true);
    show_next();
}

/// The window is gone.
pub(super) fn end() {
    IS_READY.set(false);
    drop((WAITING.take(), OPEN.take()));
}

fn show_next() {
    let Some(shown) = shown().filter(|_| IS_READY.get() && OPEN.with_borrow(Option::is_none)) else { return };
    let Some(question) = WAITING.with_borrow_mut(VecDeque::pop_front) else { return };
    if let Err(error) = show(&shown.root, question) {
        // Not as a panic: that would ask for the next dialog.
        eprintln!("uxide: a dialog could not be shown: {error}");
        OPEN.take();
        soon(show_next);
    }
}

fn show(root: &Grid, question: Question) -> windows_core::Result<()> {
    let line = |text: &str| {
        let line = TextBlock::new()?;
        line.SetTextWrapping(TextWrapping::Wrap)?;
        line.SetText(text)?;
        Ok::<_, windows_core::Error>(line)
    };
    let dialog = ContentDialog::new()?;
    dialog.cast::<UIElement>()?.SetXamlRoot(&root.cast::<UIElement>()?.XamlRoot()?)?;
    // It stands beside the root, not in it.
    let (view, root) = (dialog.cast::<FrameworkElement>()?, root.cast::<FrameworkElement>()?);
    view.SetRequestedTheme(root.ActualTheme()?)?;
    view.SetFlowDirection(root.FlowDirection()?)?;
    if !question.title.is_empty() {
        dialog.SetTitle(&line(&question.title)?)?;
    }
    let inside = dialog.cast::<ContentControl>()?;
    match &question.content {
        Some(content) => {
            content.cast::<FrameworkElement>()?.SetHorizontalAlignment(HorizontalAlignment::Center)?;
            inside.SetContent(content)?;
        }
        None => inside.SetContent(&line(&question.message)?)?,
    }
    match &question.cancel {
        Some(cancel) => {
            dialog.SetPrimaryButtonText(&question.action)?;
            dialog.SetCloseButtonText(cancel)?;
            // The return key must not delete anything by accident.
            let usual = if question.destructive { ContentDialogButton::Close } else { ContentDialogButton::Primary };
            dialog.SetDefaultButton(usual)?;
        }
        None => {
            dialog.SetCloseButtonText(&question.action)?;
            dialog.SetDefaultButton(ContentDialogButton::Close)?;
        }
    }
    dialog
        .Closed(|_, closed| {
            let Some((.., answered)) = OPEN.take() else { return };
            guard(|| {
                let result = did(closed.ok().and_then(|closed| closed.Result()));
                if let Some(answered) = answered {
                    answered(result == ContentDialogResult::Primary);
                }
            });
            // WinUI is not done with this one yet.
            soon(show_next);
        })?
        .into_token();
    OPEN.set(Some((question.id, dialog.clone(), question.answered)));
    // `Closed` has the answer.
    dialog.ShowAsync()?;
    Ok(())
}

/// The title and the message of the dialog in front, for tests.
pub(super) fn open_one() -> Option<(String, String)> {
    let dialog = OPEN.with_borrow(|open| open.as_ref().map(|(_, dialog, _)| dialog.clone()))?;
    let read = |what: windows_core::Result<windows_core::IInspectable>| {
        let line = what.and_then(|line| line.cast::<TextBlock>());
        line.and_then(|line| line.Text()).unwrap_or_default()
    };
    Some((read(dialog.Title()), read(base::<ContentControl>(&dialog).Content())))
}

/// Closes the dialog in front as its second button does, for tests.
pub(super) fn close_one() {
    let dialog = OPEN.with_borrow(|open| open.as_ref().map(|(_, dialog, _)| dialog.clone()));
    if let Some(dialog) = dialog {
        did(dialog.Hide());
    }
}
