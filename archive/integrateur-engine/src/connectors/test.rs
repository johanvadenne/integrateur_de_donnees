//! Test de connexion (bouton « Tester » de l'admin) : vérification légère
//! de joignabilité + authentification par type de connecteur, sans lire de
//! données métier ni écrire quoi que ce soit. Renvoie un message lisible
//! (succès) ou une erreur claire (cause de l'échec).

use serde_json::{json, Value};

use super::{mongo, mssql, redis as redis_conn, rest, sftp, sql};

fn str_of<'a>(p: &'a Value, key: &str) -> Option<&'a str> {
    p.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

fn required<'a>(p: &'a Value, key: &str) -> anyhow::Result<&'a str> {
    str_of(p, key).ok_or_else(|| anyhow::anyhow!("config.{key} requis"))
}

/// Teste une connexion : `params` = config + credentials fusionnés (résolus
/// et déchiffrés par l'API). Succès → message court, échec → erreur claire.
pub async fn test_connection(
    connector_type: &str,
    params: &Value,
    data_dir: &str,
) -> anyhow::Result<String> {
    match connector_type {
        "postgresql" => {
            let client = super::pg_connect(params).await?;
            client
                .simple_query("SELECT 1")
                .await
                .map_err(|e| anyhow::anyhow!("requête PostgreSQL : {e}"))?;
            Ok("PostgreSQL : connexion et authentification OK (SELECT 1)".into())
        }
        "mysql" | "mariadb" => {
            let url = sql::mysql_url(params)?;
            let pool = sqlx::mysql::MySqlPoolOptions::new()
                .max_connections(1)
                .acquire_timeout(std::time::Duration::from_secs(10))
                .connect(&url)
                .await
                .map_err(|e| anyhow::anyhow!("connexion MySQL : {e}"))?;
            let result = sqlx::query("SELECT 1")
                .fetch_one(&pool)
                .await
                .map_err(|e| anyhow::anyhow!("requête MySQL : {e}"));
            pool.close().await;
            result?;
            Ok("MySQL/MariaDB : connexion et authentification OK (SELECT 1)".into())
        }
        "sqlite" => {
            let path = sql::sandboxed_path(params, data_dir)?;
            if !path.exists() {
                anyhow::bail!("fichier SQLite introuvable : {}", path.display());
            }
            let opts = sqlx::sqlite::SqliteConnectOptions::new().filename(&path);
            let pool = sqlx::sqlite::SqlitePoolOptions::new()
                .max_connections(1)
                .connect_with(opts)
                .await
                .map_err(|e| anyhow::anyhow!("ouverture SQLite : {e}"))?;
            let result = sqlx::query("SELECT 1")
                .fetch_one(&pool)
                .await
                .map_err(|e| anyhow::anyhow!("requête SQLite : {e}"));
            pool.close().await;
            result?;
            Ok("SQLite : fichier ouvert (SELECT 1)".into())
        }
        "mongodb" => {
            let uri = mongo::mongo_uri(params);
            let client = mongodb::Client::with_uri_str(&uri)
                .await
                .map_err(|e| anyhow::anyhow!("connexion MongoDB : {e}"))?;
            let db = str_of(params, "database").unwrap_or("admin");
            client
                .database(db)
                .run_command(mongodb::bson::doc! { "ping": 1 })
                .await
                .map_err(|e| anyhow::anyhow!("ping MongoDB : {e}"))?;
            Ok("MongoDB : ping OK".into())
        }
        "redis" => {
            let url = redis_conn::redis_url(params);
            let client =
                redis::Client::open(url).map_err(|e| anyhow::anyhow!("client Redis : {e}"))?;
            let mut con = client
                .get_multiplexed_async_connection()
                .await
                .map_err(|e| anyhow::anyhow!("connexion Redis : {e}"))?;
            let pong: String = redis::cmd("PING")
                .query_async(&mut con)
                .await
                .map_err(|e| anyhow::anyhow!("PING Redis : {e}"))?;
            Ok(format!("Redis : {pong}"))
        }
        "sqlserver" => {
            let mut client = mssql::connect(params).await?;
            client
                .simple_query("SELECT 1")
                .await
                .map_err(|e| anyhow::anyhow!("requête SQL Server : {e}"))?
                .into_first_result()
                .await
                .map_err(|e| anyhow::anyhow!("lecture SQL Server : {e}"))?;
            Ok("SQL Server : connexion et authentification OK (SELECT 1)".into())
        }
        "ftp" => {
            if !params
                .get("allow_plaintext")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                anyhow::bail!(
                    "connector/ftp : FTP en clair interdit — utilisez SFTP, ou allow_plaintext=true"
                );
            }
            let host = required(params, "host")?.to_string();
            let port = params.get("port").and_then(Value::as_u64).unwrap_or(21);
            let user = str_of(params, "user").unwrap_or("anonymous").to_string();
            let password = str_of(params, "password").unwrap_or("").to_string();
            tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
                let mut ftp = suppaftp::FtpStream::connect(format!("{host}:{port}"))
                    .map_err(|e| anyhow::anyhow!("connexion FTP : {e}"))?;
                ftp.login(&user, &password)
                    .map_err(|e| anyhow::anyhow!("login FTP : {e}"))?;
                let _ = ftp.quit();
                Ok(())
            })
            .await??;
            Ok("FTP : connexion et login OK".into())
        }
        "sftp" => {
            let session = sftp::session(params).await?;
            let dir = session
                .canonicalize(".")
                .await
                .map_err(|e| anyhow::anyhow!("répertoire SFTP : {e}"))?;
            Ok(format!("SFTP : session ouverte (répertoire {dir})"))
        }
        "imap" => {
            let host = required(params, "host")?.to_string();
            let port = params.get("port").and_then(Value::as_u64).unwrap_or(993) as u16;
            let user = required(params, "user")?.to_string();
            let password = required(params, "password")?.to_string();
            tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
                let tls = native_tls::TlsConnector::builder()
                    .build()
                    .map_err(|e| anyhow::anyhow!("TLS : {e}"))?;
                let client = imap::connect((host.as_str(), port), host.as_str(), &tls)
                    .map_err(|e| anyhow::anyhow!("connexion IMAP : {e}"))?;
                let mut session = client
                    .login(&user, &password)
                    .map_err(|(e, _)| anyhow::anyhow!("login IMAP : {e}"))?;
                let _ = session.logout();
                Ok(())
            })
            .await??;
            Ok("IMAP : connexion et login OK".into())
        }
        "http" => {
            let url = required(params, "url")?;
            let req = rest::auth(rest::client()?.get(url), params);
            let (status, _) = rest::raw(req).await?;
            if status.is_client_error() || status.is_server_error() {
                anyhow::bail!("HTTP {status} sur GET {url}");
            }
            Ok(format!("API REST : GET {url} → HTTP {status}"))
        }
        "graphql" => {
            let url = required(params, "url")?;
            let req = rest::auth(rest::client()?.post(url), params)
                .json(&json!({ "query": "{ __typename }" }));
            let resp = rest::send(req).await?;
            if let Some(errors) = resp.get("errors").and_then(Value::as_array) {
                if !errors.is_empty() {
                    anyhow::bail!("GraphQL : {}", Value::Array(errors.clone()));
                }
            }
            Ok("GraphQL : endpoint joignable ({ __typename } OK)".into())
        }
        "airtable" => {
            let key = str_of(params, "api_key")
                .or_else(|| str_of(params, "token"))
                .ok_or_else(|| anyhow::anyhow!("config.api_key requis"))?;
            let req = rest::client()?
                .get("https://api.airtable.com/v0/meta/whoami")
                .bearer_auth(key);
            let resp = rest::send(req).await?;
            let id = str_of(&resp, "id").unwrap_or("?");
            Ok(format!("Airtable : jeton valide (compte {id})"))
        }
        "supabase" => {
            let base = required(params, "url")?.trim_end_matches('/');
            let key = str_of(params, "api_key")
                .or_else(|| str_of(params, "token"))
                .ok_or_else(|| anyhow::anyhow!("config.api_key requis"))?;
            let req = rest::client()?
                .get(format!("{base}/rest/v1/"))
                .header("apikey", key)
                .bearer_auth(key);
            let (status, body) = rest::raw(req).await?;
            if !status.is_success() {
                anyhow::bail!("HTTP {status} : {}", body.chars().take(200).collect::<String>());
            }
            Ok("Supabase : clé API acceptée par PostgREST".into())
        }
        "baserow" => {
            let base = str_of(params, "url")
                .unwrap_or("https://api.baserow.io")
                .trim_end_matches('/');
            let token = required(params, "token")?;
            let req = rest::client()?
                .get(format!("{base}/api/database/tokens/check/"))
                .header("Authorization", format!("Token {token}"));
            rest::send(req).await?;
            Ok("Baserow : jeton valide".into())
        }
        "nocodb" => {
            let base = required(params, "url")?.trim_end_matches('/');
            let token = required(params, "token")?;
            let req = rest::client()?
                .get(format!("{base}/api/v2/meta/bases"))
                .header("xc-token", token);
            rest::send(req).await?;
            Ok("NocoDB : jeton valide".into())
        }
        "snowflake" => {
            // Réutilise le connecteur : SELECT 1 via l'API SQL v2.
            let mut probe = params.clone();
            probe["statement"] = json!("SELECT 1");
            rest::snowflake(&probe, Vec::new(), &std::collections::HashMap::new()).await?;
            Ok("Snowflake : connexion et authentification OK (SELECT 1)".into())
        }
        "telegram" => {
            let token = required(params, "token")?;
            let resp = rest::send(
                rest::client()?.get(format!("https://api.telegram.org/bot{token}/getMe")),
            )
            .await?;
            let name = resp
                .pointer("/result/username")
                .and_then(Value::as_str)
                .unwrap_or("?");
            Ok(format!("Telegram : bot @{name} authentifié"))
        }
        "discord" => {
            if let Some(webhook) = str_of(params, "webhook_url") {
                let resp = rest::send(rest::client()?.get(webhook)).await?;
                let name = str_of(&resp, "name").unwrap_or("?");
                Ok(format!("Discord : webhook « {name} » valide"))
            } else {
                let token = required(params, "token")?;
                let req = rest::client()?
                    .get("https://discord.com/api/v10/users/@me")
                    .header("Authorization", format!("Bot {token}"));
                let resp = rest::send(req).await?;
                let name = str_of(&resp, "username").unwrap_or("?");
                Ok(format!("Discord : bot {name} authentifié"))
            }
        }
        "file" => {
            let raw = required(params, "path")?;
            let rel = std::path::Path::new(raw);
            if rel.is_absolute()
                || rel
                    .components()
                    .any(|c| matches!(c, std::path::Component::ParentDir))
            {
                anyhow::bail!("chemin refusé (hors du répertoire de données) : {raw}");
            }
            let path = std::path::Path::new(data_dir).join(rel);
            if path.exists() {
                Ok(format!("Fichiers : {raw} accessible"))
            } else {
                anyhow::bail!("chemin introuvable dans DATA_DIR : {raw}")
            }
        }
        // Connexions OAuth : l'API a rafraîchi l'access_token avant l'appel.
        "google" => {
            let token = required(params, "access_token")?;
            let req = rest::client()?
                .get("https://www.googleapis.com/oauth2/v3/tokeninfo")
                .query(&[("access_token", token)]);
            let resp = rest::send(req).await?;
            let scope = str_of(&resp, "scope").unwrap_or("?");
            Ok(format!("Google : jeton valide (scopes : {scope})"))
        }
        "microsoft" => {
            let token = required(params, "access_token")?;
            let req = rest::client()?
                .get("https://graph.microsoft.com/v1.0/me")
                .bearer_auth(token);
            let resp = rest::send(req).await?;
            let name = str_of(&resp, "displayName")
                .or_else(|| str_of(&resp, "userPrincipalName"))
                .unwrap_or("?");
            Ok(format!("Microsoft : jeton valide (compte {name})"))
        }
        "reddit" => {
            let token = required(params, "access_token")?;
            let req = rest::client()?
                .get("https://oauth.reddit.com/api/v1/me")
                .bearer_auth(token)
                .header("User-Agent", "integrateur-de-donnees/0.1");
            let resp = rest::send(req).await?;
            let name = str_of(&resp, "name").unwrap_or("?");
            Ok(format!("Reddit : jeton valide (u/{name})"))
        }
        other => anyhow::bail!("test non pris en charge pour le type « {other} »"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_data_dir() -> String {
        let dir = std::env::temp_dir().join(format!("integrateur-test-conn-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.to_string_lossy().into_owned()
    }

    #[tokio::test]
    async fn sqlite_ok_and_missing() {
        let data_dir = temp_data_dir();
        // Fichier absent → échec clair
        let err = test_connection("sqlite", &json!({ "path": "absent/x.db" }), &data_dir)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("introuvable"), "{err}");

        // Fichier créé → OK
        let path = std::path::Path::new(&data_dir).join("db");
        std::fs::create_dir_all(&path).unwrap();
        std::fs::write(path.join("ok.db"), b"").unwrap();
        let msg = test_connection("sqlite", &json!({ "path": "db/ok.db" }), &data_dir)
            .await
            .unwrap();
        assert!(msg.contains("SQLite"), "{msg}");
    }

    #[tokio::test]
    async fn unknown_type_fails_cleanly() {
        let err = test_connection("carrier_pigeon", &json!({}), ".")
            .await
            .unwrap_err();
        assert!(err.to_string().contains("non pris en charge"), "{err}");
    }

    #[tokio::test]
    async fn postgres_bad_password_fails() {
        // Ne dépend pas d'un serveur : hôte injoignable → erreur de connexion claire.
        let err = test_connection(
            "postgresql",
            &json!({ "host": "127.0.0.1", "port": 59999, "user": "x", "password": "x",
                     "database": "x" }),
            ".",
        )
        .await
        .unwrap_err();
        assert!(err.to_string().contains("PostgreSQL"), "{err}");
    }

    /// Test réel PostgreSQL : nécessite TEST_PG_URL (ex. la base locale).
    #[tokio::test]
    async fn postgres_live_when_available() {
        let Ok(url) = std::env::var("TEST_PG_URL") else {
            eprintln!("TEST_PG_URL absente : test PostgreSQL sauté");
            return;
        };
        let msg = test_connection("postgresql", &json!({ "url": url }), ".")
            .await
            .expect("connexion de test");
        assert!(msg.contains("OK"), "{msg}");
    }
}
