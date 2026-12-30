//! Windows Hello: a face, a finger, or the PIN in place of them.

use windows_core::{HSTRING, factory};
use windows_future::IAsyncOperation;

use crate::module::Reply;
use crate::windows::bindings::{
    IUserConsentVerifierInterop, UserConsentVerificationResult, UserConsentVerifier, UserConsentVerifierAvailability,
};

pub(super) fn available(reply: Reply<bool>) {
    crate::tasks::start(async move {
        let found = async { UserConsentVerifier::CheckAvailabilityAsync()?.await };
        reply(found.await == Ok(UserConsentVerifierAvailability::Available));
    });
}

/// Windows has a way to the PIN in its own dialog, so there is no button for another one.
pub(super) fn unlock(reason: String, _other_way: String, reply: Reply<bool>) {
    crate::tasks::start(async move {
        reply(ask(&reason).await == Ok(UserConsentVerificationResult::Verified));
    });
}

/// Windows Hello always has a PIN beside the face and the finger.
pub(super) fn has_code(reply: Reply<bool>) {
    available(reply);
}

pub(super) fn unlock_with_code(reason: String, reply: Reply<bool>) {
    unlock(reason, String::new(), reply);
}

async fn ask(reason: &str) -> windows_core::Result<UserConsentVerificationResult> {
    let asker = factory::<UserConsentVerifier, IUserConsentVerifierInterop>()?;
    let window = crate::windows::window_handle().unwrap_or(std::ptr::null_mut());
    // SAFETY: the window is there for as long as the app, and the answer has the type that the
    // description of this function names.
    let answer: IAsyncOperation<UserConsentVerificationResult> =
        unsafe { asker.RequestVerificationForWindowAsync(window, &HSTRING::from(reason))? };
    answer.await
}
