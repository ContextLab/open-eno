//! Rules that choose what to open: which RFCOMM channel and which paired
//! headset. Pure functions with no Bluetooth calls, so they are tested on
//! every platform.

use crate::error::Error;

/// The channel used when the headset lists no `SPP Dev` record.
const DEFAULT_CHANNEL: u8 = 1;
/// The control channel observed on the headset; never opened.
const CONTROL_CHANNEL: u8 = 2;
const DATA_SERVICE_NAME: &str = "SPP Dev";

/// One service record of a headset, as far as channel selection needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceRecord {
    pub name: String,
    pub rfcomm_channel: Option<u8>,
}

/// A paired headset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeadsetInfo {
    pub name: String,
    pub address: String,
    pub connected: bool,
}

/// The channel of the record named `SPP Dev` if the list has one, else 1.
///
/// Fails with [`Error::OpenError`] if that channel is 2 or equals the channel
/// of any record whose name contains `GAIA` (case-insensitive). Records
/// without an RFCOMM channel are ignored.
pub fn select_channel(records: &[ServiceRecord]) -> Result<u8, Error> {
    let channel = records
        .iter()
        .filter(|r| r.name.trim() == DATA_SERVICE_NAME)
        .find_map(|r| r.rfcomm_channel)
        .unwrap_or(DEFAULT_CHANNEL);
    if channel == CONTROL_CHANNEL {
        return Err(Error::OpenError(format!(
            "the {DATA_SERVICE_NAME} record names channel {channel}, the control channel; refusing to open it"
        )));
    }
    let gaia = records
        .iter()
        .find(|r| r.name.to_lowercase().contains("gaia") && r.rfcomm_channel == Some(channel));
    if let Some(g) = gaia {
        return Err(Error::OpenError(format!(
            "channel {channel} also belongs to the GAIA service {:?}; refusing to open it",
            g.name
        )));
    }
    Ok(channel)
}

/// True for names that start with "enophone", case-insensitive.
pub fn is_enophone_name(name: &str) -> bool {
    name.get(..8)
        .is_some_and(|p| p.eq_ignore_ascii_case("enophone"))
}

/// Turn `AA:0B:...` or `AA-0b-...` into lowercase, `-` separated form.
/// Fails with [`Error::OpenError`] on anything that is not six hex pairs.
pub fn normalize_address(address: &str) -> Result<String, Error> {
    let parts: Vec<&str> = address.trim().split([':', '-']).collect();
    let ok = parts.len() == 6
        && parts
            .iter()
            .all(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_hexdigit()));
    if !ok {
        return Err(Error::OpenError(format!(
            "{address:?} is not a Bluetooth address of six hex pairs"
        )));
    }
    Ok(parts.join("-").to_lowercase())
}

/// Choose the headset to open.
///
/// With `wanted = Some(address)`, the headset with that address (connected or
/// not), or an error. With `None`, the only connected enophone; an error
/// listing names and addresses if none or several are connected.
pub fn choose_headset(found: &[HeadsetInfo], wanted: Option<&str>) -> Result<HeadsetInfo, Error> {
    if let Some(w) = wanted {
        let w = normalize_address(w)?;
        return found
            .iter()
            .find(|h| normalize_address(&h.address).is_ok_and(|a| a == w))
            .cloned()
            .ok_or_else(|| Error::OpenError(format!("no paired enophone with address {w}")));
    }
    let connected: Vec<&HeadsetInfo> = found.iter().filter(|h| h.connected).collect();
    let list = |hs: &[&HeadsetInfo]| {
        hs.iter()
            .map(|h| format!("{} ({})", h.name, h.address))
            .collect::<Vec<_>>()
            .join(", ")
    };
    match connected.as_slice() {
        [one] => Ok((*one).clone()),
        [] => {
            let all: Vec<&HeadsetInfo> = found.iter().collect();
            Err(Error::OpenError(format!(
                "no enophone is connected; paired: {}",
                if all.is_empty() {
                    "none".to_string()
                } else {
                    list(&all)
                }
            )))
        }
        many => Err(Error::OpenError(format!(
            "more than one enophone is connected ({}); choose one by address",
            list(many)
        ))),
    }
}
