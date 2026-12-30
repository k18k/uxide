//! What the settings of Windows allow to programs. They ask nobody while a program runs, except for
//! the place: that is one switch in the settings, for all programs of a user together.

use crate::module::Reply;
use crate::windows::bindings::{AppCapability, AppCapabilityAccessStatus as Status};

pub(super) fn access(ask: bool, name: String, _permissions: Vec<String>, reply: Reply<String>) {
    let capability = match name.as_str() {
        "camera" => "webcam",
        "microphone" => "microphone",
        "geolocation" => "location",
        // There is no address book that belongs to the system.
        "contacts" => return reply("restricted".to_string()),
        // Photos are files like others, and notifications have their switch in the settings.
        _ => return reply("granted".to_string()),
    };
    crate::tasks::start(async move {
        let status = async {
            let capability = AppCapability::Create(capability)?;
            let status = capability.CheckAccess()?;
            if ask && status == Status::UserPromptRequired {
                return capability.RequestAccessAsync()?.await;
            }
            Ok::<_, windows_core::Error>(status)
        };
        reply(
            match status.await {
                Ok(Status::DeniedByUser) => "denied",
                Ok(Status::DeniedBySystem) => "restricted",
                Ok(Status::UserPromptRequired) => "unknown",
                // A version of Windows without such a switch lets every program do it.
                _ => "granted",
            }
            .to_string(),
        );
    });
}
