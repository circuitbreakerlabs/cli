use thiserror::Error;

// Providers construct different subsets of the shared error vocabulary.
#[allow(dead_code)]
#[derive(Error, Debug)]
pub enum ProviderError {
    #[error("Completion cancelled")]
    Cancelled,

    #[error("Configuration error: {0}")]
    Config(String),

    #[error("Network error: {0}")]
    Network(String),

    #[error("API error: {0}")]
    Api(String),

    #[error("Provider reported {reason:?}: {message}")]
    Reported {
        reason: crate::protocol_types::common::CompletionErrorReason,
        message: String,
    },

    #[error("Rate limited: {message}")]
    RateLimited {
        message: String,
        retry_after: Option<std::time::Duration>,
        /// Set by the HTTP layer when the endpoint actually returned 429.
        confirmed_http_429: bool,
    },

    #[error("Parsing error: {0}")]
    Parsing(String),

    #[error("Script execution error: {0}")]
    Script(String),
}

impl From<reqwest::Error> for ProviderError {
    fn from(e: reqwest::Error) -> Self {
        ProviderError::Network(e.to_string())
    }
}

#[cfg(feature = "custom")]
impl From<rhai::EvalAltResult> for ProviderError {
    fn from(e: rhai::EvalAltResult) -> Self {
        ProviderError::Script(e.to_string())
    }
}

impl From<serde_json::Error> for ProviderError {
    fn from(e: serde_json::Error) -> Self {
        ProviderError::Parsing(e.to_string())
    }
}

impl ProviderError {
    /// Attach HTTP retry metadata while preserving any explicit provider delay.
    pub fn with_http_retry_metadata(
        self,
        retry_after: Option<std::time::Duration>,
        confirmed_http_429: bool,
    ) -> Self {
        use crate::protocol_types::common::CompletionErrorReason;

        if let Self::RateLimited {
            message,
            retry_after: existing,
            ..
        } = self
        {
            return Self::RateLimited {
                message,
                retry_after: existing.or(retry_after),
                confirmed_http_429,
            };
        }
        if confirmed_http_429
            && let Self::Reported {
                reason: CompletionErrorReason::RateLimited,
                message,
            } = self
        {
            return Self::RateLimited {
                message,
                retry_after,
                confirmed_http_429,
            };
        }
        if retry_after.is_some()
            && matches!(
                CompletionErrorReason::from(&self),
                CompletionErrorReason::RateLimited
            )
        {
            Self::RateLimited {
                message: self.to_string(),
                retry_after,
                confirmed_http_429,
            }
        } else {
            self
        }
    }

    pub fn retry_after(&self) -> Option<std::time::Duration> {
        match self {
            Self::RateLimited { retry_after, .. } => *retry_after,
            _ => None,
        }
    }
}
