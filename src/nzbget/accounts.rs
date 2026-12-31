use async_trait::async_trait;
use lemonfiber_ports::service::{
    Failure, ProviderAt, ProviderLogin, UsenetAccount, UsenetAccounts, PROVIDER_CONNECTIONS,
};

use super::settings::{Entry, Settings};
use super::{Nzbget, Volume};

const SERVER: &str = "Server";

const NAME: &str = "Name";

const HOST: &str = "Host";

const ACTIVE: &str = "Active";

const YES: &str = "yes";

const NO: &str = "no";

const PORT: &str = "Port";

const ENCRYPTION: &str = "Encryption";

const USERNAME: &str = "Username";

const PASSWORD: &str = "Password";

const CONNECTIONS: &str = "Connections";

const NOT_TAKEN: &str = "the Usenet account could not be set, and what the client answered is \
                         left out, since it may name the login";

#[async_trait]
impl UsenetAccounts for Nzbget {
    async fn accounts(&self) -> Result<Vec<UsenetAccount>, Failure> {
        let running = self.live("the Usenet accounts could not be read").await?;
        let volumes = self.volumes().await?;
        Ok((1_u64..)
            .zip(running.numbered(SERVER))
            .map(|(id, server)| {
                let pulled = volumes.iter().find(|volume| volume.server_id == id);
                account_of(&server, pulled)
            })
            .collect())
    }

    async fn set_provider(&self, login: &ProviderLogin, connections: u32) -> Result<(), Failure> {
        if !PROVIDER_CONNECTIONS.contains(&connections) {
            return Err(self.endpoint.refused(&format!(
                "connections is {connections}, and an account is given {} to {}",
                PROVIDER_CONNECTIONS.start(),
                PROVIDER_CONNECTIONS.end()
            )));
        }
        self.credential()?;
        provide(self, login, connections)
            .await
            .map_err(without_its_words)
    }
}

/// `failure` without what NZBGet answered, which may name the login it was handed.
fn without_its_words(failure: Failure) -> Failure {
    match failure {
        Failure::Refused { service, .. } => Failure::Refused {
            service,
            detail: NOT_TAKEN.to_owned(),
        },
        other => other,
    }
}

async fn provide(nzbget: &Nzbget, login: &ProviderLogin, connections: u32) -> Result<(), Failure> {
    let _writing = nzbget.writing.lock().await;
    let running = nzbget.live("the Usenet accounts could not be read").await?;
    if holds(&running, login) {
        return Ok(());
    }
    let mut next = nzbget
        .saved("the Usenet accounts could not be read")
        .await?;
    let mut servers = next.numbered(SERVER);
    let port = login.port.to_string();
    let encryption = if login.tls { YES } else { NO };
    let given = [
        (HOST, login.host.as_str()),
        (PORT, port.as_str()),
        (ENCRYPTION, encryption),
        (USERNAME, login.username.as_str()),
        (PASSWORD, login.password.as_str()),
    ];
    if let Some(server) = servers
        .iter_mut()
        .find(|server| server.get(HOST).trim().eq_ignore_ascii_case(&login.host))
    {
        for (field, value) in given {
            server.set(field, value);
        }
    } else {
        let connections = connections.to_string();
        let mut server = Entry::of(&[
            (ACTIVE, YES),
            (NAME, login.host.as_str()),
            (CONNECTIONS, connections.as_str()),
        ]);
        for (field, value) in given {
            server.set(field, value);
        }
        servers.push(server);
    }
    next.renumber(SERVER, &servers);
    nzbget
        .reloaded(next, true, &|running| holds(running, login))
        .await?;
    Ok(())
}

fn holds(settings: &Settings, login: &ProviderLogin) -> bool {
    settings.numbered(SERVER).iter().any(|server| {
        at_of(server).is_some_and(|at| {
            at.is_at(&login.host)
                && (at.port, at.tls, at.username.as_str())
                    == (login.port, login.tls, login.username.as_str())
        }) && server.get(PASSWORD) == login.password
    })
}

fn at_of(server: &Entry) -> Option<ProviderAt> {
    let host = server.get(HOST).trim();
    if host.is_empty() {
        return None;
    }
    Some(ProviderAt {
        host: host.to_owned(),
        port: server.get(PORT).trim().parse().ok()?,
        tls: server.get(ENCRYPTION).eq_ignore_ascii_case(YES),
        username: server.get(USERNAME).to_owned(),
    })
}

fn account_of(server: &Entry, pulled: Option<&Volume>) -> UsenetAccount {
    let named = server.get(NAME).trim();
    let name = if named.is_empty() {
        server.get(HOST).trim()
    } else {
        named
    };
    UsenetAccount {
        name: name.to_owned(),
        enabled: server.get(ACTIVE).eq_ignore_ascii_case(YES),
        quota: None,
        downloaded: pulled.map_or(0, Volume::total),
        daily: pulled.map(Volume::daily).unwrap_or_default(),
        expires_on: None,
        standing: None,
        at: at_of(server),
    }
}

#[cfg(test)]
mod tests;
