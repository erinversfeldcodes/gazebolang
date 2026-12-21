//! The three JSON Schemas passed to the embedded engine's grammar-constrained
//! sampling, ported verbatim from the original script's schema literals.
use serde_json::{Value, json};

pub fn segment_schema() -> Value {
    json!({
        "type": "array",
        "items": {
            "type": "object",
            "properties": {
                "headword": { "type": "string" },
                "raw_entry": { "type": "string" },
            },
            "required": ["headword", "raw_entry"],
        },
    })
}

pub fn enumerate_schema() -> Value {
    json!({
        "type": "array",
        "items": {
            "type": "object",
            "properties": {
                "label": { "type": "string" },
                "source_excerpt": { "type": "string" },
            },
            "required": ["label", "source_excerpt"],
        },
    })
}

pub fn fill_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "english": { "type": "string", "maxLength": 80 },
            "target_text": { "type": "string", "maxLength": 80 },
            "part_of_speech": {
                "type": "string",
                "enum": [
                    "", "noun", "verb", "transitive verb", "intransitive verb",
                    "adjective", "adverb", "preposition", "conjunction",
                    "pronoun", "interjection", "numeral",
                ],
            },
            "notes": { "type": "string", "maxLength": 300 },
            "example_target": { "type": "string", "maxLength": 150 },
            "example_gloss": { "type": "string", "maxLength": 150 },
            "image_query": { "type": "string", "maxLength": 120 },
        },
        "required": ["english", "target_text", "image_query"],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_required_are_properties(object: &Value, name: &str) {
        let props = object["properties"].as_object().expect("properties");
        let required = object["required"].as_array().expect("required");
        assert!(!required.is_empty(), "{name}: required is empty");
        for r in required {
            let r = r.as_str().expect("required name is a string");
            assert!(
                props.contains_key(r),
                "{name}: required {r:?} is not a property"
            );
        }
    }

    #[test]
    fn segment_required_names_are_properties() {
        assert_required_are_properties(&segment_schema()["items"], "segment");
    }

    #[test]
    fn enumerate_required_names_are_properties() {
        assert_required_are_properties(&enumerate_schema()["items"], "enumerate");
    }

    #[test]
    fn fill_required_names_are_properties() {
        assert_required_are_properties(&fill_schema(), "fill");
    }

    #[test]
    fn fill_part_of_speech_allows_empty() {
        let schema = fill_schema();
        let allowed = schema["properties"]["part_of_speech"]["enum"]
            .as_array()
            .expect("enum");
        assert!(allowed.iter().any(|v| v == ""));
    }
}
