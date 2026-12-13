use modeldock_core::provider::Provider;

#[test]
fn provider_names_round_trip() {
    for (name, provider) in [("codex", Provider::Codex), ("claude", Provider::Claude)] {
        assert_eq!(name.parse::<Provider>(), Ok(provider));
        assert_eq!(provider.to_string(), name);
    }
}

#[test]
fn only_exact_provider_names_are_valid() {
    for input in ["", "Codex", "claude ", "../codex", "unknown"] {
        assert!(input.parse::<Provider>().is_err(), "{input:?}");
    }
}
