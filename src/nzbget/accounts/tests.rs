use std::sync::Arc;

use lemonfiber_adapter_kit::testing::{asked, KEY};
use lemonfiber_manifest::Date;
use lemonfiber_ports::service::{
    Failure, ProviderAt, ProviderLogin, UsenetAccount, UsenetAccounts,
};

use super::super::tests::{answer, calls, client, methods};
use crate::adapter::kit;

const SERVERS: &str = r#"[
    {"Name":"Server1.Active","Value":"yes"},{"Name":"Server1.Name","Value":"Provider One"},
    {"Name":"Server1.Host","Value":"news.example"},
    {"Name":"Server2.Active","Value":"no"},{"Name":"Server2.Name","Value":" "},
    {"Name":"Server2.Host","Value":"backup.example"}]"#;

const VOLUMES: &str = r#"[
    {"ServerID":0,"FirstDay":20454,"TotalSizeLo":12,"TotalSizeHi":0,"BytesPerDays":[]},
    {"ServerID":1,"FirstDay":20454,"TotalSizeLo":12,"TotalSizeHi":1,
     "BytesPerDays":[{"SizeLo":5,"SizeHi":0},{"SizeLo":7,"SizeHi":0}]}]"#;

#[tokio::test]
async fn each_server_is_an_account_with_what_nzbget_measured_pulling_from_it() {
    let (nzbget, http) = client(vec![(200, &answer(SERVERS)), (200, &answer(VOLUMES))]);
    assert_eq!(
        nzbget.accounts().await.ok(),
        Some(vec![
            UsenetAccount {
                name: "Provider One".to_owned(),
                enabled: true,
                quota: None,
                downloaded: (1 << 32) + 12,
                daily: vec![
                    (
                        Date {
                            year: 2026,
                            month: 1,
                            day: 1
                        },
                        5
                    ),
                    (
                        Date {
                            year: 2026,
                            month: 1,
                            day: 2
                        },
                        7
                    ),
                ],
                expires_on: None,
                standing: None,
                at: None,
            },
            UsenetAccount {
                name: "backup.example".to_owned(),
                enabled: false,
                quota: None,
                downloaded: 0,
                daily: Vec::new(),
                expires_on: None,
                standing: None,
                at: None,
            },
        ])
    );
    assert_eq!(methods(&http), ["config", "servervolumes"]);
}

#[tokio::test]
async fn a_client_given_no_server_holds_no_account_and_one_unread_is_a_failure() {
    let (nzbget, _) = client(vec![(200, &answer("[]")), (200, &answer(VOLUMES))]);
    assert_eq!(nzbget.accounts().await.ok(), Some(Vec::new()));
    assert!(client(vec![(503, "")]).0.accounts().await.is_err());
    assert!(client(vec![(200, &answer(SERVERS)), (200, "not json")])
        .0
        .accounts()
        .await
        .is_err());
}

const HELD: &str = r#"[
    {"Name":"Server1.Active","Value":"yes"},{"Name":"Server1.Name","Value":"Block"},
    {"Name":"Server1.Host","Value":"news.example"},{"Name":"Server1.Port","Value":"563"},
    {"Name":"Server1.Encryption","Value":"yes"},{"Name":"Server1.Username","Value":"someone"},
    {"Name":"Server1.Password","Value":"the-password"},{"Name":"Server1.Connections","Value":"20"},
    {"Name":"Server2.Host","Value":"backup.example"},{"Name":"Server2.Port","Value":"many"}]"#;

const STATUS: &str = r#"{"DownloadPaused":false,"DownloadLimit":0}"#;

fn login(host: &str) -> ProviderLogin {
    ProviderLogin {
        host: host.to_owned(),
        port: 563,
        tls: true,
        username: "someone".to_owned(),
        password: "the-password".to_owned(),
    }
}

fn saved(http: &lemonfiber_fixtures::http::Fake) -> Option<serde_json::Value> {
    calls(http)
        .into_iter()
        .find(|(method, _)| method == "saveconfig")
        .map(|(_, params)| params)
}

async fn reached(servers: &str) -> Vec<Option<ProviderAt>> {
    let (nzbget, _) = client(vec![(200, &answer(servers)), (200, &answer("[]"))]);
    nzbget
        .accounts()
        .await
        .unwrap_or_default()
        .into_iter()
        .map(|account| account.at)
        .collect()
}

#[tokio::test]
async fn each_server_says_where_and_as_whom_it_is_reached() {
    assert_eq!(
        reached(HELD).await,
        vec![
            Some(ProviderAt {
                host: "news.example".to_owned(),
                port: 563,
                tls: true,
                username: "someone".to_owned(),
            }),
            None,
        ]
    );
    let unhosted = r#"[{"Name":"Server1.Host","Value":" "},{"Name":"Server1.Port","Value":"563"}]"#;
    assert_eq!(reached(unhosted).await, vec![None]);
}

#[tokio::test]
async fn a_login_already_held_is_written_nothing_and_nzbget_is_not_reloaded() {
    let (nzbget, http) = client(vec![(200, &answer(HELD))]);
    assert!(nzbget
        .set_provider(&login("news.example"), 12)
        .await
        .is_ok());
    assert_eq!(methods(&http), ["config"]);
}

#[tokio::test]
async fn the_server_at_the_host_is_set_in_place_keeping_the_rest_of_it() {
    let after = HELD.replace("\"Value\":\"563\"", "\"Value\":\"443\"");
    let (nzbget, http) = client(vec![
        (200, &answer(HELD)),
        (200, &answer(HELD)),
        (200, &answer(STATUS)),
        (200, &answer("true")),
        (200, &answer("true")),
        (200, &answer(&after)),
    ]);
    let set = nzbget
        .set_provider(
            &ProviderLogin {
                port: 443,
                ..login("NEWS.example")
            },
            12,
        )
        .await;
    assert!(set.is_ok(), "{set:?}");
    let wrote = saved(&http);
    assert_eq!(
        wrote,
        Some(serde_json::json!([[
            {"Name":"Server1.Active","Value":"yes"},{"Name":"Server1.Name","Value":"Block"},
            {"Name":"Server1.Host","Value":"NEWS.example"},{"Name":"Server1.Port","Value":"443"},
            {"Name":"Server1.Encryption","Value":"yes"},{"Name":"Server1.Username","Value":"someone"},
            {"Name":"Server1.Password","Value":"the-password"},{"Name":"Server1.Connections","Value":"20"},
            {"Name":"Server2.Host","Value":"backup.example"},{"Name":"Server2.Port","Value":"many"},
            {"Name":"DownloadRate","Value":"0"}
        ]]))
    );
}

#[tokio::test]
async fn a_server_at_a_new_host_is_added_active_and_read_back() {
    let added = r#"[
        {"Name":"Server1.Host","Value":"news.provider.test"},{"Name":"Server1.Port","Value":"563"},
        {"Name":"Server1.Encryption","Value":"yes"},{"Name":"Server1.Username","Value":"someone"},
        {"Name":"Server1.Password","Value":"the-password"}]"#;
    let (nzbget, http) = client(vec![
        (200, &answer("[]")),
        (200, &answer("[]")),
        (200, &answer(STATUS)),
        (200, &answer("true")),
        (200, &answer("true")),
        (200, &answer(added)),
    ]);
    let set = nzbget.set_provider(&login("news.provider.test"), 12).await;
    assert!(set.is_ok(), "{set:?}");
    assert_eq!(
        methods(&http),
        [
            "config",
            "loadconfig",
            "status",
            "saveconfig",
            "reload",
            "config"
        ]
    );
    assert_eq!(
        saved(&http),
        Some(serde_json::json!([[
            {"Name":"Server1.Active","Value":"yes"},{"Name":"Server1.Name","Value":"news.provider.test"},
            {"Name":"Server1.Connections","Value":"12"},
            {"Name":"Server1.Host","Value":"news.provider.test"},{"Name":"Server1.Port","Value":"563"},
            {"Name":"Server1.Encryption","Value":"yes"},{"Name":"Server1.Username","Value":"someone"},
            {"Name":"Server1.Password","Value":"the-password"},
            {"Name":"DownloadRate","Value":"0"}
        ]]))
    );
}

#[tokio::test]
async fn a_connection_count_outside_the_range_is_refused_before_anything_is_asked() {
    for outside in [0, 501] {
        let (nzbget, http) = client(vec![(200, &answer("[]"))]);
        let set = nzbget.set_provider(&login("news.example"), outside).await;
        assert!(
            matches!(&set, Err(Failure::Refused { detail, .. }) if detail.contains("an account is given 1 to 500")),
            "{set:?}"
        );
        assert_eq!(methods(&http), Vec::<String>::new());
    }
}

#[tokio::test]
async fn a_login_that_names_no_host_is_refused_before_anything_is_asked() {
    for host in ["", " "] {
        let (nzbget, http) = client(vec![(200, &answer("[]"))]);
        let set = nzbget.set_provider(&login(host), 12).await;
        assert!(
            matches!(&set, Err(Failure::Refused { detail, .. }) if detail.contains("no host")),
            "{set:?}"
        );
        assert_eq!(methods(&http), Vec::<String>::new());
    }
}

#[tokio::test]
async fn nothing_is_written_where_the_servers_cannot_be_read() {
    let (nzbget, http) = client(vec![(503, "")]);
    assert!(nzbget
        .set_provider(&login("news.example"), 12)
        .await
        .is_err());
    assert_eq!(methods(&http), ["config"]);
    let (nzbget, http) = client(vec![(200, &answer("[]")), (503, "")]);
    assert!(nzbget
        .set_provider(&login("news.example"), 12)
        .await
        .is_err());
    assert_eq!(methods(&http), ["config", "loadconfig"]);
}

#[tokio::test]
async fn a_server_at_a_new_host_leaves_every_other_server_as_it_is() {
    let added = HELD.replace(
        "\n    {\"Name\":\"Server2.Host\"",
        r#"
        {"Name":"Server3.Host","Value":"news.provider.test"},{"Name":"Server3.Port","Value":"563"},
        {"Name":"Server3.Encryption","Value":"yes"},{"Name":"Server3.Username","Value":"someone"},
        {"Name":"Server3.Password","Value":"the-password"},
        {"Name":"Server2.Host""#,
    );
    let (nzbget, http) = client(vec![
        (200, &answer(HELD)),
        (200, &answer(HELD)),
        (200, &answer(STATUS)),
        (200, &answer("true")),
        (200, &answer("true")),
        (200, &answer(&added)),
    ]);
    let set = nzbget.set_provider(&login("news.provider.test"), 12).await;
    assert!(set.is_ok(), "{set:?}");
    let held: Vec<serde_json::Value> = serde_json::from_str(HELD).unwrap_or_default();
    let wrote = saved(&http);
    let wrote = wrote
        .as_ref()
        .and_then(|params| params.get(0))
        .and_then(serde_json::Value::as_array);
    assert_eq!(
        wrote.and_then(|all| all.get(..held.len())),
        Some(held.as_slice())
    );
}

#[tokio::test]
async fn what_is_refused_names_neither_the_username_nor_the_password() {
    for (refusing, refused) in [
        ((500, "could not save someone / the-password"), "HTTP 500"),
        (
            (
                200,
                r#"{"version":"1.1","id":0,"error":{"code":3,"message":"could not save someone / the-password"}}"#,
            ),
            "the settings could not be written",
        ),
    ] {
        let (nzbget, http) = client(vec![
            (200, &answer("[]")),
            (200, &answer("[]")),
            (200, &answer(STATUS)),
            refusing,
        ]);
        let body = serde_json::json!({ "login": login("news.provider.test"), "connections": 12 });
        let (status, answer) = asked(
            kit(KEY.to_owned(), Arc::new(nzbget)).router(),
            "POST",
            "/lemonfiber/download.usenet/v1/set_provider",
            Some(KEY),
            &body.to_string(),
        )
        .await;
        assert!(!status.is_success());
        assert!(saved(&http).is_some());
        let said = String::from_utf8_lossy(&answer).into_owned();
        assert!(said.contains(refused), "{said}");
        assert!(
            !said.contains("someone") && !said.contains("the-password"),
            "{said}"
        );
    }
}
