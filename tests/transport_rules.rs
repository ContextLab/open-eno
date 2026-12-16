//! Tests for the channel and headset selection rules. Pure functions, so
//! they run on every platform.

use open_eno::error::Error;
use open_eno::transport::rules::{
    choose_headset, is_enophone_name, normalize_address, select_channel, HeadsetInfo, ServiceRecord,
};

fn rec(name: &str, ch: Option<u8>) -> ServiceRecord {
    ServiceRecord {
        name: name.to_string(),
        rfcomm_channel: ch,
    }
}

fn hs(name: &str, address: &str, connected: bool) -> HeadsetInfo {
    HeadsetInfo {
        name: name.to_string(),
        address: address.to_string(),
        connected,
    }
}

fn open_error_message(e: Error) -> String {
    match e {
        Error::OpenError(m) => m,
        other => panic!("expected OpenError, got {other:?}"),
    }
}

#[test]
fn select_channel_empty_list_is_1() {
    assert_eq!(select_channel(&[]).unwrap(), 1);
}

#[test]
fn select_channel_spp_dev_on_1() {
    assert_eq!(select_channel(&[rec("SPP Dev", Some(1))]).unwrap(), 1);
}

#[test]
fn select_channel_spp_dev_on_5_is_5() {
    let recs = [rec("GAIA", Some(3)), rec(" SPP Dev ", Some(5))];
    assert_eq!(select_channel(&recs).unwrap(), 5);
}

#[test]
fn select_channel_refuses_2() {
    let e = select_channel(&[rec("SPP Dev", Some(2))]).unwrap_err();
    assert!(!open_error_message(e).is_empty());
}

#[test]
fn select_channel_refuses_gaia_channel() {
    let recs = [rec("Gaia Service", Some(7)), rec("SPP Dev", Some(7))];
    assert!(matches!(select_channel(&recs), Err(Error::OpenError(_))));
}

#[test]
fn select_channel_gaia_only_is_1() {
    assert_eq!(select_channel(&[rec("GAIA", Some(2))]).unwrap(), 1);
}

#[test]
fn enophone_names() {
    assert!(is_enophone_name("enophone (work)"));
    assert!(is_enophone_name("Enophone"));
    assert!(!is_enophone_name("AirPods"));
    assert!(!is_enophone_name(""));
}

#[test]
fn normalize_address_forms() {
    assert_eq!(
        normalize_address("F4:0E:11:22:33:44").unwrap(),
        "f4-0e-11-22-33-44"
    );
    assert_eq!(
        normalize_address("F4-0e-11-22-33-44").unwrap(),
        "f4-0e-11-22-33-44"
    );
}

#[test]
fn normalize_address_rejects() {
    for bad in ["zz-11-22-33-44-55", "00-11-22-33-44", ""] {
        assert!(
            matches!(normalize_address(bad), Err(Error::OpenError(_))),
            "{bad:?}"
        );
    }
}

#[test]
fn choose_one_connected() {
    let found = [
        hs("enophone (a)", "00-11-22-33-44-55", false),
        hs("enophone (b)", "00-11-22-33-44-66", true),
    ];
    let got = choose_headset(&found, None).unwrap();
    assert_eq!(got, found[1]);
}

#[test]
fn choose_none_connected() {
    let found = [
        hs("enophone (a)", "00-11-22-33-44-55", false),
        hs("enophone (b)", "00-11-22-33-44-66", false),
    ];
    let m = open_error_message(choose_headset(&found, None).unwrap_err());
    assert!(
        m.contains("enophone (a)") && m.contains("enophone (b)"),
        "{m}"
    );
}

#[test]
fn choose_two_connected() {
    let found = [
        hs("enophone (a)", "00-11-22-33-44-55", true),
        hs("enophone (b)", "00-11-22-33-44-66", true),
    ];
    let m = open_error_message(choose_headset(&found, None).unwrap_err());
    assert!(
        m.contains("00-11-22-33-44-55") && m.contains("00-11-22-33-44-66") && m.contains("address"),
        "{m}"
    );
}

#[test]
fn choose_by_address_ignores_connected_flag() {
    let found = [
        hs("enophone (a)", "00-11-22-33-44-55", false),
        hs("enophone (b)", "00-11-22-33-44-66", true),
    ];
    let got = choose_headset(&found, Some("00:11:22:33:44:55")).unwrap();
    assert_eq!(got, found[0]);
}

#[test]
fn choose_by_address_unknown() {
    let found = [hs("enophone (a)", "00-11-22-33-44-55", true)];
    let m = open_error_message(choose_headset(&found, Some("00-11-22-33-44-99")).unwrap_err());
    assert!(m.contains("no paired enophone with address"), "{m}");
    assert!(m.contains("00-11-22-33-44-99"), "{m}");
}
