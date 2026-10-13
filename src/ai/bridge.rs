//! AI JSON compatibility adapter over neutral canonical parameter access.

use crate::SineParams;
#[cfg(test)]
pub use crate::parameter_access::ParameterWrite;
#[cfg(test)]
pub use crate::parameter_access::{mode_to_id, wave_to_id};
use serde_json::Value;
#[cfg(test)]
use vizia_plug::widgets::RawParamEvent;
#[cfg(test)]
pub fn id_to_wave(name: &str) -> crate::Waveform {
    crate::parameter_access::parse_wave(name).expect("valid waveform alias")
}
#[cfg(test)]
pub fn id_to_mode(name: &str) -> crate::FilterMode {
    crate::parameter_access::parse_mode(name).expect("valid filter mode alias")
}
#[cfg(test)]
pub fn apply_write(
    params: &SineParams,
    name: &str,
    value: &Value,
    emit: &mut impl FnMut(RawParamEvent),
) -> Result<(), String> {
    ParameterWrite::new(params, name, value)?.emit(params, emit)
}
pub fn read_state(params: &SineParams) -> Value {
    serde_json::to_value(crate::ai::preset::PresetData::capture(params)).unwrap_or(Value::Null)
}
