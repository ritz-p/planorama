use crate::generation::budget::{Failure, Limit};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name = Function)]
    pub type ProgressCallback;

    #[wasm_bindgen(method, catch, js_name = call)]
    fn notify(this: &ProgressCallback, context: &JsValue, stage: &str) -> Result<JsValue, JsValue>;
}

impl ProgressCallback {
    fn notify_best_effort(&self, stage: &str) {
        let _ = self.notify(&JsValue::UNDEFINED, stage);
    }
}

#[wasm_bindgen]
pub fn generate_with_progress(
    json: &str,
    options: &str,
    callback: ProgressCallback,
) -> Result<String, JsValue> {
    crate::generation::progress::observe(
        std::rc::Rc::new(move |stage| callback.notify_best_effort(stage)),
        || generate(json, options),
    )
}

#[wasm_bindgen]
pub fn memory_capabilities() -> String {
    use crate::generation::memory;
    serde_json::json!({
        "allowed_mib": memory::ALLOWED_MIB,
        "default_mib": memory::DEFAULT_MIB,
        "maximum_bytes": memory::MAX_BYTES,
        "scope": "instance_linear_memory",
        "enforcement": "imported_memory_maximum",
        "synchronous_option": false,
        "requires_new_worker_on_change": true,
    })
    .to_string()
}

#[wasm_bindgen]
pub fn configure_memory_budget(mib: u32) -> Result<(), JsValue> {
    crate::generation::memory::configure(mib).map_err(error)
}

fn decode_options(options: &str) -> Result<crate::Options, JsValue> {
    if options.len() > crate::generation::MAX_BROWSER_OPTIONS_BYTES {
        return Err(generation_error(Failure::Limit(Limit::Options)));
    }
    serde_json::from_str(options).map_err(|_| error(crate::Error::InvalidOptions))
}

fn decode_inputs(inputs: &str) -> Result<Vec<crate::NamedInput>, JsValue> {
    if inputs.len() > crate::generation::MAX_INPUT_BYTES * 6 + 16384 {
        return Err(error(crate::Error::InputTooLarge));
    }
    serde_json::from_str(inputs).map_err(|_| error(crate::Error::InvalidJson))
}

#[wasm_bindgen]
pub fn inspect_named_inputs(inputs: &str) -> Result<String, JsValue> {
    let result = crate::inspect_named_inputs(&decode_inputs(inputs)?).map_err(error)?;
    serde_json::to_string(&result).map_err(|_| error(crate::Error::GenerationFailed))
}

#[wasm_bindgen]
pub fn generate_named(inputs: &str, options: &str) -> Result<String, JsValue> {
    let result = crate::named_inputs::generate_named_detailed(
        &decode_inputs(inputs)?,
        &decode_options(options)?,
    )
    .map_err(generation_error)?;
    serde_json::to_string(&result).map_err(|_| error(crate::Error::GenerationFailed))
}

#[wasm_bindgen]
pub fn generate_named_with_progress(
    inputs: &str,
    options: &str,
    callback: ProgressCallback,
) -> Result<String, JsValue> {
    crate::generation::progress::observe(
        std::rc::Rc::new(move |stage| callback.notify_best_effort(stage)),
        || generate_named(inputs, options),
    )
}

#[wasm_bindgen]
pub fn inspect_input(json: &str) -> Result<String, JsValue> {
    let result = crate::inspect_input(json).map_err(error)?;
    serde_json::to_string(&result).map_err(|_| error(crate::Error::GenerationFailed))
}

#[wasm_bindgen]
pub fn inspect_resources(json: &str) -> Result<String, JsValue> {
    let result = crate::inspect_resources(json).map_err(error)?;
    serde_json::to_string(&result).map_err(|_| error(crate::Error::GenerationFailed))
}

#[wasm_bindgen]
pub fn inspect_input_summary(json: &str) -> Result<String, JsValue> {
    let result = crate::inspect_input_summary(json).map_err(error)?;
    serde_json::to_string(&result).map_err(|_| error(crate::Error::GenerationFailed))
}

#[wasm_bindgen]
pub fn inspect_named_input_summaries(inputs: &str) -> Result<String, JsValue> {
    if inputs.len() > crate::generation::MAX_INPUT_BYTES * 6 + 16384 {
        return Err(error(crate::Error::InputTooLarge));
    }
    crate::generation::memory::check_inspection(inputs.len() as u64 * 2 + 16 * 1024 * 1024)
        .map_err(error)?;
    let result = crate::inspect_named_input_summaries(&decode_inputs(inputs)?).map_err(|failure| {
        JsValue::from_str(&serde_json::json!({"code": failure.code, "message": failure.to_string(), "input_index": failure.input_index}).to_string())
    })?;
    serde_json::to_string(&result).map_err(|_| error(crate::Error::GenerationFailed))
}

#[wasm_bindgen]
pub fn inspect_modules(json: &str) -> Result<String, JsValue> {
    let result = crate::inspect_modules(json).map_err(error)?;
    serde_json::to_string(&result).map_err(|_| error(crate::Error::GenerationFailed))
}

#[wasm_bindgen]
pub fn generate(json: &str, options: &str) -> Result<String, JsValue> {
    let options = decode_options(options)?;
    let result = crate::generation::generate_detailed(json, &options).map_err(generation_error)?;
    serde_json::to_string(&result).map_err(|_| error(crate::Error::GenerationFailed))
}

fn error(error: crate::Error) -> JsValue {
    generation_error(error.into())
}

fn generation_error(failure: Failure) -> JsValue {
    let code = failure.code();
    let mut payload = serde_json::json!({"code": code, "message": code.to_string()});
    if let Failure::Limit(reason) = failure {
        payload["reason"] = serde_json::json!(reason);
    }
    JsValue::from_str(&payload.to_string())
}

#[wasm_bindgen]
pub struct Generation {
    inner: crate::Generator,
}

#[wasm_bindgen]
impl Generation {
    pub fn named(inputs: &str, options: &str) -> Result<Generation, JsValue> {
        if inputs.len() > crate::generation::MAX_BROWSER_INPUT_BYTES * 6 + 16384 {
            return Err(generation_error(Failure::Limit(Limit::Input)));
        }
        if options.len() > crate::generation::MAX_BROWSER_OPTIONS_BYTES {
            return Err(generation_error(Failure::Limit(Limit::Options)));
        }
        Ok(Self {
            inner: crate::Generator::new_named_detailed(
                decode_inputs(inputs)?,
                decode_options(options)?,
            )
            .map_err(generation_error)?,
        })
    }

    pub fn stage(&self) -> String {
        self.inner.stage().to_owned()
    }

    pub fn step_with_progress(
        &mut self,
        units: f64,
        callback: ProgressCallback,
    ) -> Result<Option<String>, JsValue> {
        if !units.is_finite() || units.fract() != 0.0 || !(1.0..=4096.0).contains(&units) {
            return Err(error(crate::Error::InvalidOptions));
        }
        self.inner
            .step_detailed(units as usize, move |stage| {
                callback.notify_best_effort(stage)
            })
            .map_err(generation_error)?
            .map(|result| {
                serde_json::to_string(&result).map_err(|_| error(crate::Error::GenerationFailed))
            })
            .transpose()
    }

    #[wasm_bindgen(constructor)]
    pub fn new(json: String, options: &str) -> Result<Generation, JsValue> {
        let options = decode_options(options)?;
        Ok(Self {
            inner: crate::Generator::new_detailed(json, options).map_err(generation_error)?,
        })
    }

    pub fn step(&mut self, units: f64) -> Result<Option<String>, JsValue> {
        if !units.is_finite() || units.fract() != 0.0 || !(1.0..=4096.0).contains(&units) {
            return Err(error(crate::Error::InvalidOptions));
        }
        self.inner
            .step_detailed(units as usize, |_| {})
            .map_err(generation_error)?
            .map(|result| {
                serde_json::to_string(&result).map_err(|_| error(crate::Error::GenerationFailed))
            })
            .transpose()
    }

    pub fn cancel(&mut self) {
        self.inner.cancel();
    }
}

#[wasm_bindgen]
pub fn compare_plans(before: &str, after: &str, anonymize: bool) -> Result<String, JsValue> {
    let value = crate::diff::comparison(before, after, anonymize).map_err(error)?;
    crate::diff::encode_comparison(&value, crate::generation::MAX_BROWSER_OUTPUT_BYTES)
        .map_err(error)
}

#[wasm_bindgen]
pub fn compare_html(before: &str, after: &str, anonymize: bool) -> Result<String, JsValue> {
    crate::diff::browser_html(before, after, anonymize).map_err(error)
}
