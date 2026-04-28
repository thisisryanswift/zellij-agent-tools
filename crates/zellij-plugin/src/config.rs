use std::collections::BTreeMap;

pub fn normalize_configuration(
    configuration: BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut normalized = BTreeMap::new();

    for (key, value) in configuration {
        if let Some((first_value, additional_values)) = value.split_once(',') {
            normalized.insert(key, first_value.to_owned());
            parse_configuration_fragments(additional_values, &mut normalized);
        } else {
            normalized.insert(key, value);
        }
    }

    normalized
}

fn parse_configuration_fragments(input: &str, configuration: &mut BTreeMap<String, String>) {
    for fragment in input.split(',') {
        let Some((key, value)) = fragment.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if key.is_empty() {
            continue;
        }
        configuration.insert(key.to_owned(), value.trim().to_owned());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_configuration_preserves_separate_values() {
        let configuration = BTreeMap::from([
            ("session_id".to_owned(), "acceptance".to_owned()),
            ("state_dir".to_owned(), "/host/state".to_owned()),
        ]);

        let normalized = normalize_configuration(configuration);

        assert_eq!(normalized.get("session_id"), Some(&"acceptance".to_owned()));
        assert_eq!(normalized.get("state_dir"), Some(&"/host/state".to_owned()));
    }

    #[test]
    fn normalize_configuration_accepts_legacy_comma_delimited_value() {
        let configuration = BTreeMap::from([(
            "session_id".to_owned(),
            "acceptance,state_dir=/host/state,render_diagnostics=true".to_owned(),
        )]);

        let normalized = normalize_configuration(configuration);

        assert_eq!(normalized.get("session_id"), Some(&"acceptance".to_owned()));
        assert_eq!(normalized.get("state_dir"), Some(&"/host/state".to_owned()));
        assert_eq!(
            normalized.get("render_diagnostics"),
            Some(&"true".to_owned())
        );
    }
}
