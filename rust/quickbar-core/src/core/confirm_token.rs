//! One-time confirmation tokens for AI `needs_confirmation` decisions.

use crate::core::store::history::{self, IssuedToken, TokenConsumeError, TOKEN_TTL_MS};
use serde_json::Value;

pub fn issue(capability_id: &str, args: &Value, context: &str) -> Result<IssuedToken, String> {
    history::issue_token(capability_id, args, context, TOKEN_TTL_MS)
}

pub fn consume(
    token: &str,
    capability_id: &str,
    args: &Value,
    context: &str,
) -> Result<String, TokenConsumeError> {
    history::consume_token(token, capability_id, args, context)
}

/// Invalidate a previously issued confirmation token so it cannot be consumed.
pub fn revoke(token: &str) -> Result<(), String> {
    history::revoke_token(token)
}

pub fn bind_context(automation_id: Option<&str>, run_id: Option<&str>) -> String {
    format!(
        "{}:{}",
        automation_id.unwrap_or("").trim(),
        run_id.unwrap_or("").trim()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::paths::TEST_ENV_LOCK;
    use crate::core::store::sqlite;
    use serde_json::json;
    use std::env;
    use std::sync::{Arc, Barrier};
    use std::thread;

    fn with_temp<R>(name: &str, f: impl FnOnce() -> R) -> R {
        let _g = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = env::temp_dir().join(format!("qb-token-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let prev = env::var_os("QUICKBAR_DATA");
        env::set_var("QUICKBAR_DATA", &tmp);
        sqlite::reset_for_tests();
        let out = f();
        sqlite::reset_for_tests();
        match prev {
            Some(v) => env::set_var("QUICKBAR_DATA", v),
            None => env::remove_var("QUICKBAR_DATA"),
        }
        let _ = std::fs::remove_dir_all(&tmp);
        out
    }

    #[test]
    fn consume_once_then_reuse_fails() {
        with_temp("once", || {
            let args = json!({"title": "t"});
            let issued = issue("notify", &args, "auto:run").unwrap();
            let id = consume(&issued.token, "notify", &args, "auto:run").unwrap();
            assert_eq!(id, issued.token_id);
            assert_eq!(
                consume(&issued.token, "notify", &args, "auto:run").unwrap_err(),
                TokenConsumeError::AlreadyUsed
            );
        });
    }

    #[test]
    fn expired_token_fails() {
        with_temp("exp", || {
            let args = json!({});
            let issued = issue("notify", &args, "").unwrap();
            history::force_expire_token(&issued.token).unwrap();
            assert_eq!(
                consume(&issued.token, "notify", &args, "").unwrap_err(),
                TokenConsumeError::Expired
            );
        });
    }

    #[test]
    fn mismatched_args_fail() {
        with_temp("mismatch", || {
            let issued = issue("notify", &json!({"title": "a"}), "").unwrap();
            assert_eq!(
                consume(&issued.token, "notify", &json!({"title": "b"}), "").unwrap_err(),
                TokenConsumeError::Mismatch
            );
            assert_eq!(
                consume(&issued.token, "reminder", &json!({"title": "a"}), "").unwrap_err(),
                TokenConsumeError::Mismatch
            );
        });
    }

    #[test]
    fn concurrent_consume_only_one_succeeds() {
        with_temp("race", || {
            let args = json!({"k": 1});
            let issued = issue("notify", &args, "").unwrap();
            let token = issued.token.clone();
            let barrier = Arc::new(Barrier::new(3));
            let mut joins = Vec::new();
            for _ in 0..2 {
                let token = token.clone();
                let args = args.clone();
                let barrier = barrier.clone();
                joins.push(thread::spawn(move || {
                    barrier.wait();
                    consume(&token, "notify", &args, "")
                }));
            }
            barrier.wait();
            let results: Vec<_> = joins.into_iter().map(|j| j.join().unwrap()).collect();
            let ok = results.iter().filter(|r| r.is_ok()).count();
            let used = results
                .iter()
                .filter(|r| matches!(r, Err(TokenConsumeError::AlreadyUsed)))
                .count();
            assert_eq!(ok, 1, "{results:?}");
            assert_eq!(used, 1, "{results:?}");
        });
    }
}
