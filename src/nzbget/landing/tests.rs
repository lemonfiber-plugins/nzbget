use std::time::Duration;

use super::super::tests::{answer, calls, client, methods};

const STARTED_WITH: &str = r#"[
    {"Name":"DestDir","Value":"/config/downloads/complete"},
    {"Name":"InterDir","Value":"/config/downloads/incomplete/"}]"#;

const SAVED: &str = r#"[
    {"Name":"DestDir","Value":"${MainDir}/downloads/complete"},
    {"Name":"InterDir","Value":"${MainDir}/downloads/incomplete"}]"#;

const BELOW: &str = r#"[
    {"Name":"DestDir","Value":"/data/downloads/complete"},
    {"Name":"InterDir","Value":"/data/downloads/incomplete"}]"#;

const CHOSEN: &str = r#"[
    {"Name":"DestDir","Value":"/data/mine"},
    {"Name":"InterDir","Value":"/config/downloads/incomplete"}]"#;

const STATE: &str = r#"{"DownloadPaused":false,"DownloadLimit":0}"#;

const ONE_GROUP: &str = r#"[{"NZBID":1,"NZBName":"One","Status":"DOWNLOADING"}]"#;

fn taken_up(running: &str, saved: &str, after: &str) -> Vec<(u16, String)> {
    [running, "[]", STATE, saved, STATE, "true", "true", after]
        .into_iter()
        .map(|result| (200, answer(result)))
        .collect()
}

fn borrowed(replies: &[(u16, String)]) -> Vec<(u16, &str)> {
    replies
        .iter()
        .map(|(status, body)| (*status, body.as_str()))
        .collect()
}

#[tokio::test]
async fn the_folders_beside_its_settings_become_ones_below_the_data_folder_and_are_read_back() {
    let replies = taken_up(STARTED_WITH, SAVED, BELOW);
    let (nzbget, http) = client(borrowed(&replies));
    assert_eq!(nzbget.land_in_data().await.ok(), Some(true));
    let saved = calls(&http)
        .into_iter()
        .find(|(method, _)| method == "saveconfig")
        .map(|(_, params)| params);
    assert_eq!(
        saved,
        Some(serde_json::json!([[
            {"Name":"DestDir","Value":"/data/downloads/complete"},
            {"Name":"InterDir","Value":"/data/downloads/incomplete"},
            {"Name":"DownloadRate","Value":"0"}
        ]]))
    );
}

#[tokio::test]
async fn a_folder_somebody_chose_stays_and_the_other_one_is_still_changed() {
    let after = CHOSEN.replace("/config/", "/data/");
    let replies = taken_up(CHOSEN, CHOSEN, &after);
    let (nzbget, http) = client(borrowed(&replies));
    assert_eq!(nzbget.land_in_data().await.ok(), Some(true));
    let saved = calls(&http)
        .into_iter()
        .find(|(method, _)| method == "saveconfig")
        .map(|(_, params)| params.to_string())
        .unwrap_or_default();
    assert!(saved.contains("/data/mine"), "{saved}");
    assert!(saved.contains("/data/downloads/incomplete"), "{saved}");
}

#[tokio::test]
async fn nothing_is_written_while_anything_is_in_the_queue_or_where_nothing_is_left_to_change() {
    let (busy, http) = client(vec![
        (200, &answer(STARTED_WITH)),
        (200, &answer(ONE_GROUP)),
        (200, &answer(STATE)),
    ]);
    assert_eq!(busy.land_in_data().await.ok(), Some(false));
    assert_eq!(methods(&http), ["config", "listgroups", "status"]);
    let (settled, http) = client(vec![(200, &answer(BELOW))]);
    assert_eq!(settled.land_in_data().await.ok(), Some(true));
    assert_eq!(methods(&http), ["config"]);
}

#[tokio::test]
async fn it_looks_again_until_nzbget_can_be_asked_and_nothing_is_left_to_change() {
    let (nzbget, http) = client(vec![(500, ""), (200, &answer(BELOW))]);
    nzbget.landing(Duration::from_millis(1)).await;
    assert_eq!(methods(&http), ["config", "config"]);
}
