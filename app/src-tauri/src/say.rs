//! A sentence a person can read for each error of the link.

use open_eno::error::Error;

/// The sentence for `error`.
pub fn say(error: &Error) -> String {
    match error {
        Error::NoHeadset => "No paired enophone was found. Pair the headset in System Settings, \
                             Bluetooth, then try again."
            .to_string(),
        Error::SeveralHeadsets(names) => format!(
            "Several enophones are paired ({}). Choose one.",
            names.join(", ")
        ),
        Error::NotReady(_) => "The headset is in pairing mode. Switch it off, switch it on \
                               normally and connect again."
            .to_string(),
        Error::OpenError(message) => format!("The headset could not be opened: {message}."),
        Error::NoData => "The headset was opened but sent nothing for 5 seconds. Switch it off \
                          and on, then connect again."
            .to_string(),
        Error::Disconnected(reason) => {
            format!("The connection to the headset was lost: {reason}.")
        }
        Error::Closed(message) => format!("{message}."),
    }
}
