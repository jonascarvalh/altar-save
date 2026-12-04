//! Cliente HTTP para baixar capas e JSONs de capas.

use std::time::Duration;

use async_trait::async_trait;

use crate::{
    domain::ports::HttpFetcher,
    error::{AppError, AppResult},
};

const TIMEOUT: Duration = Duration::from_secs(20);

pub struct ReqwestFetcher {
    client: reqwest::Client,
}

impl ReqwestFetcher {
    pub fn new() -> AppResult<Self> {
        let client = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .user_agent(concat!("altar-save/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| AppError::Internal(format!("Cliente HTTP indisponível: {e}")))?;
        Ok(Self { client })
    }
}

#[async_trait]
impl HttpFetcher for ReqwestFetcher {
    async fn get(&self, url: &str, max_bytes: usize) -> AppResult<Vec<u8>> {
        let parsed = url::Url::parse(url).map_err(|_| AppError::Validation(format!("URL inválida: {url}")))?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err(AppError::Validation("Use uma URL http:// ou https://.".into()));
        }

        let mut response = self
            .client
            .get(parsed)
            .send()
            .await
            .map_err(|e| AppError::Validation(format!("Não foi possível baixar: {}", describe(e))))?;

        if !response.status().is_success() {
            return Err(AppError::Validation(format!("O servidor respondeu {}.", response.status())));
        }
        if response.content_length().is_some_and(|len| len > max_bytes as u64) {
            return Err(too_large(max_bytes));
        }

        // Lê aos poucos: uma resposta sem Content-Length não pode estourar a memória.
        let mut body = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|e| AppError::Validation(format!("Download interrompido: {}", describe(e))))?
        {
            if body.len() + chunk.len() > max_bytes {
                return Err(too_large(max_bytes));
            }
            body.extend_from_slice(&chunk);
        }
        Ok(body)
    }
}

fn too_large(max_bytes: usize) -> AppError {
    AppError::Validation(format!("O arquivo passa do limite de {} MB.", max_bytes / (1024 * 1024)))
}

fn describe(err: reqwest::Error) -> String {
    if err.is_timeout() {
        "tempo esgotado".into()
    } else if err.is_connect() {
        "falha de conexão".into()
    } else {
        // Sem a URL: ela pode ter token de acesso e vai parar em mensagens e logs.
        err.without_url().to_string()
    }
}
