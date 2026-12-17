//! Splash-backed SuggestionProvider (compat re-export of HTTP provider).

pub use super::http::HttpSuggestionProvider as SplashSuggestionProvider;

#[cfg(test)]
mod tests {
    use super::SplashSuggestionProvider;
    use std::fs;
    use std::sync::Mutex;
    use std::time::{SystemTime, UNIX_EPOCH};

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn load_system_prompt_from_prompts_dir() {
        let _g = ENV_LOCK.lock().unwrap();
        let ok = SplashSuggestionProvider::load_system_prompt();
        assert!(
            ok.is_ok(),
            "expected prompts/suggestion-system.md via resolve: {ok:?}"
        );
        assert!(ok.unwrap().contains("JSON"));
    }

    #[test]
    fn load_system_prompt_errors_when_missing() {
        let _g = ENV_LOCK.lock().unwrap();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("qb-suggest-prompts-{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        let prev = std::env::var("QUICKBAR_PROMPTS").ok();
        std::env::set_var("QUICKBAR_PROMPTS", &dir);
        let err = SplashSuggestionProvider::load_system_prompt().unwrap_err();
        assert!(
            err.contains("suggestion-system.md") || err.contains("missing prompt"),
            "err={err}"
        );
        match prev {
            Some(v) => std::env::set_var("QUICKBAR_PROMPTS", v),
            None => std::env::remove_var("QUICKBAR_PROMPTS"),
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
