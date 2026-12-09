//! Tool schema sent to the model.

use crate::SineParams;
use crate::parameter_access::{CATALOG, ParameterKind};
use serde_json::{Value, json};

/// The tool schema sent to OpenRouter under `tools: [{ type: "function", ... }]`
/// (the OpenAI function-calling format).
pub fn tool_schema() -> Value {
    let params = SineParams::default();
    let parameter_names: Vec<_> = CATALOG.iter().map(|entry| entry.name).collect();
    let set_description = parameter_description(&params);
    json!([
        {
            "type": "function",
            "function": {
                "name": "get_state",
                "description": "Return the current value of every synth parameter as JSON. Call this first when asked to tweak or describe the current sound.",
                "parameters": { "type": "object", "properties": {} }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "set_parameter",
                "description": set_description,
                "parameters": {
                    "type": "object",
                    "properties": {
                        "parameter": { "type": "string", "enum": parameter_names, "description": "Exact parameter name, e.g. 'filter_cutoff'." },
                        "value": { "type": "string", "description": "Value: a waveform/mode name for those params, otherwise a number." }
                    },
                    "required": ["parameter", "value"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "save_preset",
                "description": "Save the current sound as a named preset file on disk.",
                "parameters": {
                    "type": "object",
                    "properties": { "name": { "type": "string", "description": "Preset name." } },
                    "required": ["name"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "load_preset",
                "description": "Load a saved preset by name, applying all of its parameters.",
                "parameters": {
                    "type": "object",
                    "properties": { "name": { "type": "string", "description": "Preset name (see list_presets)." } },
                    "required": ["name"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "list_presets",
                "description": "List the names of all saved presets.",
                "parameters": { "type": "object", "properties": {} }
            }
        }
    ])
}

/// Tool units describe plain synth values, rather than UI display conversions.
/// Numeric bounds come from the same host parameters that clamp and normalize
/// writes; the catalog supplies names, enum vocabulary and musical meaning.
fn parameter_description(params: &SineParams) -> String {
    let mut description = String::from(
        "Set one synth parameter. Call repeatedly to design a sound. Valid names and plain-value ranges:\n",
    );
    for entry in &CATALOG {
        let metadata = entry.metadata(params);
        let range = match metadata.kind {
            ParameterKind::Float => format!(
                "{}..{} {}",
                metadata.min.expect("float minimum") as f32,
                metadata.max.expect("float maximum") as f32,
                entry.unit,
            ),
            ParameterKind::Integer => format!(
                "{:.0}..{:.0} {}",
                metadata.min.expect("integer minimum"),
                metadata.max.expect("integer maximum"),
                entry.unit,
            ),
            ParameterKind::Bool | ParameterKind::Waveform | ParameterKind::FilterMode => {
                metadata.choices.join("|")
            }
        };
        description.push_str(&format!(
            "  {} ({}): {}; default {}",
            entry.name,
            range.trim(),
            entry.description,
            metadata.default,
        ));
        if !metadata.aliases.is_empty() {
            let aliases: Vec<_> = metadata
                .aliases
                .iter()
                .map(|(alias, canonical)| format!("{alias}={canonical}"))
                .collect();
            description.push_str(&format!("; aliases: {}", aliases.join(", ")));
        }
        description.push('\n');
    }
    description.push_str(
        "For a classic filter sweep set a positive filter_env_amount and a slow filter_attack. \
         The master effects (distortion, flanger, chorus, delay, reverb) are bypassed by default: \
         set the matching fx_*_on switch to on before tuning its controls.",
    );
    description
}
