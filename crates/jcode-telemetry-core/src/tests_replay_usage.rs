use super::*;

#[test]
fn provider_usage_normalizes_cache_subsets_by_transport_not_model() {
    let usage = ProviderUsage {
        input_tokens: 100,
        output_tokens: 20,
        cache_read_input_tokens: Some(60),
        cache_creation_input_tokens: Some(10),
    };
    for provider in [
        "openai",
        "OpenAI",
        "openrouter",
        "gemini",
        "antigravity",
        "copilot",
    ] {
        let normalized = usage.normalized(provider);
        assert_eq!(normalized.input_tokens, 30, "{provider}");
        assert_eq!(normalized.output_tokens, 20);
        assert_eq!(normalized.cache_read_input_tokens, Some(60));
        assert_eq!(normalized.cache_creation_input_tokens, Some(10));
    }
    for provider in ["anthropic", "claude", "bedrock", "unknown"] {
        assert_eq!(usage.normalized(provider), usage, "{provider}");
    }
    let cache_only = ProviderUsage {
        cache_read_input_tokens: Some(100),
        cache_creation_input_tokens: Some(20),
        ..ProviderUsage::default()
    };
    assert_eq!(cache_only.normalized("openai").input_tokens, 0);
    assert!(!cache_only.normalized("openai").is_zero());
    let missing_details = ProviderUsage {
        input_tokens: 100,
        ..ProviderUsage::default()
    };
    assert_eq!(missing_details.normalized("openai"), missing_details);
}

#[test]
fn simple_completion_usage_prefers_observed_request_metadata() {
    let _guard = lock_telemetry_test_state();
    TEST_EMITTED_PAYLOADS.lock().unwrap().clear();
    for resolved_model in [Some("actual-model".to_string()), None] {
        record_simple_completion_usage(
            Some("side-call"),
            "openai",
            "fallback-model",
            UsageSource::Compaction,
            jcode_provider_core::SimpleCompletionUsage {
                requested_model: Some("private-alias".into()),
                resolved_model,
                input_tokens: Some(10),
                ..Default::default()
            },
        );
    }
    let emitted = TEST_EMITTED_PAYLOADS.lock().unwrap();
    assert_eq!(emitted.len(), 2);
    assert_eq!(emitted[0]["model"], "actual-model");
    assert_eq!(emitted[0]["requested_model"], "private-alias");
    assert_eq!(emitted[0]["resolved_model"], "actual-model");
    assert_eq!(emitted[1]["model"], "private-alias");
    assert_eq!(emitted[1]["requested_model"], "private-alias");
    assert!(emitted[1].get("resolved_model").is_none());
}

#[test]
fn simple_completion_failure_reports_only_observed_usage() {
    let _guard = lock_telemetry_test_state();
    TEST_EMITTED_PAYLOADS.lock().unwrap().clear();
    let error = anyhow::Error::new(jcode_provider_core::SimpleCompletionError::new(
        anyhow::anyhow!("private provider response content"),
        jcode_provider_core::SimpleCompletionUsage {
            requested_model: Some("private-alias".into()),
            resolved_model: Some("served-model".into()),
            input_tokens: Some(100),
            output_tokens: None,
            cache_read_input_tokens: Some(60),
            cache_creation_input_tokens: None,
        },
        "openai".into(),
        "served-model".into(),
    ))
    .context("completion failed");
    record_simple_completion_failure_usage(Some("failed-side-call"), UsageSource::Sidecar, &error);
    let emitted = TEST_EMITTED_PAYLOADS.lock().unwrap().clone();
    assert_eq!(emitted.len(), 1);
    let report = &emitted[0];
    assert_eq!(report["event"], "usage_report");
    assert_eq!(report["session_id"], "failed-side-call");
    assert_eq!(report["provider"], "openai");
    assert_eq!(report["model"], "served-model");
    assert_eq!(report["requested_model"], "private-alias");
    assert_eq!(report["resolved_model"], "served-model");
    assert_eq!(report["source"], "sidecar");
    assert_eq!(report["input_tokens"], 40);
    assert_eq!(report["output_tokens"], 0);
    assert_eq!(report["cache_read_input_tokens"], 60);
    assert_eq!(report["total_tokens"], 100);
    assert!(
        !report
            .to_string()
            .contains("private provider response content")
    );

    TEST_EMITTED_PAYLOADS.lock().unwrap().clear();
    record_simple_completion_failure_usage(
        None,
        UsageSource::Compaction,
        &anyhow::anyhow!("untyped"),
    );
    for input_tokens in [None, Some(0)] {
        let empty = jcode_provider_core::SimpleCompletionError::new(
            anyhow::anyhow!("no spend observed"),
            jcode_provider_core::SimpleCompletionUsage {
                input_tokens,
                ..Default::default()
            },
            "openai".into(),
            "served-model".into(),
        )
        .into();
        record_simple_completion_failure_usage(None, UsageSource::Compaction, &empty);
    }
    assert!(TEST_EMITTED_PAYLOADS.lock().unwrap().is_empty());
    jcode_core::env::set_var("KCODE_NO_TELEMETRY", "1");
    record_simple_completion_failure_usage(Some("failed-side-call"), UsageSource::Sidecar, &error);
    jcode_core::env::remove_var("KCODE_NO_TELEMETRY");
    assert!(TEST_EMITTED_PAYLOADS.lock().unwrap().is_empty());
}

fn emitted_events() -> Vec<Value> {
    TEST_EMITTED_PAYLOADS.lock().unwrap().clone()
}

#[test]
fn desktop_active_is_sent_once_per_utc_day_per_version() {
    let _guard = lock_test_env();
    TEST_EMITTED_PAYLOADS.lock().unwrap().clear();
    desktop::record_desktop_active_on("0.5.0", "2026-10-10");
    desktop::record_desktop_active_on("0.5.0", "2026-10-10");
    let events = emitted_events();
    assert_eq!(events.len(), 1);
    let payload = &events[0];
    assert_eq!(payload["event"], "desktop_active");
    assert_eq!(payload["version"], "0.5.0");
    assert_eq!(payload["os"], std::env::consts::OS);
    assert!(payload["from_version"].is_null());
    assert!(payload["is_ci"].is_boolean());
    assert!(payload["schema_version"].is_number());
    desktop::record_desktop_active_on("0.5.0", "2026-10-11");
    assert_eq!(emitted_events().len(), 2);
}

#[test]
fn desktop_upgrade_is_sent_only_on_version_change() {
    let _guard = lock_test_env();
    TEST_EMITTED_PAYLOADS.lock().unwrap().clear();
    desktop::record_desktop_active_on("0.5.0", "2026-10-10");
    assert!(
        emitted_events()
            .iter()
            .all(|p| p["event"] != "desktop_upgrade")
    );
    desktop::record_desktop_active_on("0.6.0", "2026-10-10");
    let events = emitted_events();
    let upgrades: Vec<_> = events
        .iter()
        .filter(|p| p["event"] == "desktop_upgrade")
        .collect();
    assert_eq!(upgrades.len(), 1);
    assert_eq!(upgrades[0]["from_version"], "0.5.0");
    assert_eq!(upgrades[0]["version"], "0.6.0");
    assert_eq!(
        events
            .iter()
            .filter(|p| p["event"] == "desktop_active")
            .count(),
        2
    );
    desktop::record_desktop_active_on("0.6.0", "2026-10-11");
    assert_eq!(
        emitted_events()
            .iter()
            .filter(|p| p["event"] == "desktop_upgrade")
            .count(),
        1
    );
}

#[test]
fn desktop_telemetry_respects_opt_out() {
    let _guard = lock_test_env();
    TEST_EMITTED_PAYLOADS.lock().unwrap().clear();
    jcode_core::env::set_var("KCODE_NO_TELEMETRY", "1");
    record_desktop_active("0.5.0");
    record_desktop_update("0.5.0", "0.6.0", "portable", "failure", Some("download"));
    assert!(emitted_events().is_empty());
}

#[test]
fn desktop_update_sanitizes_tokens() {
    let _guard = lock_test_env();
    TEST_EMITTED_PAYLOADS.lock().unwrap().clear();
    let long = "x".repeat(200);
    record_desktop_update(
        "0.5.0",
        "0.6.0",
        "Linux Managed",
        "failure",
        Some("Verify: /home/user/secret path failed!"),
    );
    record_desktop_update("0.5.0", "0.6.0", "portable", "up_to_date", Some(&long));
    record_desktop_update("0.6.0", "0.6.0", "macos_sparkle", "success", None);
    let events = emitted_events();
    assert_eq!(events.len(), 3);
    assert_eq!(events[0]["event"], "desktop_update");
    assert_eq!(events[0]["version"], "0.6.0");
    assert_eq!(events[0]["from_version"], "0.5.0");
    assert_eq!(events[0]["install_kind"], "linux_managed");
    assert_eq!(events[0]["update_outcome"], "failure");
    assert_eq!(
        events[0]["update_failure_stage"],
        "verify_home_user_secret_path_failed"
    );
    let stage = events[1]["update_failure_stage"].as_str().unwrap();
    assert_eq!(stage.len(), 64);
    assert!(events[2]["update_failure_stage"].is_null());
    for value in ["Ünïcode/..", "a-b c", "___"] {
        let token = desktop::sanitize_token(value);
        assert!(token.len() <= 64);
        assert!(
            token
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        );
    }
}

#[test]
fn telemetry_categories_gate_events_independently() {
    let _guard = lock_test_env();
    set_category_settings([false, true, false, true, true, true]);
    assert!(is_enabled());
    assert!(!TelemetryCategory::Crashes.enabled());
    assert!(TelemetryCategory::Usage.enabled());
    assert!(!categories::payload_allowed(
        &serde_json::json!({"event": "session_crash"})
    ));
    assert!(!categories::payload_allowed(
        &serde_json::json!({"event": "transcript"})
    ));
    assert!(categories::payload_allowed(
        &serde_json::json!({"event": "session_start"})
    ));
    assert_eq!(category_settings(), [false, true, false, true, true, true]);

    set_category_settings([false; 6]);
    assert!(!is_enabled());
    set_category_settings([true; 6]);
    assert!(content_sharing_enabled());
    assert_eq!(category_settings(), [true; 6]);
}
