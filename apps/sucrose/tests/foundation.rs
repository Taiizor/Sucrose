//! Phase 5 Round A against the real service binary (D-033): the Portal as a client of the foundation changes. Each test
//! starts `sucrose` on its own scratch folder, so it never meets another test's service or the user's own.

mod common;

use common::{PortalClient, TestService, service_runs};
use serde_json::json;
use sucrose_ipc::portal::{PortalEvent, PortalRequest, SettingChange};

#[test]
fn a_culture_change_is_saved_and_broadcast() {
    if !service_runs("a_culture_change_is_saved_and_broadcast") {
        return;
    }
    let service = TestService::start("culture", &json!({}));
    let (mut portal, first) = PortalClient::hello(&service, None);
    let PortalEvent::Welcome { settings, .. } = first else {
        panic!("the first event is not a Welcome: {first:?}");
    };
    assert_eq!(
        settings.culture, None,
        "no language is stored in a fresh scratch folder"
    );

    // A lowercase code is stored and broadcast in the legacy form, two capital letters.
    portal.request(&PortalRequest::Change(SettingChange::Culture(Some("de".to_owned()))));

    assert_eq!(
        portal.next_event(),
        Some(PortalEvent::Changed(SettingChange::Culture(Some("DE".to_owned()))))
    );
    assert_eq!(service.settings_file()["General"]["Culture"], "DE");

    // A code outside the 25 languages is refused and the file keeps the language.
    let unknown = SettingChange::Culture(Some("xx".to_owned()));
    portal.request(&PortalRequest::Change(unknown.clone()));

    let Some(PortalEvent::Rejected { change, .. }) = portal.next_event() else {
        panic!("an unknown language is not answered Rejected");
    };
    assert_eq!(change, unknown);
    assert_eq!(service.settings_file()["General"]["Culture"], "DE");
    drop(portal);

    // The stored language is what the next Portal is told in its Welcome.
    let service = service.restart();
    let (_portal, event) = PortalClient::hello(&service, None);
    let PortalEvent::Welcome { settings, .. } = event else {
        panic!("the first event is not a Welcome: {event:?}");
    };
    assert_eq!(settings.culture.as_deref(), Some("DE"));
}
