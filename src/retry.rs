use crate::photos_client::ApiError;
use std::time::Duration;

/// Kebijakan retry dengan backoff eksponensial.
#[derive(Debug, Clone, Copy)]
pub struct RetryPolicy {
    pub max_retries: u32,
}

impl RetryPolicy {
    pub fn new(max_retries: u32) -> Self {
        Self { max_retries }
    }

    /// Menghitung delay untuk percobaan ke-`attempt` (mulai 0).
    /// Error 429 memakai delay minimum 30 detik (sesuai panduan Google).
    pub fn delay(&self, attempt: u32, status: Option<u16>) -> Duration {
        let exp = 1u64 << attempt.min(7);
        let base_ms = 1_000u64.saturating_mul(exp);
        let ms = if status == Some(429) {
            base_ms.max(30_000)
        } else {
            base_ms
        };
        Duration::from_millis(ms.min(120_000))
    }
}

/// Menjalankan `f` dengan retry untuk error yang bersifat sementara.
pub fn with_retry<T>(
    policy: &RetryPolicy,
    mut f: impl FnMut() -> Result<T, ApiError>,
) -> Result<T, ApiError> {
    let mut attempt = 0u32;
    loop {
        match f() {
            Ok(v) => return Ok(v),
            Err(e) => {
                if !e.retryable() || attempt >= policy.max_retries {
                    return Err(e);
                }
                let delay = policy.delay(attempt, e.status());
                eprintln!(
                    "warning: {e}; mencoba ulang dalam {} detik ({}/{})",
                    delay.as_secs(),
                    attempt + 1,
                    policy.max_retries
                );
                std::thread::sleep(delay);
                attempt += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exponential_backoff_caps() {
        let p = RetryPolicy::new(10);
        assert_eq!(p.delay(0, None).as_secs(), 1);
        assert_eq!(p.delay(1, None).as_secs(), 2);
        assert_eq!(p.delay(3, None).as_secs(), 8);
        assert_eq!(p.delay(20, None).as_secs(), 120);
    }

    #[test]
    fn rate_limit_has_min_30s() {
        let p = RetryPolicy::new(5);
        assert_eq!(p.delay(0, Some(429)).as_secs(), 30);
        assert_eq!(p.delay(2, Some(429)).as_secs(), 30);
    }
}
